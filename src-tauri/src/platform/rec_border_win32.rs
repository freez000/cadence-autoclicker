use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Sender};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    FrameRect, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, SelectObject, SetBkMode,
    SetTextColor, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH,
    DT_CENTER, DT_SINGLELINE, DT_VCENTER, FF_DONTCARE, FW_SEMIBOLD, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect,
    GetSystemMetrics, GetWindowRect, IsIconic, IsWindow, PeekMessageW, RegisterClassW,
    SetLayeredWindowAttributes, SetWindowPos, ShowWindow, TranslateMessage, HTTRANSPARENT,
    HWND_TOPMOST, LWA_ALPHA, MA_NOACTIVATE, MSG, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_PAINT, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const BORDER_THICKNESS: i32 = 4;
const PILL_WIDTH: i32 = 248;
const PILL_HEIGHT: i32 = 30;
// BGR COLORREF for #3b82f6 (Cadence accent blue)
const BLUE_BORDER_COLOR: COLORREF = COLORREF(0x00F6_823B);
// BGR COLORREF for #0b1322 (deep dark slate-blue pill background)
const PILL_BG_COLOR: COLORREF = COLORREF(0x0022_130B);
const PILL_TEXT_COLOR: COLORREF = COLORREF(0x00FF_FFFF);

fn pill_text_slot() -> &'static Mutex<String> {
    static TEXT: OnceLock<Mutex<String>> = OnceLock::new();
    TEXT.get_or_init(|| Mutex::new(String::new()))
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

/// Pure-Win32 layered click-through blue recording border & status/countdown pill.
/// Runs on a lightweight background thread (< 50 KB RAM, zero WebView2 overhead).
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

                let Ok(pill) = CreateWindowExW(
                    ex_style,
                    pill_class,
                    w!("Cadence Rec Status"),
                    WS_POPUP,
                    0,
                    0,
                    PILL_WIDTH,
                    PILL_HEIGHT,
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
                let _ = SetLayeredWindowAttributes(pill, COLORREF(0), 240, LWA_ALPHA);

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
                                set_pill_text(pill, label);
                                let rect = primary_screen_rect();
                                position_overlay(&strips, pill, rect);
                                last_rect = rect;
                                active = ActiveTarget::Screen;
                                last_refresh = Instant::now();
                            }
                            BorderCmd::ShowWindow { hwnd, label } => {
                                set_pill_text(pill, label);
                                if let Some(rect) = exact_visible_window_rect(hwnd) {
                                    position_overlay(&strips, pill, rect);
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
                                    position_overlay(&strips, pill, r);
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

/// Returns the exact visible outer bounds of `hwnd` using DWMWA_EXTENDED_FRAME_BOUNDS
/// (stripping Windows 10/11's invisible 7px shadow frame), clamped to its monitor so
/// maximized/borderless windows always keep all 4 blue strips visibly inside the screen.
/// Returns `None` if the window is missing or minimized.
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

unsafe fn set_pill_text(pill: HWND, text: String) {
    if let Ok(mut g) = pill_text_slot().lock() {
        *g = text;
    }
    let _ = InvalidateRect(Some(pill), None, true);
}

unsafe fn hide_all(strips: &[HWND; 4], pill: HWND) {
    for &s in strips {
        let _ = ShowWindow(s, SW_HIDE);
    }
    let _ = ShowWindow(pill, SW_HIDE);
}

unsafe fn position_overlay(strips: &[HWND; 4], pill: HWND, rect: RECT) {
    let w = (rect.right - rect.left).max(BORDER_THICKNESS * 2);
    let h = (rect.bottom - rect.top).max(BORDER_THICKNESS * 2);
    let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
    // Top, Bottom, Left, Right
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

    let px = rect.left + (w - PILL_WIDTH) / 2;
    let py = (rect.top + BORDER_THICKNESS + 6).max(4);
    let _ = SetWindowPos(
        pill,
        Some(HWND_TOPMOST),
        px,
        py,
        PILL_WIDTH,
        PILL_HEIGHT,
        flags,
    );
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
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            if !hdc.0.is_null() {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);

                let bg_brush = CreateSolidBrush(PILL_BG_COLOR);
                let border_brush = CreateSolidBrush(BLUE_BORDER_COLOR);
                let _ = FillRect(hdc, &rc, bg_brush);
                let _ = FrameRect(hdc, &rc, border_brush);

                let font = CreateFontW(
                    -13,
                    0,
                    0,
                    0,
                    FW_SEMIBOLD.0 as i32,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET,
                    OUT_DEFAULT_PRECIS,
                    CLIP_DEFAULT_PRECIS,
                    CLEARTYPE_QUALITY,
                    (DEFAULT_PITCH.0 | FF_DONTCARE.0) as u32,
                    w!("Segoe UI"),
                );
                let old_font = SelectObject(hdc, HGDIOBJ(font.0));
                SetBkMode(hdc, TRANSPARENT);
                SetTextColor(hdc, PILL_TEXT_COLOR);

                let text = pill_text_slot()
                    .lock()
                    .map(|g| g.clone())
                    .unwrap_or_default();
                let mut wide: Vec<u16> = text.encode_utf16().collect();
                if !wide.is_empty() {
                    let _ = DrawTextW(
                        hdc,
                        &mut wide,
                        &mut rc,
                        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
                    );
                }

                let _ = SelectObject(hdc, old_font);
                let _ = DeleteObject(HGDIOBJ(font.0));
                let _ = DeleteObject(HGDIOBJ(border_brush.0));
                let _ = DeleteObject(HGDIOBJ(bg_brush.0));
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
