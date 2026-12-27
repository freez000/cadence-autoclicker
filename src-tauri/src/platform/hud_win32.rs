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
    BeginPaint, BitBlt, CreateCompatibleDC, CreateDIBSection, CreateFontW, CreateRoundRectRgn,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, GetMonitorInfoW, InvalidateRect,
    MonitorFromPoint, SelectObject, SetBkMode, SetTextColor, SetWindowRgn, BITMAPINFO,
    BITMAPINFOHEADER, BI_RGB, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET,
    DIB_RGB_COLORS, DT_CALCRECT, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE,
    DT_VCENTER, FW_BOLD, FW_NORMAL, FW_SEMIBOLD, HGDIOBJ, MONITORINFO, MONITOR_DEFAULTTOPRIMARY,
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

const COL_TEXT_PEAK: COLORREF = rgb(255, 255, 255);
const COL_TEXT_MUTED: COLORREF = rgb(133, 133, 133);
const COL_BADGE_ACTIVE_TEXT: COLORREF = rgb(0, 0, 0);

const RGB_BG: (u8, u8, u8) = (10, 10, 10);
const RGB_BORDER_IDLE: (u8, u8, u8) = (58, 58, 58);
const RGB_BORDER_ACTIVE: (u8, u8, u8) = (23, 113, 56);
const RGB_BORDER_GUARD: (u8, u8, u8) = (157, 99, 10);
const RGB_DIVIDER: (u8, u8, u8) = (36, 36, 36);
const RGB_MUTED: (u8, u8, u8) = (133, 133, 133);
const RGB_MOD_IDLE: (u8, u8, u8) = (69, 69, 69);
const RGB_MOD_ACTIVE: (u8, u8, u8) = (255, 255, 255);
const RGB_BADGE_IDLE_BORDER: (u8, u8, u8) = (69, 69, 69);
const RGB_DOT_IDLE: (u8, u8, u8) = (210, 32, 32);
const RGB_DOT_ACTIVE: (u8, u8, u8) = (34, 197, 94);
const RGB_DOT_GUARD: (u8, u8, u8) = (245, 158, 11);
const RGB_WHITE: (u8, u8, u8) = (255, 255, 255);
const RGB_HATCH_DARK: (u8, u8, u8) = (22, 22, 22);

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

/// Pure-Rust anti-aliased SDF 2D vector canvas over a top-down 32-bit BGRA DIB pixel buffer.
struct Canvas<'a> {
    pixels: &'a mut [u32],
    w: usize,
    h: usize,
}

#[inline]
fn clamp01(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

#[inline]
fn smooth_cov(sdf: f32) -> f32 {
    clamp01(0.5 - sdf)
}

#[inline]
fn sd_rounded_box(px: f32, py: f32, cx: f32, cy: f32, hx: f32, hy: f32, r: f32) -> f32 {
    let qx = (px - cx).abs() - (hx - r);
    let qy = (py - cy).abs() - (hy - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

#[inline]
fn sd_segment(px: f32, py: f32, x0: f32, y0: f32, x1: f32, y1: f32) -> f32 {
    let pax = px - x0;
    let pay = py - y0;
    let bax = x1 - x0;
    let bay = y1 - y0;
    let denom = bax * bax + bay * bay;
    let h = if denom > 1e-6 {
        clamp01((pax * bax + pay * bay) / denom)
    } else {
        0.0
    };
    let dx = pax - bax * h;
    let dy = pay - bay * h;
    (dx * dx + dy * dy).sqrt()
}

impl<'a> Canvas<'a> {
    fn new(pixels: &'a mut [u32], w: usize, h: usize) -> Self {
        Self { pixels, w, h }
    }

    fn clear(&mut self, color: (u8, u8, u8)) {
        let px = ((color.0 as u32) << 16) | ((color.1 as u32) << 8) | (color.2 as u32);
        for p in self.pixels.iter_mut() {
            *p = px;
        }
    }

    #[inline]
    fn blend_px(&mut self, x: i32, y: i32, color: (u8, u8, u8), alpha: f32) {
        if x < 0 || y < 0 || alpha <= 0.002 {
            return;
        }
        let ux = x as usize;
        let uy = y as usize;
        if ux >= self.w || uy >= self.h {
            return;
        }
        let idx = uy * self.w + ux;
        let a = clamp01(alpha);
        let inv = 1.0 - a;
        let dst = self.pixels[idx];
        let dr = ((dst >> 16) & 0xFF) as f32;
        let dg = ((dst >> 8) & 0xFF) as f32;
        let db = (dst & 0xFF) as f32;
        let r = (color.0 as f32 * a + dr * inv + 0.5).clamp(0.0, 255.0) as u32;
        let g = (color.1 as f32 * a + dg * inv + 0.5).clamp(0.0, 255.0) as u32;
        let b = (color.2 as f32 * a + db * inv + 0.5).clamp(0.0, 255.0) as u32;
        self.pixels[idx] = (r << 16) | (g << 8) | b;
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, color: (u8, u8, u8), alpha: f32) {
        let x0 = x.max(0);
        let y0 = y.max(0);
        let x1 = (x + w).min(self.w as i32);
        let y1 = (y + h).min(self.h as i32);
        for py in y0..y1 {
            for px in x0..x1 {
                self.blend_px(px, py, color, alpha);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_rounded_rect_aa(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        color: (u8, u8, u8),
        alpha: f32,
    ) {
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.min(hx).min(hy).max(0.0);
        let x0 = (x - 1.5).floor() as i32;
        let y0 = (y - 1.5).floor() as i32;
        let x1 = (x + w + 1.5).ceil() as i32;
        let y1 = (y + h + 1.5).ceil() as i32;
        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let d = sd_rounded_box(fx, fy, cx, cy, hx, hy, r);
                let cov = smooth_cov(d);
                if cov > 0.002 {
                    self.blend_px(px, py, color, cov * alpha);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_rounded_rect_hatch_aa(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        c1: (u8, u8, u8),
        c2: (u8, u8, u8),
        stripe_px: f32,
    ) {
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.min(hx).min(hy).max(0.0);
        let period = (stripe_px * 2.0).max(2.0);
        let x0 = (x - 1.5).floor() as i32;
        let y0 = (y - 1.5).floor() as i32;
        let x1 = (x + w + 1.5).ceil() as i32;
        let y1 = (y + h + 1.5).ceil() as i32;
        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let d = sd_rounded_box(fx, fy, cx, cy, hx, hy, r);
                let cov = smooth_cov(d);
                if cov > 0.002 {
                    let diag = (fx + fy) * std::f32::consts::FRAC_1_SQRT_2;
                    let t = diag.rem_euclid(period);
                    let col = if t < stripe_px { c1 } else { c2 };
                    self.blend_px(px, py, col, cov);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_rounded_rect_aa(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radius: f32,
        stroke_w: f32,
        color: (u8, u8, u8),
        alpha: f32,
    ) {
        let cx = x + w * 0.5;
        let cy = y + h * 0.5;
        let hx = w * 0.5;
        let hy = h * 0.5;
        let r = radius.min(hx).min(hy).max(0.0);
        let half_s = stroke_w * 0.5;
        let pad = half_s + 1.5;
        let x0 = (x - pad).floor() as i32;
        let y0 = (y - pad).floor() as i32;
        let x1 = (x + w + pad).ceil() as i32;
        let y1 = (y + h + pad).ceil() as i32;
        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let d = sd_rounded_box(fx, fy, cx, cy, hx, hy, r).abs() - half_s;
                let cov = smooth_cov(d);
                if cov > 0.002 {
                    self.blend_px(px, py, color, cov * alpha);
                }
            }
        }
    }

    fn fill_circle_aa(&mut self, cx: f32, cy: f32, radius: f32, color: (u8, u8, u8), alpha: f32) {
        let pad = radius + 1.5;
        let x0 = (cx - pad).floor() as i32;
        let y0 = (cy - pad).floor() as i32;
        let x1 = (cx + pad).ceil() as i32;
        let y1 = (cy + pad).ceil() as i32;
        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            let dy = fy - cy;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let dx = fx - cx;
                let d = (dx * dx + dy * dy).sqrt() - radius;
                let cov = smooth_cov(d);
                if cov > 0.002 {
                    self.blend_px(px, py, color, cov * alpha);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn fill_radial_glow(
        &mut self,
        cx: f32,
        cy: f32,
        inner_r: f32,
        outer_r: f32,
        color: (u8, u8, u8),
        max_alpha: f32,
    ) {
        if outer_r <= inner_r {
            return;
        }
        let x0 = (cx - outer_r - 1.0).floor() as i32;
        let y0 = (cy - outer_r - 1.0).floor() as i32;
        let x1 = (cx + outer_r + 1.0).ceil() as i32;
        let y1 = (cy + outer_r + 1.0).ceil() as i32;
        let span = outer_r - inner_r;
        for py in y0..=y1 {
            let fy = py as f32 + 0.5;
            let dy = fy - cy;
            for px in x0..=x1 {
                let fx = px as f32 + 0.5;
                let dx = fx - cx;
                let dist = (dx * dx + dy * dy).sqrt();
                if dist < outer_r {
                    let t = clamp01((outer_r - dist) / span);
                    let falloff = t * t;
                    self.blend_px(px, py, color, falloff * max_alpha);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_segment_aa(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        stroke_w: f32,
        color: (u8, u8, u8),
        alpha: f32,
    ) {
        let half_s = stroke_w * 0.5;
        let pad = half_s + 1.5;
        let min_x = (x0.min(x1) - pad).floor() as i32;
        let max_x = (x0.max(x1) + pad).ceil() as i32;
        let min_y = (y0.min(y1) - pad).floor() as i32;
        let max_y = (y0.max(y1) + pad).ceil() as i32;
        for py in min_y..=max_y {
            let fy = py as f32 + 0.5;
            for px in min_x..=max_x {
                let fx = px as f32 + 0.5;
                let d = sd_segment(fx, fy, x0, y0, x1, y1) - half_s;
                let cov = smooth_cov(d);
                if cov > 0.002 {
                    self.blend_px(px, py, color, cov * alpha);
                }
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn stroke_arc_aa(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        a_start: f32,
        a_end: f32,
        stroke_w: f32,
        color: (u8, u8, u8),
        alpha: f32,
    ) {
        let segments = 16;
        let mut prev_x = cx + radius * a_start.cos();
        let mut prev_y = cy + radius * a_start.sin();
        for i in 1..=segments {
            let t = i as f32 / segments as f32;
            let a = a_start + (a_end - a_start) * t;
            let nx = cx + radius * a.cos();
            let ny = cy + radius * a.sin();
            self.stroke_segment_aa(prev_x, prev_y, nx, ny, stroke_w, color, alpha);
            prev_x = nx;
            prev_y = ny;
        }
    }

    // Lucide 24x24 viewBox vector icons

    fn draw_icon_grip(&mut self, ox: f32, oy: f32, size: f32, color: (u8, u8, u8)) {
        let k = size / 24.0;
        let r = (1.5 * k).max(0.85);
        for &gx in &[9.0f32, 15.0] {
            for &gy in &[5.0f32, 12.0, 19.0] {
                self.fill_circle_aa(ox + gx * k, oy + gy * k, r, color, 1.0);
            }
        }
    }

    fn draw_icon_mouse(&mut self, ox: f32, oy: f32, size: f32, stroke: f32, color: (u8, u8, u8)) {
        let k = size / 24.0;
        let sw = (stroke * k).max(0.9);
        self.stroke_rounded_rect_aa(
            ox + 5.0 * k,
            oy + 2.0 * k,
            14.0 * k,
            20.0 * k,
            7.0 * k,
            sw,
            color,
            1.0,
        );
        self.stroke_segment_aa(
            ox + 12.0 * k,
            oy + 6.0 * k,
            ox + 12.0 * k,
            oy + 10.0 * k,
            sw,
            color,
            1.0,
        );
    }

    fn draw_icon_keyboard(
        &mut self,
        ox: f32,
        oy: f32,
        size: f32,
        stroke: f32,
        color: (u8, u8, u8),
    ) {
        let k = size / 24.0;
        let sw = (stroke * k).max(0.9);
        self.stroke_rounded_rect_aa(
            ox + 2.0 * k,
            oy + 4.0 * k,
            20.0 * k,
            16.0 * k,
            2.0 * k,
            sw,
            color,
            1.0,
        );
        let key_sw = (sw * 0.92).max(0.8);
        for &kx in &[6.0f32, 10.0, 14.0, 18.0] {
            self.fill_circle_aa(ox + kx * k, oy + 8.0 * k, key_sw * 0.52, color, 1.0);
        }
        for &kx in &[8.0f32, 12.0, 16.0] {
            self.fill_circle_aa(ox + kx * k, oy + 12.0 * k, key_sw * 0.52, color, 1.0);
        }
        self.stroke_segment_aa(
            ox + 7.0 * k,
            oy + 16.0 * k,
            ox + 17.0 * k,
            oy + 16.0 * k,
            key_sw,
            color,
            1.0,
        );
    }

    fn draw_icon_layers(&mut self, ox: f32, oy: f32, size: f32, stroke: f32, color: (u8, u8, u8)) {
        let k = size / 24.0;
        let sw = (stroke * k).max(0.9);
        // Top diamond
        self.stroke_segment_aa(ox + 12.0 * k, oy + 3.0 * k, ox + 21.0 * k, oy + 7.5 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 21.0 * k, oy + 7.5 * k, ox + 12.0 * k, oy + 12.0 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 12.0 * k, oy + 12.0 * k, ox + 3.0 * k, oy + 7.5 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 3.0 * k, oy + 7.5 * k, ox + 12.0 * k, oy + 3.0 * k, sw, color, 1.0);
        // Middle chevron
        self.stroke_segment_aa(ox + 3.0 * k, oy + 12.0 * k, ox + 12.0 * k, oy + 16.5 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 12.0 * k, oy + 16.5 * k, ox + 21.0 * k, oy + 12.0 * k, sw, color, 1.0);
        // Bottom chevron
        self.stroke_segment_aa(ox + 3.0 * k, oy + 16.5 * k, ox + 12.0 * k, oy + 21.0 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 12.0 * k, oy + 21.0 * k, ox + 21.0 * k, oy + 16.5 * k, sw, color, 1.0);
    }

    fn draw_icon_lock(
        &mut self,
        ox: f32,
        oy: f32,
        size: f32,
        stroke: f32,
        locked: bool,
        color: (u8, u8, u8),
    ) {
        let k = size / 24.0;
        let sw = (stroke * k).max(0.85);
        self.stroke_rounded_rect_aa(
            ox + 3.0 * k,
            oy + 11.0 * k,
            18.0 * k,
            11.0 * k,
            2.0 * k,
            sw,
            color,
            1.0,
        );
        self.stroke_segment_aa(
            ox + 7.0 * k,
            oy + 11.0 * k,
            ox + 7.0 * k,
            oy + 7.0 * k,
            sw,
            color,
            1.0,
        );
        if locked {
            self.stroke_arc_aa(
                ox + 12.0 * k,
                oy + 7.0 * k,
                5.0 * k,
                std::f32::consts::PI,
                std::f32::consts::TAU,
                sw,
                color,
                1.0,
            );
            self.stroke_segment_aa(
                ox + 17.0 * k,
                oy + 7.0 * k,
                ox + 17.0 * k,
                oy + 11.0 * k,
                sw,
                color,
                1.0,
            );
        } else {
            self.stroke_arc_aa(
                ox + 12.0 * k,
                oy + 7.0 * k,
                5.0 * k,
                std::f32::consts::PI,
                std::f32::consts::TAU - 0.25 * std::f32::consts::PI,
                sw,
                color,
                1.0,
            );
        }
    }

    fn draw_icon_shield_alert(
        &mut self,
        ox: f32,
        oy: f32,
        size: f32,
        stroke: f32,
        color: (u8, u8, u8),
    ) {
        let k = size / 24.0;
        let sw = (stroke * k).max(0.8);
        self.stroke_segment_aa(ox + 12.0 * k, oy + 2.0 * k, ox + 20.0 * k, oy + 5.5 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 20.0 * k, oy + 5.5 * k, ox + 19.0 * k, oy + 14.0 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 19.0 * k, oy + 14.0 * k, ox + 12.0 * k, oy + 22.0 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 12.0 * k, oy + 22.0 * k, ox + 5.0 * k, oy + 14.0 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 5.0 * k, oy + 14.0 * k, ox + 4.0 * k, oy + 5.5 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 4.0 * k, oy + 5.5 * k, ox + 12.0 * k, oy + 2.0 * k, sw, color, 1.0);
        self.stroke_segment_aa(ox + 12.0 * k, oy + 8.0 * k, ox + 12.0 * k, oy + 13.0 * k, sw, color, 1.0);
        self.fill_circle_aa(ox + 12.0 * k, oy + 16.5 * k, (sw * 0.6).max(0.6), color, 1.0);
    }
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
        CLEARTYPE_QUALITY,
        0,
        windows::core::PCWSTR(face_w.as_ptr()),
    )
}

unsafe fn measure_text_w(hdc: windows::Win32::Graphics::Gdi::HDC, text: &str) -> i32 {
    let mut wide = to_wide_null(text);
    let mut rc = RECT::default();
    let _ = DrawTextW(
        hdc,
        &mut wide,
        &mut rc,
        DT_CALCRECT | DT_LEFT | DT_SINGLELINE | DT_NOPREFIX,
    );
    (rc.right - rc.left).max(0)
}

fn format_ops_count(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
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
    let sf = dpi as f32 / 96.0;
    let s = |v: f32| scale_px(v, dpi);

    let mem_dc = CreateCompatibleDC(Some(hdc));
    let bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down DIB
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut bits_ptr: *mut c_void = std::ptr::null_mut();
    let Ok(dib) = CreateDIBSection(Some(mem_dc), &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0)
    else {
        let _ = DeleteDC(mem_dc);
        let _ = EndPaint(hwnd, &ps);
        return;
    };
    if bits_ptr.is_null() {
        let _ = DeleteObject(HGDIOBJ(dib.0));
        let _ = DeleteDC(mem_dc);
        let _ = EndPaint(hwnd, &ps);
        return;
    }
    let old_bmp = SelectObject(mem_dc, HGDIOBJ(dib.0));

    let pixel_count = (w as usize) * (h as usize);
    let pixels = std::slice::from_raw_parts_mut(bits_ptr as *mut u32, pixel_count);
    let mut canvas = Canvas::new(pixels, w as usize, h as usize);
    canvas.clear(RGB_BG);

    let font_ui = make_font(s(11.5), FW_SEMIBOLD.0 as i32, "Segoe UI Variable Text");
    let font_badge = make_font(s(9.5), FW_BOLD.0 as i32, "Cascadia Mono");
    let font_rate = make_font(s(13.5), FW_BOLD.0 as i32, "Cascadia Mono");
    let font_small = make_font(s(10.0), FW_NORMAL.0 as i32, "Cascadia Mono");
    let old_font = SelectObject(mem_dc, HGDIOBJ(font_ui.0));

    if let Some(ref state) = ctx.applied {
        let any_running = state.mouse_running || state.keyboard_running || state.macro_running;
        let is_guard = !matches!(state.guard, GuardStatus::Clear);

        let border_rgb = if is_guard {
            RGB_BORDER_GUARD
        } else if any_running {
            RGB_BORDER_ACTIVE
        } else {
            RGB_BORDER_IDLE
        };

        let y_hdr = s(26.0);
        let y_ftr = s(70.0);

        // 1px dividers matching .hud-header border-bottom and .hud-footer border-top
        canvas.fill_rect(1, y_hdr, (w - 2).max(0), 1, RGB_DIVIDER, 1.0);
        canvas.fill_rect(1, y_ftr, (w - 2).max(0), 1, RGB_DIVIDER, 1.0);

        // Measure badge text before drawing vector badge so padding is exact
        let (badge_label, badge_txt_col, dot_rgb, glow_alpha) = if is_guard {
            ("GUARD", COL_TEXT_PEAK, RGB_DOT_GUARD, 0.42f32)
        } else if any_running {
            ("ACTIVE", COL_BADGE_ACTIVE_TEXT, RGB_DOT_ACTIVE, 0.45f32)
        } else {
            ("IDLE", COL_TEXT_MUTED, RGB_DOT_IDLE, 0.35f32)
        };
        SelectObject(mem_dc, HGDIOBJ(font_badge.0));
        let badge_text_w = measure_text_w(mem_dc, badge_label) as f32;
        let pad_x = 6.0 * sf;
        let dot_r = 3.5 * sf;
        let gap = 4.0 * sf;
        let shield_w = if is_guard { 9.0 * sf + gap } else { 0.0 };
        let badge_w = pad_x + dot_r * 2.0 + gap + shield_w + badge_text_w + pad_x;
        let badge_h = 18.0 * sf;
        let badge_x = w as f32 - 8.0 * sf - badge_w;
        let badge_y = (y_hdr as f32 - badge_h) * 0.5;
        let badge_r = 3.0 * sf;

        // Draw badge background & border
        if is_guard {
            canvas.fill_rounded_rect_hatch_aa(
                badge_x,
                badge_y,
                badge_w,
                badge_h,
                badge_r,
                RGB_WHITE,
                RGB_HATCH_DARK,
                3.0 * sf,
            );
            canvas.stroke_rounded_rect_aa(
                badge_x + 0.5,
                badge_y + 0.5,
                badge_w - 1.0,
                badge_h - 1.0,
                badge_r,
                1.0 * sf.max(1.0),
                RGB_WHITE,
                1.0,
            );
            // Subtle dark scrim behind text so white GUARD label stays readable on hatch
            canvas.fill_rounded_rect_aa(
                badge_x + 1.5,
                badge_y + 1.5,
                badge_w - 3.0,
                badge_h - 3.0,
                (badge_r - 1.0).max(1.0),
                RGB_BG,
                0.72,
            );
        } else if any_running {
            canvas.fill_rounded_rect_aa(badge_x, badge_y, badge_w, badge_h, badge_r, RGB_WHITE, 1.0);
        } else {
            canvas.fill_rounded_rect_aa(badge_x, badge_y, badge_w, badge_h, badge_r, RGB_BG, 1.0);
            canvas.stroke_rounded_rect_aa(
                badge_x + 0.5,
                badge_y + 0.5,
                badge_w - 1.0,
                badge_h - 1.0,
                badge_r,
                1.0,
                RGB_BADGE_IDLE_BORDER,
                1.0,
            );
        }

        // Beacon dot with soft radial glow inside badge
        let dot_cx = badge_x + pad_x + dot_r;
        let dot_cy = badge_y + badge_h * 0.5;
        canvas.fill_radial_glow(dot_cx, dot_cy, dot_r * 0.6, dot_r * 1.9, dot_rgb, glow_alpha);
        canvas.fill_circle_aa(dot_cx, dot_cy, dot_r, dot_rgb, 1.0);

        let mut text_start_x = dot_cx + dot_r + gap;
        if is_guard {
            canvas.draw_icon_shield_alert(
                text_start_x,
                badge_y + (badge_h - 9.0 * sf) * 0.5,
                9.0 * sf,
                2.0,
                RGB_WHITE,
            );
            text_start_x += 9.0 * sf + gap;
        }

        // 6-dot drag grip icon (Lucide GripVertical, 11x11)
        let grip_sz = 11.0 * sf;
        canvas.draw_icon_grip(8.0 * sf, (y_hdr as f32 - grip_sz) * 0.5, grip_sz, RGB_MUTED);

        // Middle: 3 bare vector module icons (NO boxes), 14x14, gap 7px
        let icon_sz = 14.0 * sf;
        let icon_y = y_hdr as f32 + ((y_ftr - y_hdr) as f32 - icon_sz) * 0.5;
        let icon_x0 = 9.0 * sf;
        let icon_step = icon_sz + 7.0 * sf;
        canvas.draw_icon_mouse(
            icon_x0,
            icon_y,
            icon_sz,
            1.75,
            if state.mouse_running { RGB_MOD_ACTIVE } else { RGB_MOD_IDLE },
        );
        canvas.draw_icon_keyboard(
            icon_x0 + icon_step,
            icon_y,
            icon_sz,
            1.75,
            if state.keyboard_running { RGB_MOD_ACTIVE } else { RGB_MOD_IDLE },
        );
        canvas.draw_icon_layers(
            icon_x0 + icon_step * 2.0,
            icon_y,
            icon_sz,
            1.75,
            if state.macro_running { RGB_MOD_ACTIVE } else { RGB_MOD_IDLE },
        );

        // Footer lock/unlock icon (10x10)
        if state.show_target {
            let lock_sz = 10.0 * sf;
            let lock_y = y_ftr as f32 + ((h - y_ftr) as f32 - lock_sz) * 0.5;
            canvas.draw_icon_lock(
                9.0 * sf,
                lock_y,
                lock_sz,
                1.85,
                state.target_locked,
                RGB_MUTED,
            );
        }

        // Outer 1px anti-aliased rounded border (drawn last so dividers never overwrite corners)
        canvas.stroke_rounded_rect_aa(
            0.5,
            0.5,
            w as f32 - 1.0,
            h as f32 - 1.0,
            8.0 * sf,
            1.0,
            border_rgb,
            1.0,
        );

        // All CPU pixel writes are complete; now render ClearType GDI text onto mem_dc.
        let _ = SetBkMode(mem_dc, TRANSPARENT);

        // Header profile name
        SelectObject(mem_dc, HGDIOBJ(font_ui.0));
        let _ = SetTextColor(mem_dc, COL_TEXT_MUTED);
        let mut name_w = to_wide_null(&state.profile_name);
        let mut name_rc = RECT {
            left: (8.0 * sf + grip_sz + 4.0 * sf).round() as i32,
            top: 0,
            right: (badge_x - 6.0 * sf).round() as i32,
            bottom: y_hdr,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut name_w,
            &mut name_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX,
        );

        // Badge label
        SelectObject(mem_dc, HGDIOBJ(font_badge.0));
        let _ = SetTextColor(mem_dc, badge_txt_col);
        let mut bl_w = to_wide_null(badge_label);
        let mut bl_rc = RECT {
            left: text_start_x.round() as i32,
            top: badge_y.round() as i32,
            right: (badge_x + badge_w).round() as i32,
            bottom: (badge_y + badge_h).round() as i32,
        };
        let _ = DrawTextW(
            mem_dc,
            &mut bl_w,
            &mut bl_rc,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );

        // Middle right: rate + count
        let stats_left = (icon_x0 + icon_step * 3.0 + 4.0 * sf).round() as i32;
        if state.show_rate {
            SelectObject(mem_dc, HGDIOBJ(font_rate.0));
            let _ = SetTextColor(mem_dc, COL_TEXT_PEAK);
            let mut r_w = to_wide_null(&state.rate_text);
            let mut r_rc = RECT {
                left: stats_left,
                top: y_hdr + (if state.show_count { s(7.0) } else { 0 }),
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
            let ops_str = format!("{} ops", format_ops_count(state.ops_count));
            let mut c_w = to_wide_null(&ops_str);
            let mut c_rc = RECT {
                left: stats_left,
                top: y_hdr + (if state.show_rate { s(23.0) } else { 0 }),
                right: w - s(9.0),
                bottom: y_ftr - (if state.show_rate { s(6.0) } else { 0 }),
            };
            let _ = DrawTextW(
                mem_dc,
                &mut c_w,
                &mut c_rc,
                DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
        }

        // Footer left: target window (muted #858585), right: hotkey
        SelectObject(mem_dc, HGDIOBJ(font_small.0));
        let _ = SetTextColor(mem_dc, COL_TEXT_MUTED);
        if state.show_target {
            let mut t_w = to_wide_null(&state.target_label);
            let mut t_rc = RECT {
                left: s(23.0),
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
    }

    SelectObject(mem_dc, old_font);
    let _ = DeleteObject(HGDIOBJ(font_ui.0));
    let _ = DeleteObject(HGDIOBJ(font_badge.0));
    let _ = DeleteObject(HGDIOBJ(font_rate.0));
    let _ = DeleteObject(HGDIOBJ(font_small.0));

    let _ = BitBlt(hdc, 0, 0, w, h, Some(mem_dc), 0, 0, SRCCOPY);
    SelectObject(mem_dc, old_bmp);
    let _ = DeleteObject(HGDIOBJ(dib.0));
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

    #[test]
    fn canvas_primitives_render_safely_within_bounds() {
        let (w, h) = (64usize, 32usize);
        let mut buf = vec![0u32; w * h];
        let mut canvas = Canvas::new(&mut buf, w, h);
        canvas.clear(RGB_BG);

        // Circle center should take the beacon color.
        canvas.fill_circle_aa(10.5, 10.5, 3.5, RGB_DOT_IDLE, 1.0);
        let center = canvas.pixels[10 * w + 10];
        assert_eq!((center >> 16) & 0xFF, RGB_DOT_IDLE.0 as u32);
        assert_eq!((center >> 8) & 0xFF, RGB_DOT_IDLE.1 as u32);
        assert_eq!(center & 0xFF, RGB_DOT_IDLE.2 as u32);

        // Rounded border should write edge pixels without modifying corners outside bounds.
        canvas.stroke_rounded_rect_aa(0.5, 0.5, 63.0, 31.0, 8.0, 1.0, RGB_WHITE, 1.0);
        let top_mid = canvas.pixels[32];
        assert!((top_mid & 0xFF) > 100);

        // Vector icons (including out-of-bounds edges) must not panic.
        canvas.draw_icon_grip(0.0, 0.0, 11.0, RGB_MUTED);
        canvas.draw_icon_mouse(12.0, 4.0, 14.0, 1.75, RGB_MOD_ACTIVE);
        canvas.draw_icon_keyboard(28.0, 4.0, 14.0, 1.75, RGB_MOD_ACTIVE);
        canvas.draw_icon_layers(44.0, 4.0, 14.0, 1.75, RGB_MOD_ACTIVE);
        canvas.draw_icon_lock(56.0, 18.0, 12.0, 1.85, true, RGB_MUTED);
        canvas.draw_icon_lock(-2.0, 18.0, 12.0, 1.85, false, RGB_MUTED);
        canvas.draw_icon_shield_alert(20.0, 18.0, 10.0, 2.0, RGB_WHITE);

        // Format helper check.
        assert_eq!(format_ops_count(0), "0");
        assert_eq!(format_ops_count(543), "543");
        assert_eq!(format_ops_count(1234567), "1,234,567");
    }
}
