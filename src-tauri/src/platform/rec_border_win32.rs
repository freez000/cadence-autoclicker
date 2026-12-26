use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::{bounded, Sender};
use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HINSTANCE, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_EXTENDED_FRAME_BOUNDS};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, GetMonitorInfoW, MonitorFromWindow, HGDIOBJ, MONITORINFO,
    MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetSystemMetrics,
    GetWindowRect, IsIconic, IsWindow, PeekMessageW, RegisterClassW, SetLayeredWindowAttributes,
    SetWindowPos, ShowWindow, TranslateMessage, UnregisterClassW, HTTRANSPARENT, HWND_TOPMOST,
    LWA_ALPHA, MA_NOACTIVATE, MSG, PM_REMOVE, SM_CXSCREEN, SM_CYSCREEN, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_SHOWWINDOW, SW_HIDE, WM_MOUSEACTIVATE, WM_NCHITTEST, WNDCLASSW,
    WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const BORDER_THICKNESS: i32 = 4;
// BGR COLORREF for #3b82f6 (Cadence accent blue)
const BLUE_BORDER_COLOR: COLORREF = COLORREF(0x00F6_823B);

enum BorderCmd {
    ShowScreen,
    ShowWindow { hwnd: isize },
    Hide,
}

#[derive(Clone, Copy)]
enum ActiveTarget {
    None,
    Screen,
    Window(isize),
}

/// Pure-Win32 layered click-through blue recording border (4 thin strips, zero status pill).
/// Never registered in OwnAppContext: WS_EX_LAYERED | WS_EX_TRANSPARENT ensures
/// WindowFromPoint skips all 4 border strips cleanly.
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
                        let _ = UnregisterClassW(strip_class, Some(hinst));
                        let _ = DeleteObject(HGDIOBJ(strip_brush.0));
                        return;
                    };
                    let _ = SetLayeredWindowAttributes(h, COLORREF(0), 225, LWA_ALPHA);
                    *slot = h;
                }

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
                                hide_all(&strips);
                            }
                            BorderCmd::ShowScreen => {
                                let rect = primary_screen_rect();
                                position_overlay(&strips, rect);
                                last_rect = rect;
                                active = ActiveTarget::Screen;
                                last_refresh = Instant::now();
                            }
                            BorderCmd::ShowWindow { hwnd } => {
                                if let Some(rect) = exact_visible_window_rect(hwnd) {
                                    position_overlay(&strips, rect);
                                    last_rect = rect;
                                } else {
                                    hide_all(&strips);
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
                                hide_all(&strips);
                            } else if let Some(r) = exact_visible_window_rect(hwnd) {
                                if r.left != last_rect.left
                                    || r.top != last_rect.top
                                    || r.right != last_rect.right
                                    || r.bottom != last_rect.bottom
                                {
                                    position_overlay(&strips, r);
                                    last_rect = r;
                                } else {
                                    reassert_topmost(&strips);
                                }
                            } else {
                                hide_all(&strips);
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
                        200
                    } else {
                        20
                    };
                    thread::sleep(Duration::from_millis(sleep_ms));
                }

                for s in strips {
                    let _ = DestroyWindow(s);
                }
                let _ = UnregisterClassW(strip_class, Some(hinst));
                let _ = DeleteObject(HGDIOBJ(strip_brush.0));
            })
            .ok();

        Self { tx, quit, handle }
    }

    pub fn show_screen(&self) {
        let _ = self.tx.try_send(BorderCmd::ShowScreen);
    }

    pub fn show_window(&self, hwnd: isize) {
        let _ = self.tx.try_send(BorderCmd::ShowWindow { hwnd });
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

unsafe fn reassert_topmost(strips: &[HWND; 4]) {
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW;
    for &s in strips {
        let _ = SetWindowPos(s, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
    }
}

unsafe fn hide_all(strips: &[HWND; 4]) {
    for &s in strips {
        let _ = ShowWindow(s, SW_HIDE);
    }
}

unsafe fn position_overlay(strips: &[HWND; 4], rect: RECT) {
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
