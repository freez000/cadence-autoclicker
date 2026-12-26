use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::WebviewWindow;
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreateRoundRectRgn, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW, Ellipse, EndPaint,
    FillRect, FrameRect, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, SelectObject,
    SetBkMode, SetTextColor, SetWindowRgn, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_QUALITY,
    DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FW_BOLD,
    FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
    OUT_DEFAULT_PRECIS, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetClientRect, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, PostMessageW, PostQuitMessage, RegisterClassW,
    SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos, ShowWindow, TranslateMessage,
    UnregisterClassW, GWL_EXSTYLE, HTCAPTION, HWND_TOPMOST, LWA_ALPHA, MA_NOACTIVATE, MSG,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, WM_APP, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_EXITSIZEMOVE,
    WM_MOUSEACTIVATE, WM_NCHITTEST, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

use crate::models::{GuardStatus, HudCorner};

const LOGICAL_W: f32 = 244.0;
const LOGICAL_H: f32 = 92.0;
const LOGICAL_MARGIN: f32 = 16.0;

const WM_APP_UPDATE: u32 = WM_APP + 41;
const WM_APP_QUIT: u32 = WM_APP + 42;

// BGR COLORREF helpers
const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    COLORREF((r as u32) | ((g as u32) << 8) | ((b as u32) << 16))
}

const COL_BG: COLORREF = rgb(10, 10, 10);
const COL_BORDER_IDLE: COLORREF = rgb(58, 58, 58);
const COL_BORDER_ACTIVE: COLORREF = rgb(34, 197, 94);
const COL_BORDER_GUARD: COLORREF = rgb(245, 158, 11);
const COL_DIVIDER: COLORREF = rgb(36, 36, 36);
const COL_TEXT_PEAK: COLORREF = rgb(255, 255, 255);
const COL_TEXT_PRIMARY: COLORREF = rgb(228, 228, 231);
const COL_TEXT_MUTED: COLORREF = rgb(138, 138, 138);
const COL_TEXT_DIM: COLORREF = rgb(88, 88, 88);
const COL_DOT_IDLE: COLORREF = rgb(120, 48, 48);
const COL_DOT_ACTIVE: COLORREF = rgb(34, 197, 94);
const COL_DOT_GUARD: COLORREF = rgb(245, 158, 11);
const COL_BADGE_IDLE_BG: COLORREF = rgb(18, 18, 18);
const COL_BADGE_IDLE_BORDER: COLORREF = rgb(72, 72, 72);
const COL_BADGE_ACTIVE_BG: COLORREF = rgb(245, 245, 245);
const COL_BADGE_ACTIVE_TEXT: COLORREF = rgb(10, 10, 10);
const COL_BADGE_GUARD_BG: COLORREF = rgb(44, 30, 8);
const COL_MOD_ON_BG: COLORREF = rgb(235, 235, 235);
const COL_MOD_ON_TEXT: COLORREF = rgb(12, 12, 12);
const COL_MOD_OFF_BG: COLORREF = rgb(20, 20, 20);
const COL_MOD_OFF_BORDER: COLORREF = rgb(52, 52, 52);
const COL_MOD_OFF_TEXT: COLORREF = rgb(95, 95, 95);

pub fn extract_hwnd(window: &WebviewWindow) -> Option<isize> {
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HudViewState {
    pub visible: bool,
    pub click_through: bool,
    pub corner: HudCorner,
    pub custom_x: Option<i32>,
    pub custom_y: Option<i32>,
    pub show_rate: bool,
    pub show_count: bool,
    pub show_target: bool,
    pub profile_name: String,
    pub mouse_running: bool,
    pub keyboard_running: bool,
    pub macro_running: bool,
    pub guard: GuardStatus,
    pub rate_text: String,
    pub ops_count: u64,
    pub target_label: String,
    pub target_locked: bool,
    pub hotkey_label: String,
}

impl HudViewState {
    pub fn visual_eq(&self, other: &Self) -> bool {
        self.show_rate == other.show_rate
            && self.show_count == other.show_count
            && self.show_target == other.show_target
            && self.profile_name == other.profile_name
            && self.mouse_running == other.mouse_running
            && self.keyboard_running == other.keyboard_running
            && self.macro_running == other.macro_running
            && self.guard == other.guard
            && self.rate_text == other.rate_text
            && self.ops_count == other.ops_count
            && self.target_label == other.target_label
            && self.target_locked == other.target_locked
            && self.hotkey_label == other.hotkey_label
    }

    pub fn position_eq(&self, other: &Self) -> bool {
        self.corner == other.corner
            && self.custom_x == other.custom_x
            && self.custom_y == other.custom_y
    }
}

struct HudWindowContext {
    shared: Arc<Mutex<Option<HudViewState>>>,
    on_moved: Arc<dyn Fn(i32, i32) + Send + Sync>,
    applied: Option<HudViewState>,
    dpi: u32,
}

/// Pure-Win32 layered Floating HUD overlay (~0.5 MB RAM, 0% idle CPU, zero WebView2 renderer).
/// Uses blocking `GetMessageW` so idle wakeups are strictly 0 Hz.
pub struct NativeHudOverlay {
    shared: Arc<Mutex<Option<HudViewState>>>,
    hwnd: Arc<AtomicIsize>,
    quit: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl NativeHudOverlay {
    pub fn start(
        initial: HudViewState,
        on_hwnd: Arc<dyn Fn(Option<isize>) + Send + Sync>,
        on_moved: Arc<dyn Fn(i32, i32) + Send + Sync>,
    ) -> Self {
        let shared = Arc::new(Mutex::new(Some(initial)));
        let shared_thread = Arc::clone(&shared);
        let hwnd_store = Arc::new(AtomicIsize::new(0));
        let hwnd_thread = Arc::clone(&hwnd_store);
        let quit = Arc::new(AtomicBool::new(false));
        let quit_thread = Arc::clone(&quit);

        let (ready_tx, ready_rx) = crossbeam_channel::bounded::<()>(1);

        let handle = thread::Builder::new()
            .name("cadence-hud".to_string())
            .spawn(move || unsafe {
                let hinst: HINSTANCE = match GetModuleHandleW(None) {
                    Ok(m) => m.into(),
                    Err(_) => {
                        let _ = ready_tx.send(());
                        return;
                    }
                };

                let class_name = w!("CadenceNativeHudClass");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(hud_wnd_proc),
                    hInstance: hinst,
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                // Keep HudWindowContext owned on this thread's stack so WM_NCDESTROY
                // cannot double-free it if CreateWindowExW fails after WM_NCCREATE.
                let mut ctx = HudWindowContext {
                    shared: shared_thread,
                    on_moved,
                    applied: None,
                    dpi: 96,
                };
                let ctx_ptr = &mut ctx as *mut HudWindowContext;

                let ex_style =
                    WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW;

                let Ok(hwnd) = CreateWindowExW(
                    ex_style,
                    class_name,
                    w!("Cadence HUD"),
                    WS_POPUP,
                    0,
                    0,
                    LOGICAL_W as i32,
                    LOGICAL_H as i32,
                    None,
                    None,
                    Some(hinst),
                    Some(ctx_ptr as *const c_void),
                ) else {
                    let _ = UnregisterClassW(class_name, Some(hinst));
                    let _ = ready_tx.send(());
                    return;
                };

                let dpi = {
                    let d = GetDpiForWindow(hwnd);
                    if d == 0 {
                        96
                    } else {
                        d
                    }
                };
                ctx.dpi = dpi;
                let (w_px, h_px) = scaled_size(dpi);
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOPMOST),
                    0,
                    0,
                    w_px,
                    h_px,
                    SWP_NOMOVE | SWP_NOACTIVATE,
                );
                apply_rounded_corners(hwnd, w_px, h_px, dpi);
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 240, LWA_ALPHA);

                let raw = hwnd.0 as usize as isize;
                hwnd_thread.store(raw, Ordering::SeqCst);

                // Check quit flag AFTER publishing hwnd so shutdown() after a ready_rx
                // timeout can never deadlock waiting on GetMessageW.
                if quit_thread.load(Ordering::SeqCst) {
                    let _ = DestroyWindow(hwnd);
                    hwnd_thread.store(0, Ordering::Release);
                    let _ = UnregisterClassW(class_name, Some(hinst));
                    let _ = ready_tx.send(());
                    return;
                }

                on_hwnd(Some(raw));
                apply_pending_state(hwnd, &mut ctx, true);
                let _ = ready_tx.send(());

                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }

                on_hwnd(None);
                hwnd_thread.store(0, Ordering::Release);
                let _ = UnregisterClassW(class_name, Some(hinst));
            })
            .ok();

        let _ = ready_rx.recv_timeout(std::time::Duration::from_millis(500));

        Self {
            shared,
            hwnd: hwnd_store,
            quit,
            handle,
        }
    }

    pub fn update(&self, state: HudViewState) {
        if let Ok(mut g) = self.shared.lock() {
            *g = Some(state);
        }
        let raw = self.hwnd.load(Ordering::Acquire);
        if raw != 0 {
            let hwnd = HWND(raw as usize as *mut c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_UPDATE, WPARAM(0), LPARAM(0));
            }
        }
    }

    pub fn shutdown(&mut self) {
        self.quit.store(true, Ordering::SeqCst);
        let raw = self.hwnd.load(Ordering::SeqCst);
        if raw != 0 {
            let hwnd = HWND(raw as usize as *mut c_void);
            unsafe {
                let _ = PostMessageW(Some(hwnd), WM_APP_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for NativeHudOverlay {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn scale_px(logical: f32, dpi: u32) -> i32 {
    ((logical * dpi as f32) / 96.0).round() as i32
}

fn scaled_size(dpi: u32) -> (i32, i32) {
    (scale_px(LOGICAL_W, dpi), scale_px(LOGICAL_H, dpi))
}

unsafe fn apply_rounded_corners(hwnd: HWND, w: i32, h: i32, dpi: u32) {
    let pref = DWMWCP_ROUND;
    let dwm_res = DwmSetWindowAttribute(
        hwnd,
        DWMWA_WINDOW_CORNER_PREFERENCE,
        &pref as *const _ as *const c_void,
        std::mem::size_of_val(&pref) as u32,
    );
    if dwm_res.is_err() {
        let radius = scale_px(16.0, dpi);
        let rgn = CreateRoundRectRgn(0, 0, w + 1, h + 1, radius, radius);
        if !rgn.0.is_null() && SetWindowRgn(hwnd, Some(rgn), true) == 0 {
            let _ = DeleteObject(HGDIOBJ(rgn.0));
        }
    }
}

unsafe fn compute_position(
    corner: HudCorner,
    custom_x: Option<i32>,
    custom_y: Option<i32>,
    w_px: i32,
    h_px: i32,
    dpi: u32,
) -> (i32, i32) {
    if matches!(corner, HudCorner::Custom) {
        if let (Some(x), Some(y)) = (custom_x, custom_y) {
            return (x, y);
        }
    }
    let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
    let mut info = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let area = if GetMonitorInfoW(mon, &mut info).as_bool() {
        info.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    };
    let margin = scale_px(LOGICAL_MARGIN, dpi);
    match corner {
        HudCorner::TopLeft => (area.left + margin, area.top + margin),
        HudCorner::BottomLeft => (area.left + margin, area.bottom - h_px - margin),
        HudCorner::BottomRight => (area.right - w_px - margin, area.bottom - h_px - margin),
        HudCorner::TopRight | HudCorner::Custom => (area.right - w_px - margin, area.top + margin),
    }
}

unsafe fn set_click_through(hwnd: HWND, enabled: bool) {
    let cur = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    let flag = WS_EX_TRANSPARENT.0 as isize;
    let next = if enabled { cur | flag } else { cur & !flag };
    if next != cur {
        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next);
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_FRAMECHANGED | SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER,
        );
    }
}

unsafe fn apply_pending_state(hwnd: HWND, ctx: &mut HudWindowContext, force_initial: bool) {
    let next = match ctx.shared.lock() {
        Ok(g) => g.clone(),
        Err(p) => p.into_inner().clone(),
    };
    let Some(state) = next else {
        return;
    };

    let (w_px, h_px) = scaled_size(ctx.dpi);
    let prev = ctx.applied.as_ref();

    let click_changed = force_initial || prev.is_none_or(|p| p.click_through != state.click_through);
    if click_changed {
        set_click_through(hwnd, state.click_through);
    }

    let vis_changed = force_initial || prev.is_none_or(|p| p.visible != state.visible);
    let pos_changed = force_initial || prev.is_none_or(|p| !p.position_eq(&state));
    let visual_changed = force_initial || prev.is_none_or(|p| !p.visual_eq(&state));

    if !state.visible {
        if vis_changed {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
        ctx.applied = Some(state);
        return;
    }

    if pos_changed || vis_changed {
        let (x, y) = compute_position(
            state.corner,
            state.custom_x,
            state.custom_y,
            w_px,
            h_px,
            ctx.dpi,
        );
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            w_px,
            h_px,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }

    if visual_changed {
        let _ = InvalidateRect(Some(hwnd), None, false);
    }

    ctx.applied = Some(state);
}

unsafe fn to_wide_null(s: &str) -> Vec<u16> {
    let mut out: Vec<u16> = s.encode_utf16().collect();
    out.push(0);
    out
}

unsafe fn make_font(height_px: i32, weight: i32, face: &str) -> windows::Win32::Graphics::Gdi::HFONT {
    let mut face_w = [0u16; 32];
    for (i, ch) in face.encode_utf16().take(31).enumerate() {
        face_w[i] = ch;
    }
    CreateFontW(
        -height_px.max(8),
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        DEFAULT_CHARSET,
        OUT_DEFAULT_PRECIS,
        CLIP_DEFAULT_PRECIS,
        DEFAULT_QUALITY,
        0,
        windows::core::PCWSTR(face_w.as_ptr()),
    )
}

unsafe fn paint_hud(hwnd: HWND, ctx: &HudWindowContext) {
    let mut ps = PAINTSTRUCT::default();
    let hdc = BeginPaint(hwnd, &mut ps);
    if hdc.0.is_null() {
        return;
    }

    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let w = (rc.right - rc.left).max(1);
    let h = (rc.bottom - rc.top).max(1);
    let dpi = ctx.dpi;
    let s = |v: f32| scale_px(v, dpi);

    let mem_dc = CreateCompatibleDC(Some(hdc));
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    let old_bmp = SelectObject(mem_dc, HGDIOBJ(bmp.0));

    let full_rc = RECT {
        left: 0,
        top: 0,
        right: w,
        bottom: h,
    };
    let bg_brush = CreateSolidBrush(COL_BG);
    let _ = FillRect(mem_dc, &full_rc, bg_brush);
    let _ = DeleteObject(HGDIOBJ(bg_brush.0));

    if let Some(ref state) = ctx.applied {
        let any_running = state.mouse_running || state.keyboard_running || state.macro_running;
        let is_guard = !matches!(state.guard, GuardStatus::Clear);

        let border_col = if is_guard {
            COL_BORDER_GUARD
        } else if any_running {
            COL_BORDER_ACTIVE
        } else {
            COL_BORDER_IDLE
        };

        // Dividers at logical y=26 and y=70
        let div_brush = CreateSolidBrush(COL_DIVIDER);
        let y_hdr = s(26.0);
        let y_ftr = s(70.0);
        let _ = FillRect(
            mem_dc,
            &RECT {
                left: 1,
                top: y_hdr,
                right: w - 1,
                bottom: y_hdr + 1,
            },
            div_brush,
        );
        let _ = FillRect(
            mem_dc,
            &RECT {
                left: 1,
                top: y_ftr,
                right: w - 1,
                bottom: y_ftr + 1,
            },
            div_brush,
        );
        let _ = DeleteObject(HGDIOBJ(div_brush.0));

        // 1px outer frame
        let border_brush = CreateSolidBrush(border_col);
        let _ = FrameRect(mem_dc, &full_rc, border_brush);
        let _ = DeleteObject(HGDIOBJ(border_brush.0));

        let _ = SetBkMode(mem_dc, TRANSPARENT);

        // 6-dot drag grip on left header
        let dot_brush = CreateSolidBrush(COL_TEXT_DIM);
        for row in 0..3 {
            for col in 0..2 {
                let dx = s(8.0 + col as f32 * 4.0);
                let dy = s(8.0 + row as f32 * 4.0);
                let _ = FillRect(
                    mem_dc,
                    &RECT {
                        left: dx,
                        top: dy,
                        right: dx + s(2.0).max(2),
                        bottom: dy + s(2.0).max(2),
                    },
                    dot_brush,
                );
            }
        }
        let _ = DeleteObject(HGDIOBJ(dot_brush.0));

        let font_ui = make_font(s(11.0), FW_MEDIUM.0 as i32, "Segoe UI");
        let font_badge = make_font(s(9.5), FW_BOLD.0 as i32, "Consolas");
        let font_rate = make_font(s(13.0), FW_SEMIBOLD.0 as i32, "Consolas");
        let font_small = make_font(s(10.0), FW_NORMAL.0 as i32, "Consolas");

        let old_font = SelectObject(mem_dc, HGDIOBJ(font_ui.0));

        // Header profile name
        let _ = SetTextColor(mem_dc, COL_TEXT_MUTED);
        let mut name_w = to_wide_null(&state.profile_name);
        let mut name_rc = RECT {
            left: s(18.0),
            top: 0,
            right: w - s(66.0),
            bottom: y_hdr,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut name_w,
            &mut name_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // Status badge pill (top right)
        let badge_rc = RECT {
            left: w - s(60.0),
            top: s(5.0),
            right: w - s(8.0),
            bottom: y_hdr - s(5.0),
        };
        let (badge_bg, badge_border, badge_txt, dot_col, badge_label) = if is_guard {
            (COL_BADGE_GUARD_BG, COL_BORDER_GUARD, COL_BORDER_GUARD, COL_DOT_GUARD, "GUARD")
        } else if any_running {
            (COL_BADGE_ACTIVE_BG, COL_TEXT_PEAK, COL_BADGE_ACTIVE_TEXT, COL_DOT_ACTIVE, "ACTIVE")
        } else {
            (COL_BADGE_IDLE_BG, COL_BADGE_IDLE_BORDER, COL_TEXT_MUTED, COL_DOT_IDLE, "IDLE")
        };
        let b_bg = CreateSolidBrush(badge_bg);
        let _ = FillRect(mem_dc, &badge_rc, b_bg);
        let _ = DeleteObject(HGDIOBJ(b_bg.0));
        let b_bd = CreateSolidBrush(badge_border);
        let _ = FrameRect(mem_dc, &badge_rc, b_bd);
        let _ = DeleteObject(HGDIOBJ(b_bd.0));

        let dot_sz = s(6.0).max(5);
        let dot_x = badge_rc.left + s(5.0);
        let dot_y = (badge_rc.top + badge_rc.bottom - dot_sz) / 2;
        let d_br = CreateSolidBrush(dot_col);
        let old_br = SelectObject(mem_dc, HGDIOBJ(d_br.0));
        let _ = Ellipse(mem_dc, dot_x, dot_y, dot_x + dot_sz, dot_y + dot_sz);
        SelectObject(mem_dc, old_br);
        let _ = DeleteObject(HGDIOBJ(d_br.0));

        SelectObject(mem_dc, HGDIOBJ(font_badge.0));
        let _ = SetTextColor(mem_dc, badge_txt);
        let mut bl_w = to_wide_null(badge_label);
        let mut bl_rc = RECT {
            left: dot_x + dot_sz + s(3.0),
            top: badge_rc.top,
            right: badge_rc.right - s(2.0),
            bottom: badge_rc.bottom,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut bl_w,
            &mut bl_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // Middle: 3 module pills (M, K, MC)
        let pills: [(&str, bool, f32); 3] = [
            ("M", state.mouse_running, 22.0),
            ("K", state.keyboard_running, 22.0),
            ("MC", state.macro_running, 26.0),
        ];
        let mut px = s(9.0);
        let py_top = y_hdr + s(11.0);
        let py_bot = py_top + s(22.0);
        for (lbl, active, lw) in pills {
            let pw = s(lw);
            let prc = RECT {
                left: px,
                top: py_top,
                right: px + pw,
                bottom: py_bot,
            };
            let pbg = CreateSolidBrush(if active { COL_MOD_ON_BG } else { COL_MOD_OFF_BG });
            let _ = FillRect(mem_dc, &prc, pbg);
            let _ = DeleteObject(HGDIOBJ(pbg.0));
            let pbd = CreateSolidBrush(if active { COL_TEXT_PEAK } else { COL_MOD_OFF_BORDER });
            let _ = FrameRect(mem_dc, &prc, pbd);
            let _ = DeleteObject(HGDIOBJ(pbd.0));
            let _ = SetTextColor(mem_dc, if active { COL_MOD_ON_TEXT } else { COL_MOD_OFF_TEXT });
            let mut l_w = to_wide_null(lbl);
            let mut trc = prc;
            let _ = DrawTextW(
                mem_dc,
                &mut l_w,
                &mut trc,
                windows::Win32::Graphics::Gdi::DT_CENTER
                    | DT_VCENTER
                    | DT_SINGLELINE
                    | DT_NOPREFIX,
            );
            px += pw + s(5.0);
        }

        // Middle right: rate + count
        if state.show_rate {
            SelectObject(mem_dc, HGDIOBJ(font_rate.0));
            let _ = SetTextColor(mem_dc, COL_TEXT_PEAK);
            let mut r_w = to_wide_null(&state.rate_text);
            let mut r_rc = RECT {
                left: px + s(6.0),
                top: y_hdr + (if state.show_count { s(5.0) } else { s(0.0) }),
                right: w - s(9.0),
                bottom: y_hdr + (if state.show_count { s(26.0) } else { y_ftr - y_hdr }),
            };
            let _ = DrawTextW(
                mem_dc,
                &mut r_w,
                &mut r_rc,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }
        if state.show_count {
            SelectObject(mem_dc, HGDIOBJ(font_small.0));
            let _ = SetTextColor(mem_dc, COL_TEXT_MUTED);
            let ops_str = format!("{} ops", state.ops_count);
            let mut c_w = to_wide_null(&ops_str);
            let mut c_rc = RECT {
                left: px + s(6.0),
                top: y_hdr + (if state.show_rate { s(24.0) } else { s(0.0) }),
                right: w - s(9.0),
                bottom: y_ftr - (if state.show_rate { s(4.0) } else { 0 }),
            };
            let _ = DrawTextW(
                mem_dc,
                &mut c_w,
                &mut c_rc,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Footer left: target window, right: hotkey
        SelectObject(mem_dc, HGDIOBJ(font_small.0));
        if state.show_target {
            let _ = SetTextColor(
                mem_dc,
                if state.target_locked {
                    COL_TEXT_PRIMARY
                } else {
                    COL_TEXT_MUTED
                },
            );
            let mut t_w = to_wide_null(&state.target_label);
            let mut t_rc = RECT {
                left: s(9.0),
                top: y_ftr,
                right: w - s(54.0),
                bottom: h,
            };
            let _ = DrawTextW(
                mem_dc,
                &mut t_w,
                &mut t_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
            );
        }

        let _ = SetTextColor(mem_dc, COL_TEXT_MUTED);
        let mut h_w = to_wide_null(&state.hotkey_label);
        let mut h_rc = RECT {
            left: w - s(52.0),
            top: y_ftr,
            right: w - s(9.0),
            bottom: h,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut h_w,
            &mut h_rc,
            DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        SelectObject(mem_dc, old_font);
        let _ = DeleteObject(HGDIOBJ(font_ui.0));
        let _ = DeleteObject(HGDIOBJ(font_badge.0));
        let _ = DeleteObject(HGDIOBJ(font_rate.0));
        let _ = DeleteObject(HGDIOBJ(font_small.0));
    }

    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(HGDIOBJ(bmp.0));
    let _ = DeleteDC(mem_dc);
    let _ = EndPaint(hwnd, &ps);
}

unsafe extern "system" fn hud_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ctx_ptr = windows::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
    ) as *mut HudWindowContext;

    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_NCCREATE => {
            let cs = lparam.0 as *const windows::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
            if !cs.is_null() {
                let ptr = (*cs).lpCreateParams as isize;
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    ptr,
                );
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_ERASEBKGND => LRESULT(1),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        WM_NCHITTEST => {
            if !ctx_ptr.is_null() {
                let ct = (*ctx_ptr)
                    .applied
                    .as_ref()
                    .is_some_and(|s| s.click_through);
                if !ct {
                    return LRESULT(HTCAPTION as isize);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_EXITSIZEMOVE => {
            if !ctx_ptr.is_null() {
                let mut rc = RECT::default();
                if GetWindowRect(hwnd, &mut rc).is_ok() {
                    if let Some(ref mut ap) = (*ctx_ptr).applied {
                        ap.corner = HudCorner::Custom;
                        ap.custom_x = Some(rc.left);
                        ap.custom_y = Some(rc.top);
                    }
                    ((*ctx_ptr).on_moved)(rc.left, rc.top);
                }
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            if !ctx_ptr.is_null() {
                let new_dpi = (wparam.0 & 0xFFFF) as u32;
                if new_dpi >= 72 {
                    (*ctx_ptr).dpi = new_dpi;
                    let (w_px, h_px) = scaled_size(new_dpi);
                    apply_rounded_corners(hwnd, w_px, h_px, new_dpi);
                    let suggested = lparam.0 as *const RECT;
                    let (x, y) = match (*ctx_ptr).applied.as_ref() {
                        Some(st) if !matches!(st.corner, HudCorner::Custom) => {
                            compute_position(st.corner, st.custom_x, st.custom_y, w_px, h_px, new_dpi)
                        }
                        _ if !suggested.is_null() => ((*suggested).left, (*suggested).top),
                        _ => (40, 40),
                    };
                    let _ = SetWindowPos(
                        hwnd,
                        Some(HWND_TOPMOST),
                        x,
                        y,
                        w_px,
                        h_px,
                        SWP_NOACTIVATE,
                    );
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            if !ctx_ptr.is_null() {
                paint_hud(hwnd, &*ctx_ptr);
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_APP_UPDATE => {
            if !ctx_ptr.is_null() {
                apply_pending_state(hwnd, &mut *ctx_ptr, false);
            }
            LRESULT(0)
        }
        WM_APP_QUIT => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            if !ctx_ptr.is_null() {
                // Context lives on the HUD thread stack; only clear the dangling pointer.
                windows::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
                    hwnd,
                    windows::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
                    0,
                );
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_state() -> HudViewState {
        HudViewState {
            visible: true,
            click_through: false,
            corner: HudCorner::TopRight,
            custom_x: None,
            custom_y: None,
            show_rate: true,
            show_count: true,
            show_target: true,
            profile_name: "Default".to_string(),
            mouse_running: false,
            keyboard_running: false,
            macro_running: false,
            guard: GuardStatus::Clear,
            rate_text: "0.0 CPS".to_string(),
            ops_count: 0,
            target_label: "All windows".to_string(),
            target_locked: false,
            hotkey_label: "F6".to_string(),
        }
    }

    #[test]
    fn hud_view_state_distinguishes_visual_and_position_changes() {
        let a = sample_state();
        let mut b = sample_state();
        b.corner = HudCorner::BottomLeft;
        assert!(a.visual_eq(&b));
        assert!(!a.position_eq(&b));

        let mut c = sample_state();
        c.ops_count = 42;
        assert!(!a.visual_eq(&c));
        assert!(a.position_eq(&c));
    }

    #[test]
    fn scale_px_scales_proportionally_with_dpi() {
        assert_eq!(scale_px(244.0, 96), 244);
        assert_eq!(scale_px(244.0, 120), 305);
        assert_eq!(scale_px(92.0, 192), 184);
    }
}
