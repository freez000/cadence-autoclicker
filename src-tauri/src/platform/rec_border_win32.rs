use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Sender};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateSolidBrush, DeleteDC, DeleteObject,
    DrawTextW, GetMonitorInfoW, GetTextExtentPoint32W, MonitorFromRect, MonitorFromWindow,
    SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, BLENDFUNCTION, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_DONTCARE, FW_BOLD, FW_SEMIBOLD, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics,
    GetWindowRect, IsIconic, IsWindow, PeekMessageW, RegisterClassW, SetLayeredWindowAttributes,
    SetWindowPos, ShowWindow, TranslateMessage, UpdateLayeredWindow, HTTRANSPARENT, HWND_TOPMOST,
    LWA_ALPHA, MA_NOACTIVATE, MSG, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, ULW_ALPHA, WM_ERASEBKGND, WM_MOUSEACTIVATE,
    WM_NCHITTEST, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};

const BORDER_THICKNESS: i32 = 4;
// BGR COLORREF for #3b82f6 (Cadence accent blue)
const BLUE_BORDER_COLOR: COLORREF = COLORREF(0x00F6_823B);

// Straight RGB tuples for DIB software AA rendering (DIB pixels are 0xAARR_GGBB).
const RGB_PILL_BG: (u8, u8, u8) = (13, 13, 16); // #0D0D10
const RGB_PILL_BORDER: (u8, u8, u8) = (50, 50, 60); // #32323C
const RGB_PILL_SHEEN: (u8, u8, u8) = (96, 96, 114);
const RGB_DIVIDER: (u8, u8, u8) = (44, 44, 54); // #2C2C36
const RGB_RED: (u8, u8, u8) = (239, 68, 68); // #EF4444
const RGB_AMBER: (u8, u8, u8) = (245, 158, 11); // #F59E0B
const RGB_KEYCAP_FILL: (u8, u8, u8) = (28, 28, 34); // #1C1C22
const RGB_KEYCAP_BORDER: (u8, u8, u8) = (62, 62, 74); // #3E3E4A
const RGB_COUNT_FILL: (u8, u8, u8) = (41, 31, 14); // #291F0E
const RGB_COUNT_BORDER: (u8, u8, u8) = (120, 79, 15); // #784F0F

// GDI COLORREF values (0x00BB_GGRR).
const COL_TEXT_PRIMARY: COLORREF = COLORREF(0x00F5_F4F4); // #F4F4F5
const COL_TEXT_MUTED: COLORREF = COLORREF(0x009E_9494); // #94949E
const COL_TEXT_WHITE: COLORREF = COLORREF(0x00FF_FFFF); // #FFFFFF
const COL_TEXT_AMBER: COLORREF = COLORREF(0x004D_D3FC); // #FCD34D

#[derive(Clone, Debug, PartialEq, Eq)]
enum PillModel {
    Countdown { seconds: String },
    Recording { stop_key: String },
    Plain { text: String },
}

impl PillModel {
    fn parse(raw: &str) -> Self {
        let s = raw.trim();
        if let Some(rest) = s.strip_prefix("STARTING IN") {
            let sec = rest.trim();
            if !sec.is_empty() {
                return Self::Countdown {
                    seconds: sec.to_string(),
                };
            }
        }
        if let Some((_, right)) = s.split_once("STOP:") {
            let key = right.trim();
            if !key.is_empty() {
                return Self::Recording {
                    stop_key: key.to_string(),
                };
            }
        }
        Self::Plain {
            text: s.to_string(),
        }
    }
}

fn pill_model_slot() -> &'static Mutex<PillModel> {
    static MODEL: OnceLock<Mutex<PillModel>> = OnceLock::new();
    MODEL.get_or_init(|| Mutex::new(PillModel::Plain { text: String::new() }))
}

enum BorderCmd {
    ShowScreen { label: String },
    ShowWindow { hwnd: isize, label: String },
    Hide,
}

#[derive(Clone, Copy)]
enum ActiveTarget {
    None,
    Screen,
    Window(isize),
}

/// Pure-Win32 layered click-through blue recording border & modern capsule status/countdown pill.
/// Runs on a lightweight background thread (< 100 KB RAM, zero WebView2 overhead).
/// Never registered in OwnAppContext: WS_EX_LAYERED | WS_EX_TRANSPARENT ensures
/// WindowFromPoint skips all 5 overlay windows cleanly.
pub struct RecordingOverlay {
    tx: Sender<BorderCmd>,
    quit: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl RecordingOverlay {
    pub fn start() -> Self {
        let (tx, rx) = bounded::<BorderCmd>(32);
        let quit = Arc::new(AtomicBool::new(false));
        let quit_thread = Arc::clone(&quit);

        let handle = thread::Builder::new()
            .name("cadence-rec-border".to_string())
            .spawn(move || unsafe {
                let hinst: HINSTANCE = match GetModuleHandleW(None) {
                    Ok(m) => m.into(),
                    Err(_) => return,
                };

                let strip_class = w!("CadenceRecBorderStrip");
                let strip_brush = CreateSolidBrush(BLUE_BORDER_COLOR);
                let strip_wc = WNDCLASSW {
                    lpfnWndProc: Some(strip_wnd_proc),
                    hInstance: hinst,
                    hbrBackground: strip_brush,
                    lpszClassName: strip_class,
                    ..Default::default()
                };
                let _ = RegisterClassW(&strip_wc);

                let pill_class = w!("CadenceRecBorderPill");
                let pill_wc = WNDCLASSW {
                    lpfnWndProc: Some(pill_wnd_proc),
                    hInstance: hinst,
                    lpszClassName: pill_class,
                    ..Default::default()
                };
                let _ = RegisterClassW(&pill_wc);

                let ex_style = WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE
                    | WS_EX_TOOLWINDOW;

                let mut strips: [HWND; 4] = [HWND::default(); 4];
                for slot in &mut strips {
                    let Ok(h) = CreateWindowExW(
                        ex_style,
                        strip_class,
                        w!("Cadence Rec Border"),
                        WS_POPUP,
                        0,
                        0,
                        10,
                        10,
                        None,
                        None,
                        Some(hinst),
                        None,
                    ) else {
                        for created in strips {
                            if !created.0.is_null() {
                                let _ = DestroyWindow(created);
                            }
                        }
                        let _ = DeleteObject(HGDIOBJ(strip_brush.0));
                        return;
                    };
                    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 225, LWA_ALPHA);
                    *slot = h;
                }

                // NOTE: Do NOT call SetLayeredWindowAttributes on `pill` because it is rendered
                // via UpdateLayeredWindow(ULW_ALPHA) for true anti-aliased capsule corners + shadow.
                let Ok(pill) = CreateWindowExW(
                    ex_style,
                    pill_class,
                    w!("Cadence Rec Status"),
                    WS_POPUP,
                    0,
                    0,
                    260,
                    50,
                    None,
                    None,
                    Some(hinst),
                    None,
                ) else {
                    for s in strips {
                        let _ = DestroyWindow(s);
                    }
                    let _ = DeleteObject(HGDIOBJ(strip_brush.0));
                    return;
                };

                let mut active = ActiveTarget::None;
                let mut last_rect = RECT::default();
                let mut last_refresh = Instant::now();

                while !quit_thread.load(Ordering::Acquire) {
                    let mut latest: Option<BorderCmd> = None;
                    while let Ok(cmd) = rx.try_recv() {
                        latest = Some(cmd);
                    }

                    if let Some(cmd) = latest {
                        match cmd {
                            BorderCmd::Hide => {
                                active = ActiveTarget::None;
                                hide_all(&strips, pill);
                            }
                            BorderCmd::ShowScreen { label } => {
                                let model = PillModel::parse(&label);
                                if let Ok(mut g) = pill_model_slot().lock() {
                                    *g = model.clone();
                                }
                                let rect = primary_screen_rect();
                                position_overlay(&strips, pill, rect, &model);
                                last_rect = rect;
                                active = ActiveTarget::Screen;
                                last_refresh = Instant::now();
                            }
                            BorderCmd::ShowWindow { hwnd, label } => {
                                let model = PillModel::parse(&label);
                                if let Ok(mut g) = pill_model_slot().lock() {
                                    *g = model.clone();
                                }
                                if let Some(rect) = exact_visible_window_rect(hwnd) {
                                    position_overlay(&strips, pill, rect, &model);
                                    last_rect = rect;
                                } else {
                                    hide_all(&strips, pill);
                                    last_rect = RECT::default();
                                }
                                active = ActiveTarget::Window(hwnd);
                                last_refresh = Instant::now();
                            }
                        }
                    } else if let ActiveTarget::Window(hwnd) = active {
                        if last_refresh.elapsed() >= Duration::from_millis(100) {
                            last_refresh = Instant::now();
                            let h = HWND(hwnd as usize as *mut c_void);
                            if h.0.is_null() || !IsWindow(Some(h)).as_bool() {
                                active = ActiveTarget::None;
                                hide_all(&strips, pill);
                            } else if let Some(r) = exact_visible_window_rect(hwnd) {
                                if r.left != last_rect.left
                                    || r.top != last_rect.top
                                    || r.right != last_rect.right
                                    || r.bottom != last_rect.bottom
                                {
                                    let model = pill_model_slot()
                                        .lock()
                                        .map(|g| g.clone())
                                        .unwrap_or_else(|_| PillModel::Plain {
                                            text: String::new(),
                                        });
                                    position_overlay(&strips, pill, r, &model);
                                    last_rect = r;
                                } else {
                                    reassert_topmost(&strips, pill);
                                }
                            } else {
                                hide_all(&strips, pill);
                                last_rect = RECT::default();
                            }
                        }
                    }

                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }

                    let sleep_ms = if matches!(active, ActiveTarget::None) {
                        40
                    } else {
                        20
                    };
                    thread::sleep(Duration::from_millis(sleep_ms));
                }

                for s in strips {
                    let _ = DestroyWindow(s);
                }
                let _ = DestroyWindow(pill);
                let _ = DeleteObject(HGDIOBJ(strip_brush.0));
            })
            .ok();

        Self { tx, quit, handle }
    }

    pub fn show_screen(&self, label: impl Into<String>) {
        let _ = self.tx.try_send(BorderCmd::ShowScreen {
            label: label.into(),
        });
    }

    pub fn show_window(&self, hwnd: isize, label: impl Into<String>) {
        let _ = self.tx.try_send(BorderCmd::ShowWindow {
            hwnd,
            label: label.into(),
        });
    }

    pub fn hide(&self) {
        let _ = self.tx.try_send(BorderCmd::Hide);
    }

    pub fn shutdown(&mut self) {
        self.quit.store(true, Ordering::Release);
        let _ = self.tx.try_send(BorderCmd::Hide);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for RecordingOverlay {
    fn drop(&mut self) {
        self.shutdown();
    }
}

unsafe fn primary_screen_rect() -> RECT {
    RECT {
        left: 0,
        top: 0,
        right: GetSystemMetrics(SM_CXSCREEN).max(320),
        bottom: GetSystemMetrics(SM_CYSCREEN).max(240),
    }
}

unsafe fn monitor_dpi_for_rect(rect: &RECT) -> i32 {
    let mon = MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST);
    if !mon.0.is_null() {
        let mut dx: u32 = 96;
        let mut dy: u32 = 96;
        if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() && dx >= 72 {
            return dx.min(384) as i32;
        }
    }
    96
}

#[inline]
fn scale_dpi(px: i32, dpi: i32) -> i32 {
    (px * dpi + 48) / 96
}

/// Returns the exact visible outer bounds of `hwnd` using DWMWA_EXTENDED_FRAME_BOUNDS
/// (stripping Windows 10/11's invisible 7px shadow frame), clamped to its monitor so
/// maximized/borderless windows always keep all 4 blue strips visibly inside the screen.
unsafe fn exact_visible_window_rect(hwnd: isize) -> Option<RECT> {
    let h = HWND(hwnd as usize as *mut c_void);
    if h.0.is_null() || !IsWindow(Some(h)).as_bool() || IsIconic(h).as_bool() {
        return None;
    }
    let mut r = RECT::default();
    let dwm_ok = DwmGetWindowAttribute(
        h,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        &mut r as *mut RECT as *mut c_void,
        std::mem::size_of::<RECT>() as u32,
    )
    .is_ok();
    if !dwm_ok && GetWindowRect(h, &mut r).is_err() {
        return None;
    }

    let mon = MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST);
    if !mon.0.is_null() {
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let m = mi.rcMonitor;
            r.left = r.left.max(m.left);
            r.top = r.top.max(m.top);
            r.right = r.right.min(m.right);
            r.bottom = r.bottom.min(m.bottom);
        }
    }

    if r.right - r.left < 40 || r.bottom - r.top < 40 {
        return None;
    }
    Some(r)
}

unsafe fn reassert_topmost(strips: &[HWND; 4], pill: HWND) {
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
    for &s in strips {
        let _ = SetWindowPos(s, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
    let _ = SetWindowPos(pill, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
}

unsafe fn hide_all(strips: &[HWND; 4], pill: HWND) {
    for &s in strips {
        let _ = ShowWindow(s, SW_HIDE);
    }
    let _ = ShowWindow(pill, SW_HIDE);
}

unsafe fn position_overlay(strips: &[HWND; 4], pill: HWND, rect: RECT, model: &PillModel) {
    let w = (rect.right - rect.left).max(BORDER_THICKNESS * 2);
    let h = (rect.bottom - rect.top).max(BORDER_THICKNESS * 2);
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    let _ = SetWindowPos(
        strips[0],
        Some(HWND_TOPMOST),
        rect.left,
        rect.top,
        w,
        BORDER_THICKNESS,
        flags,
    );
    let _ = SetWindowPos(
        strips[1],
        Some(HWND_TOPMOST),
        rect.left,
        rect.bottom - BORDER_THICKNESS,
        w,
        BORDER_THICKNESS,
        flags,
    );
    let _ = SetWindowPos(
        strips[2],
        Some(HWND_TOPMOST),
        rect.left,
        rect.top,
        BORDER_THICKNESS,
        h,
        flags,
    );
    let _ = SetWindowPos(
        strips[3],
        Some(HWND_TOPMOST),
        rect.right - BORDER_THICKNESS,
        rect.top,
        BORDER_THICKNESS,
        h,
        flags,
    );

    render_pill_layered(pill, model, rect);
}

#[inline]
fn sdf_rounded_rect(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let out_x = qx.max(0.0);
    let out_y = qy.max(0.0);
    (out_x * out_x + out_y * out_y).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn blend_straight(dst: &mut (u8, u8, u8, u8), sr: u8, sg: u8, sb: u8, sa: f32) {
    if sa <= 0.001 {
        return;
    }
    let sa = sa.clamp(0.0, 1.0);
    let da = dst.3 as f32 / 255.0;
    let out_a = sa + da * (1.0 - sa);
    if out_a <= 0.001 {
        return;
    }
    let r = (sr as f32 * sa + dst.0 as f32 * da * (1.0 - sa)) / out_a;
    let g = (sg as f32 * sa + dst.1 as f32 * da * (1.0 - sa)) / out_a;
    let b = (sb as f32 * sa + dst.2 as f32 * da * (1.0 - sa)) / out_a;
    *dst = (
        r.round().clamp(0.0, 255.0) as u8,
        g.round().clamp(0.0, 255.0) as u8,
        b.round().clamp(0.0, 255.0) as u8,
        (out_a * 255.0).round().clamp(0.0, 255.0) as u8,
    );
}

#[inline]
fn put_dib_px(buf: &mut [u32], alpha_buf: &mut [u8], idx: usize, px: (u8, u8, u8, u8)) {
    buf[idx] = ((px.0 as u32) << 16) | ((px.1 as u32) << 8) | (px.2 as u32);
    alpha_buf[idx] = px.3;
}

unsafe fn make_font(height: i32, bold: bool) -> windows::Win32::Graphics::Gdi::HFONT {
    CreateFontW(
        -height,
        0,
        0,
        0,
        if bold {
            FW_BOLD.0 as i32
        } else {
            FW_SEMIBOLD.0 as i32
        },
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        CLEARTYPE_QUALITY,
        (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
        w!("Segoe UI"),
    )
}

unsafe fn measure_text(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    font: windows::Win32::Graphics::Gdi::HFONT,
    text: &str,
) -> i32 {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return 0;
    }
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    let mut sz = SIZE::default();
    let _ = GetTextExtentPoint32W(hdc, &wide, &mut sz);
    let _ = SelectObject(hdc, old);
    sz.cx.max(0)
}

unsafe fn draw_label(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    font: windows::Win32::Graphics::Gdi::HFONT,
    color: COLORREF,
    text: &str,
    mut rc: RECT,
) {
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return;
    }
    let old = SelectObject(hdc, HGDIOBJ(font.0));
    SetTextColor(hdc, color);
    let _ = DrawTextW(
        hdc,
        &mut wide,
        &mut rc,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
    );
    let _ = SelectObject(hdc, old);
}

unsafe fn render_pill_layered(pill: HWND, model: &PillModel, target_rect: RECT) {
    let dpi = monitor_dpi_for_rect(&target_rect);
    let s = |v: i32| scale_dpi(v, dpi);

    let mem_dc = CreateCompatibleDC(None);
    if mem_dc.0.is_null() {
        return;
    }

    let font_primary_bold = make_font(s(12), true);
    let font_primary = make_font(s(12), false);
    let font_small = make_font(s(11), false);

    let pill_h = s(34);
    let pad_x = s(10);
    let pad_top = s(4);
    let pad_bottom = s(12);
    let left_pad = s(14);
    let right_pad = s(10);
    let dot_r = 4.0 * (dpi as f32 / 96.0);
    let dot_slot = s(8);
    let dot_gap = s(8);
    let badge_h = s(20);
    let badge_r = s(5) as f32;

    struct LayoutSpan {
        x: i32,
        w: i32,
        y: i32,
        h: i32,
        text: String,
        color: COLORREF,
        bold: bool,
        small: bool,
    }

    struct BadgeSpec {
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        fill: (u8, u8, u8),
        border: (u8, u8, u8),
    }

    let mut spans: Vec<LayoutSpan> = Vec::with_capacity(4);
    let mut dot_color = RGB_RED;
    let mut dot_peak = 0.48_f32;
    let mut show_dot = true;
    let mut divider_x: Option<i32> = None;
    let mut badge_rect: Option<BadgeSpec> = None;

    let mut cur_x = pad_x + left_pad;
    let cy = pad_top + pill_h / 2;

    match model {
        PillModel::Recording { stop_key } => {
            dot_color = RGB_RED;
            dot_peak = 0.50;
            let dot_cx = cur_x + dot_slot / 2;
            cur_x += dot_slot + dot_gap;

            let rec_w = measure_text(mem_dc, font_primary_bold, "REC") + s(2);
            spans.push(LayoutSpan {
                x: cur_x,
                w: rec_w,
                y: pad_top,
                h: pill_h,
                text: "REC".to_string(),
                color: COL_TEXT_PRIMARY,
                bold: true,
                small: false,
            });
            cur_x += rec_w + s(10);

            divider_x = Some(cur_x);
            cur_x += 1 + s(10);

            let stop_w = measure_text(mem_dc, font_small, "STOP") + s(2);
            spans.push(LayoutSpan {
                x: cur_x,
                w: stop_w,
                y: pad_top,
                h: pill_h,
                text: "STOP".to_string(),
                color: COL_TEXT_MUTED,
                bold: false,
                small: true,
            });
            cur_x += stop_w + s(7);

            let key_tw = measure_text(mem_dc, font_small, stop_key);
            let bw = (key_tw + s(14)).max(s(26));
            let by = cy - badge_h / 2;
            badge_rect = Some(BadgeSpec {
                x: cur_x as f32,
                y: by as f32,
                w: bw as f32,
                h: badge_h as f32,
                fill: RGB_KEYCAP_FILL,
                border: RGB_KEYCAP_BORDER,
            });
            spans.push(LayoutSpan {
                x: cur_x,
                w: bw,
                y: by,
                h: badge_h,
                text: stop_key.clone(),
                color: COL_TEXT_WHITE,
                bold: false,
                small: true,
            });
            cur_x += bw + right_pad;
            let _ = dot_cx;
        }
        PillModel::Countdown { seconds } => {
            dot_color = RGB_AMBER;
            dot_peak = 0.45;
            cur_x += dot_slot + dot_gap;

            let lbl = "STARTING IN";
            let lbl_w = measure_text(mem_dc, font_primary, lbl) + s(2);
            spans.push(LayoutSpan {
                x: cur_x,
                w: lbl_w,
                y: pad_top,
                h: pill_h,
                text: lbl.to_string(),
                color: COL_TEXT_PRIMARY,
                bold: false,
                small: false,
            });
            cur_x += lbl_w + s(8);

            let sec_tw = measure_text(mem_dc, font_primary_bold, seconds);
            let bw = (sec_tw + s(14)).max(s(24));
            let by = cy - badge_h / 2;
            badge_rect = Some(BadgeSpec {
                x: cur_x as f32,
                y: by as f32,
                w: bw as f32,
                h: badge_h as f32,
                fill: RGB_COUNT_FILL,
                border: RGB_COUNT_BORDER,
            });
            spans.push(LayoutSpan {
                x: cur_x,
                w: bw,
                y: by,
                h: badge_h,
                text: seconds.clone(),
                color: COL_TEXT_AMBER,
                bold: true,
                small: false,
            });
            cur_x += bw + right_pad;
        }
        PillModel::Plain { text } => {
            show_dot = false;
            let tw = (measure_text(mem_dc, font_primary, text) + s(12)).max(s(80));
            spans.push(LayoutSpan {
                x: cur_x,
                w: tw,
                y: pad_top,
                h: pill_h,
                text: text.clone(),
                color: COL_TEXT_PRIMARY,
                bold: false,
                small: false,
            });
            cur_x += tw + right_pad;
        }
    }

    let pill_w = (cur_x - pad_x).clamp(s(96), s(640));
    let win_w = pill_w + pad_x * 2;
    let win_h = pill_h + pad_top + pad_bottom;

    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: win_w,
            biHeight: -win_h, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };

    let mut bits: *mut c_void = std::ptr::null_mut();
    let Ok(hbmp) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits, None, 0) else {
        let _ = DeleteObject(HGDIOBJ(font_primary_bold.0));
        let _ = DeleteObject(HGDIOBJ(font_primary.0));
        let _ = DeleteObject(HGDIOBJ(font_small.0));
        let _ = DeleteDC(mem_dc);
        return;
    };
    if bits.is_null() {
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = DeleteObject(HGDIOBJ(font_primary_bold.0));
        let _ = DeleteObject(HGDIOBJ(font_primary.0));
        let _ = DeleteObject(HGDIOBJ(font_small.0));
        let _ = DeleteDC(mem_dc);
        return;
    }

    let old_bmp = SelectObject(mem_dc, HGDIOBJ(hbmp.0));
    let Some(pixel_count) = (win_w as usize).checked_mul(win_h as usize) else {
        let _ = SelectObject(mem_dc, old_bmp);
        let _ = DeleteObject(HGDIOBJ(hbmp.0));
        let _ = DeleteObject(HGDIOBJ(font_primary_bold.0));
        let _ = DeleteObject(HGDIOBJ(font_primary.0));
        let _ = DeleteObject(HGDIOBJ(font_small.0));
        let _ = DeleteDC(mem_dc);
        return;
    };
    let pixels = std::slice::from_raw_parts_mut(bits as *mut u32, pixel_count);
    let mut alpha_buf = vec![0u8; pixel_count];

    let pill_cx = pad_x as f32 + pill_w as f32 * 0.5;
    let pill_cy = pad_top as f32 + pill_h as f32 * 0.5;
    let pill_hx = pill_w as f32 * 0.5;
    let pill_hy = pill_h as f32 * 0.5;
    let pill_r = pill_hy; // true capsule
    let shadow_off_y = s(3) as f32;
    let shadow_spread = s(8) as f32;
    let dot_cx = (pad_x + left_pad + dot_slot / 2) as f32;
    let dot_cy = pill_cy;
    let glow_outer = 9.2 * (dpi as f32 / 96.0);
    let div_y0 = (cy - s(7)) as f32;
    let div_y1 = (cy + s(7)) as f32;

    // Pass 1: SDF anti-aliased shadow, capsule fill/border, radial glowing dot, divider, badge.
    for y in 0..win_h {
        let fy = y as f32 + 0.5;
        for x in 0..win_w {
            let fx = x as f32 + 0.5;
            let mut px = (0u8, 0u8, 0u8, 0u8);

            // Soft drop shadow beneath capsule
            let ds = sdf_rounded_rect(fx, fy - shadow_off_y, pill_cx, pill_cy, pill_hx, pill_hy, pill_r);
            if ds < shadow_spread {
                let t = (1.0 - (ds.max(0.0) / shadow_spread)).clamp(0.0, 1.0);
                let sa = t * t * 0.34;
                blend_straight(&mut px, 0, 0, 0, sa);
            }

            // Capsule body (alpha 244/255)
            let d = sdf_rounded_rect(fx, fy, pill_cx, pill_cy, pill_hx, pill_hy, pill_r);
            let body_cov = (0.5 - d).clamp(0.0, 1.0);
            if body_cov > 0.001 {
                blend_straight(&mut px, RGB_PILL_BG.0, RGB_PILL_BG.1, RGB_PILL_BG.2, body_cov * 0.955);

                // Subtle top inner sheen
                if fy < pill_cy - pill_hy * 0.45 && d < -0.8 {
                    let sheen_t = 1.0 - ((fy - (pad_top as f32)) / (pill_hy * 0.55)).clamp(0.0, 1.0);
                    blend_straight(
                        &mut px,
                        RGB_PILL_SHEEN.0,
                        RGB_PILL_SHEEN.1,
                        RGB_PILL_SHEEN.2,
                        sheen_t * 0.14 * body_cov,
                    );
                }

                // Crisp 1px outer hairline border
                let border_cov = (1.0 - (d + 0.5).abs()).clamp(0.0, 1.0);
                if border_cov > 0.001 {
                    blend_straight(
                        &mut px,
                        RGB_PILL_BORDER.0,
                        RGB_PILL_BORDER.1,
                        RGB_PILL_BORDER.2,
                        border_cov * 0.95,
                    );
                }

                // Glowing circular status dot
                if show_dot {
                    let dd = ((fx - dot_cx).powi(2) + (fy - dot_cy).powi(2)).sqrt();
                    if dd < glow_outer {
                        let gt = (1.0 - ((dd - dot_r).max(0.0) / (glow_outer - dot_r))).clamp(0.0, 1.0);
                        blend_straight(&mut px, dot_color.0, dot_color.1, dot_color.2, gt * gt * dot_peak);
                    }
                    let core_cov = (0.5 - (dd - dot_r)).clamp(0.0, 1.0);
                    if core_cov > 0.001 {
                        blend_straight(&mut px, dot_color.0, dot_color.1, dot_color.2, core_cov);
                    }
                }

                // 1px vertical divider
                if let Some(dx) = divider_x {
                    if x == dx && fy >= div_y0 && fy <= div_y1 {
                        blend_straight(&mut px, RGB_DIVIDER.0, RGB_DIVIDER.1, RGB_DIVIDER.2, 0.95);
                    }
                }

                // Keycap / countdown rounded badge
                if let Some(ref b) = badge_rect {
                    let bd = sdf_rounded_rect(
                        fx,
                        fy,
                        b.x + b.w * 0.5,
                        b.y + b.h * 0.5,
                        b.w * 0.5,
                        b.h * 0.5,
                        badge_r,
                    );
                    let bcov = (0.5 - bd).clamp(0.0, 1.0);
                    if bcov > 0.001 {
                        blend_straight(&mut px, b.fill.0, b.fill.1, b.fill.2, bcov);
                        let bbc = (1.0 - (bd + 0.5).abs()).clamp(0.0, 1.0);
                        if bbc > 0.001 {
                            blend_straight(&mut px, b.border.0, b.border.1, b.border.2, bbc);
                        }
                    }
                }
            }

            put_dib_px(pixels, &mut alpha_buf, (y * win_w + x) as usize, px);
        }
    }

    // Pass 2: Draw crisp ClearType text over opaque interior straight-RGB pixels.
    SetBkMode(mem_dc, TRANSPARENT);
    for sp in &spans {
        let f = if sp.small {
            font_small
        } else if sp.bold {
            font_primary_bold
        } else {
            font_primary
        };
        let rc = RECT {
            left: sp.x,
            top: sp.y,
            right: sp.x + sp.w,
            bottom: sp.y + sp.h,
        };
        draw_label(mem_dc, f, sp.color, &sp.text, rc);
    }

    // Pass 3: Restore alpha from alpha_buf (GDI zeroes alpha on text pixels) and premultiply.
    for i in 0..pixel_count {
        let a = alpha_buf[i] as u32;
        if a == 0 {
            pixels[i] = 0;
        } else {
            let p = pixels[i];
            let r = (((p >> 16) & 0xFF) * a + 127) / 255;
            let g = (((p >> 8) & 0xFF) * a + 127) / 255;
            let b = ((p & 0xFF) * a + 127) / 255;
            pixels[i] = (a << 24) | (r << 16) | (g << 8) | b;
        }
    }

    let w = target_rect.right - target_rect.left;
    let px_pos = target_rect.left + (w - win_w) / 2;
    let py_pos = (target_rect.top + BORDER_THICKNESS + s(8) - pad_top).max(4);

    let pt_dst = POINT {
        x: px_pos,
        y: py_pos,
    };
    let sz = SIZE {
        cx: win_w,
        cy: win_h,
    };
    let pt_src = POINT { x: 0, y: 0 };
    let blend = BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: 255,
        AlphaFormat: AC_SRC_ALPHA as u8,
    };

    let _ = UpdateLayeredWindow(
        pill,
        None,
        Some(&pt_dst),
        Some(&sz),
        Some(mem_dc),
        Some(&pt_src),
        COLORREF(0),
        Some(&blend),
        ULW_ALPHA,
    );
    let _ = SetWindowPos(
        pill,
        Some(HWND_TOPMOST),
        0,
        0,
        0,
        0,
        SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW,
    );

    let _ = SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(HGDIOBJ(hbmp.0));
    let _ = DeleteObject(HGDIOBJ(font_primary_bold.0));
    let _ = DeleteObject(HGDIOBJ(font_primary.0));
    let _ = DeleteObject(HGDIOBJ(font_small.0));
    let _ = DeleteDC(mem_dc);
}

unsafe extern "system" fn strip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn pill_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => LRESULT(1),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::PillModel;

    #[test]
    fn parses_countdown_recording_and_plain_labels() {
        assert_eq!(
            PillModel::parse("STARTING IN 3"),
            PillModel::Countdown {
                seconds: "3".to_string()
            }
        );
        assert_eq!(
            PillModel::parse("REC  |  STOP: Ctrl+Shift+F9"),
            PillModel::Recording {
                stop_key: "Ctrl+Shift+F9".to_string()
            }
        );
        assert_eq!(
            PillModel::parse("Custom status"),
            PillModel::Plain {
                text: "Custom status".to_string()
            }
        );
    }
}
