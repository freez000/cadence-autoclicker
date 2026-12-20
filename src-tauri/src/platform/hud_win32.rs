use std::ffi::c_void;

use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use tauri::WebviewWindow;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW,
    SW_HIDE, SW_SHOWNOACTIVATE, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
};

use crate::models::HudCorner;

pub fn extract_hwnd(window: &WebviewWindow) -> Option<isize> {
    let handle = window.window_handle().ok()?;
    match handle.as_raw() {
        RawWindowHandle::Win32(w) => Some(w.hwnd.get()),
        _ => None,
    }
}

/// Must be called on the main thread AFTER any `set_ignore_cursor_events` call because
/// tao 0.38 overwrites `GWL_EXSTYLE` when mutating window flags.
pub fn apply_hud_exstyles(window: &WebviewWindow) {
    let Some(raw) = extract_hwnd(window) else {
        return;
    };
    let hwnd = HWND(raw as usize as *mut c_void);
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        SetWindowLongPtrW(
            hwnd,
            GWL_EXSTYLE,
            ex | (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize,
        );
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

pub fn compute_hud_position(
    window: &WebviewWindow,
    corner: HudCorner,
    custom_x: Option<i32>,
    custom_y: Option<i32>,
) -> Option<(i32, i32)> {
    if matches!(corner, HudCorner::Custom) {
        if let (Some(x), Some(y)) = (custom_x, custom_y) {
            return Some((x, y));
        }
    }
    let mon = window
        .primary_monitor()
        .ok()
        .flatten()
        .or_else(|| window.available_monitors().ok().and_then(|mut v| v.drain(..).next()))?;
    let scale = mon.scale_factor();
    let pos = mon.position();
    let size = mon.size();

    let hud_w = (244.0 * scale).round() as i32;
    let hud_h = (92.0 * scale).round() as i32;
    let margin = (16.0 * scale).round() as i32;

    let (x, y) = match corner {
        HudCorner::TopLeft => (pos.x + margin, pos.y + margin),
        HudCorner::BottomLeft => (pos.x + margin, pos.y + size.height as i32 - hud_h - margin),
        HudCorner::BottomRight => (
            pos.x + size.width as i32 - hud_w - margin,
            pos.y + size.height as i32 - hud_h - margin,
        ),
        HudCorner::TopRight | HudCorner::Custom => {
            (pos.x + size.width as i32 - hud_w - margin, pos.y + margin)
        }
    };
    Some((x, y))
}

pub fn show_hud_no_activate(window: &WebviewWindow, x: i32, y: i32) {
    let Some(raw) = extract_hwnd(window) else {
        let _ = window.show();
        return;
    };
    let hwnd = HWND(raw as usize as *mut c_void);
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            Some(HWND_TOPMOST),
            x,
            y,
            0,
            0,
            SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
    }
}

pub fn hide_hud(window: &WebviewWindow) {
    let Some(raw) = extract_hwnd(window) else {
        let _ = window.hide();
        return;
    };
    let hwnd = HWND(raw as usize as *mut c_void);
    unsafe {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}
