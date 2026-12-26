use std::ffi::c_void;

use windows::core::{BOOL, PWSTR};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, POINT};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::System::Threading::{
    OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetAncestor, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic, IsWindow,
    IsWindowVisible, SetForegroundWindow, ShowWindow, WindowFromPoint, GA_ROOT, GWL_EXSTYLE,
    SW_RESTORE, WS_EX_TOOLWINDOW,
};

use crate::core::traits::{WindowInfo, WindowInspector};
use crate::models::WindowEntry;

pub struct Win32WindowInspector {
    own_pid: u32,
    skip_metadata: bool,
}

impl Win32WindowInspector {
    pub fn new(own_pid: u32) -> Self {
        Self {
            own_pid,
            skip_metadata: false,
        }
    }

    /// Skips `OpenProcess` / `QueryFullProcessImageNameW` / `WM_GETTEXT` calls when target
    /// window matching is disabled (only `root_hwnd`, `root_pid`, and `is_minimized` are needed).
    pub fn new_light(own_pid: u32) -> Self {
        Self {
            own_pid,
            skip_metadata: true,
        }
    }

    /// Lock-free, SendMessage-free check for whether our own app owns the foreground window.
    /// NEVER calls GetWindowTextW on our own HWND (prevents Main-Thread WM_GETTEXT deadlocks).
    pub fn is_own_foreground(&self, own_hwnds: &[isize]) -> bool {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return false;
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let target = if root.0.is_null() { hwnd } else { root };
        let root_raw = target.0 as usize as isize;
        if own_hwnds.contains(&root_raw) {
            return true;
        }
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(target, Some(&mut pid));
        }
        self.own_pid != 0 && pid == self.own_pid
    }

    /// Lock-free, SendMessage-free root HWND & PID lookup for a screen coordinate.
    /// Safe to call at 60+ Hz during Macro recording without stalling on hung windows.
    pub fn root_hwnd_pid_at_point(&self, x: i32, y: i32) -> Option<(isize, u32)> {
        let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
        if hwnd.0.is_null() {
            return None;
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let target = if root.0.is_null() { hwnd } else { root };
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(target, Some(&mut pid));
        }
        Some((target.0 as usize as isize, pid))
    }

    /// Lock-free, SendMessage-free root HWND & PID lookup for the foreground window.
    pub fn foreground_root_hwnd_pid(&self) -> Option<(isize, u32)> {
        let hwnd = unsafe { GetForegroundWindow() };
        if hwnd.0.is_null() {
            return None;
        }
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let target = if root.0.is_null() { hwnd } else { root };
        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(target, Some(&mut pid));
        }
        Some((target.0 as usize as isize, pid))
    }

    pub fn is_valid_window(hwnd: isize) -> bool {
        let h = HWND(hwnd as usize as *mut c_void);
        !h.0.is_null() && unsafe { IsWindow(Some(h)).as_bool() }
    }

    fn read_title(hwnd: HWND) -> String {
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len as usize) + 1];
        let copied = unsafe { GetWindowTextW(hwnd, &mut buf) };
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    fn read_class(hwnd: HWND) -> String {
        let mut buf = [0u16; 128];
        let copied = unsafe { GetClassNameW(hwnd, &mut buf) };
        if copied <= 0 {
            return String::new();
        }
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    fn read_process_name(pid: u32) -> String {
        if pid == 0 {
            return String::new();
        }
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) };
        let Ok(proc_handle) = handle else {
            return String::new();
        };
        let mut buf = vec![0u16; 512];
        let mut len = buf.len() as u32;
        let ok = unsafe {
            QueryFullProcessImageNameW(
                proc_handle,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok()
        };
        unsafe {
            let _ = CloseHandle(proc_handle);
        }
        if !ok || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buf[..len as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string()
    }

    fn is_cloaked(hwnd: HWND) -> bool {
        let mut cloaked: u32 = 0;
        let hr = unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                &mut cloaked as *mut u32 as *mut c_void,
                std::mem::size_of::<u32>() as u32,
            )
        };
        hr.is_ok() && cloaked != 0
    }

    fn resolve_root_info(&self, hwnd: HWND) -> Option<WindowInfo> {
        if hwnd.0.is_null() {
            return None;
        }
        // Always walk up to GA_ROOT so WebView2 child windows resolve to the host root HWND.
        let root = unsafe { GetAncestor(hwnd, GA_ROOT) };
        let target = if root.0.is_null() { hwnd } else { root };

        let mut pid: u32 = 0;
        unsafe {
            let _ = GetWindowThreadProcessId(target, Some(&mut pid));
        }

        // CRITICAL: Never call GetWindowTextLengthW/GetWindowTextW on our own process's HWND.
        // Win32 dispatches those as synchronous WM_GETTEXT SendMessage calls to our Main Thread,
        // which deadlocks if the Main Thread is busy or waiting on a worker.
        if pid == self.own_pid {
            return Some(WindowInfo {
                root_hwnd: target.0 as usize as isize,
                root_pid: pid,
                title: "Cadence".to_string(),
                process_name: "cadence.exe".to_string(),
                is_minimized: unsafe { IsIconic(target).as_bool() },
            });
        }

        if self.skip_metadata {
            return Some(WindowInfo {
                root_hwnd: target.0 as usize as isize,
                root_pid: pid,
                title: String::new(),
                process_name: String::new(),
                is_minimized: unsafe { IsIconic(target).as_bool() },
            });
        }

        Some(WindowInfo {
            root_hwnd: target.0 as usize as isize,
            root_pid: pid,
            title: Self::read_title(target),
            process_name: Self::read_process_name(pid),
            is_minimized: unsafe { IsIconic(target).as_bool() },
        })
    }
}

struct EnumCtx {
    own_pid: u32,
    out: Vec<WindowEntry>,
}

unsafe extern "system" fn enum_windows_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    let ctx = &mut *(lparam.0 as *mut EnumCtx);
    if !IsWindowVisible(hwnd).as_bool() {
        return BOOL(1);
    }
    let ex_style = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
    if (ex_style as u32 & WS_EX_TOOLWINDOW.0) != 0 {
        return BOOL(1);
    }
    if Win32WindowInspector::is_cloaked(hwnd) {
        return BOOL(1);
    }
    let mut pid: u32 = 0;
    let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 || pid == ctx.own_pid {
        return BOOL(1);
    }
    let class = Win32WindowInspector::read_class(hwnd);
    if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
        return BOOL(1);
    }
    let title = Win32WindowInspector::read_title(hwnd);
    if title.trim().is_empty() {
        return BOOL(1);
    }
    let process_name = Win32WindowInspector::read_process_name(pid);
    ctx.out.push(WindowEntry {
        hwnd: hwnd.0 as usize as isize,
        pid,
        title,
        process_name,
    });
    BOOL(1)
}

impl WindowInspector for Win32WindowInspector {
    fn foreground_window(&self) -> Option<WindowInfo> {
        let hwnd = unsafe { GetForegroundWindow() };
        self.resolve_root_info(hwnd)
    }

    fn window_at_point(&self, x: i32, y: i32) -> Option<WindowInfo> {
        let hwnd = unsafe { WindowFromPoint(POINT { x, y }) };
        self.resolve_root_info(hwnd)
    }

    fn window_info(&self, hwnd: isize) -> Option<WindowInfo> {
        let h = HWND(hwnd as usize as *mut c_void);
        if h.0.is_null() {
            return None;
        }
        self.resolve_root_info(h)
    }

    fn cursor_position(&self) -> Option<(i32, i32)> {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) }.is_ok() {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    fn list_windows(&self) -> Vec<WindowEntry> {
        let mut ctx = EnumCtx {
            own_pid: self.own_pid,
            out: Vec::new(),
        };
        unsafe {
            let _ = EnumWindows(Some(enum_windows_cb), LPARAM(&mut ctx as *mut EnumCtx as isize));
        }
        ctx.out.sort_by_key(|a| a.title.to_lowercase());
        ctx.out
    }

    fn is_window_minimized(&self, hwnd: isize) -> bool {
        let h = HWND(hwnd as usize as *mut c_void);
        if h.0.is_null() {
            return false;
        }
        unsafe { IsIconic(h).as_bool() }
    }
}

/// Restores (if minimized) and brings the target top-level window to the foreground.
pub fn focus_window(hwnd: isize) {
    let h = HWND(hwnd as usize as *mut c_void);
    if h.0.is_null() {
        return;
    }
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
        let _ = SetForegroundWindow(h);
    }
}
