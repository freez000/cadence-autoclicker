use std::ffi::c_void;

use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, E_ACCESSDENIED, HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    ChildWindowFromPointEx, GetClassLongW, GetCursorPos, GetSystemMetrics, IsWindow,
    PostMessageW, RealChildWindowFromPoint, WindowFromPoint, CS_DBLCLKS, CWP_SKIPDISABLED,
    CWP_SKIPINVISIBLE, CWP_SKIPTRANSPARENT, GCL_STYLE, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN,
    SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MBUTTONDBLCLK, WM_MBUTTONDOWN, WM_MBUTTONUP, WM_RBUTTONDBLCLK, WM_RBUTTONDOWN,
    WM_RBUTTONUP,
};

use crate::core::timing::{normalize_virtual_desktop, pack_client_lparam, pack_key_lparam};
use crate::core::traits::{BackgroundHoldHandle, InputError, InputInjector};
use crate::models::MouseButtonKind;

use super::SELF_INJECT_TAG;

// Defined locally to avoid adding Win32_System_SystemServices feature to Cargo.toml.
const MK_LBUTTON: usize = 0x0001;
const MK_RBUTTON: usize = 0x0002;
const MK_MBUTTON: usize = 0x0010;

#[derive(Default)]
pub struct Win32InputInjector;

impl Win32InputInjector {
    fn mouse_flags(button: MouseButtonKind) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
        match button {
            MouseButtonKind::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButtonKind::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButtonKind::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        }
    }

    fn bg_messages(button: MouseButtonKind) -> (u32, u32, u32, usize) {
        match button {
            MouseButtonKind::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK, MK_LBUTTON),
            MouseButtonKind::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, WM_RBUTTONDBLCLK, MK_RBUTTON),
            MouseButtonKind::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MBUTTONDBLCLK, MK_MBUTTON),
        }
    }

    fn normalize_screen_point(x: i32, y: i32) -> (i32, i32) {
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        normalize_virtual_desktop(x, y, vx, vy, vw, vh)
    }

    fn send_inputs(inputs: &[INPUT]) -> Result<(), InputError> {
        let sent = unsafe { SendInput(inputs, std::mem::size_of::<INPUT>() as i32) };
        if sent != inputs.len() as u32 {
            return Err(InputError::UipiBlocked);
        }
        Ok(())
    }

    fn mouse_input(dx: i32, dy: i32, flags: MOUSE_EVENT_FLAGS) -> INPUT {
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: SELF_INJECT_TAG,
                },
            },
        }
    }

    fn key_input(vk: u16, extended: bool, up: bool) -> INPUT {
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
        let mut flags = KEYBD_EVENT_FLAGS(0);
        if extended {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: scan,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: SELF_INJECT_TAG,
                },
            },
        }
    }

    /// Walks down the child HWND hierarchy (max 64 hops) to find the deepest visible,
    /// enabled, non-transparent child control under `screen_pt` (handles Chromium/Electron,
    /// Java Swing, Qt, and group-boxes).
    fn resolve_deepest_child(root: HWND, screen_pt: POINT) -> Result<(HWND, POINT), InputError> {
        if root.0.is_null() || !unsafe { IsWindow(Some(root)).as_bool() } {
            return Err(InputError::TargetNotFound);
        }
        let mut current = root;
        let skip_flags = CWP_SKIPINVISIBLE | CWP_SKIPDISABLED | CWP_SKIPTRANSPARENT;

        for _ in 0..64 {
            let mut client_pt = screen_pt;
            if !unsafe { ScreenToClient(current, &mut client_pt).as_bool() } {
                break;
            }
            let child = unsafe { ChildWindowFromPointEx(current, client_pt, skip_flags) };
            let next = if !child.0.is_null() && child != current {
                child
            } else {
                let real = unsafe { RealChildWindowFromPoint(current, client_pt) };
                if !real.0.is_null() && real != current {
                    real
                } else {
                    break;
                }
            };
            current = next;
        }

        let mut final_pt = screen_pt;
        if !unsafe { ScreenToClient(current, &mut final_pt).as_bool() } {
            return Err(InputError::Failed);
        }
        Ok((current, final_pt))
    }

    fn post_msg(hwnd: HWND, msg: u32, wparam: usize, lparam: isize) -> Result<(), InputError> {
        let res = unsafe { PostMessageW(Some(hwnd), msg, WPARAM(wparam), LPARAM(lparam)) };
        match res {
            Ok(()) => Ok(()),
            Err(e) => {
                let code = e.code();
                if code == E_ACCESSDENIED || code == ERROR_ACCESS_DENIED.to_hresult() {
                    Err(InputError::UipiBlocked)
                } else if !unsafe { IsWindow(Some(hwnd)).as_bool() } {
                    Err(InputError::TargetNotFound)
                } else {
                    Err(InputError::Failed)
                }
            }
        }
    }

    fn resolve_target_root(
        target_root_hwnd: Option<isize>,
        screen_pt: POINT,
    ) -> Result<HWND, InputError> {
        if let Some(raw) = target_root_hwnd {
            let h = HWND(raw as usize as *mut c_void);
            if h.0.is_null() || !unsafe { IsWindow(Some(h)).as_bool() } {
                return Err(InputError::TargetNotFound);
            }
            return Ok(h);
        }
        let h = unsafe { WindowFromPoint(screen_pt) };
        if h.0.is_null() || !unsafe { IsWindow(Some(h)).as_bool() } {
            return Err(InputError::TargetNotFound);
        }
        Ok(h)
    }
}

impl InputInjector for Win32InputInjector {
    fn send_mouse_click(&self, button: MouseButtonKind) -> Result<(), InputError> {
        let (down, up) = Self::mouse_flags(button);
        let inputs = [Self::mouse_input(0, 0, down), Self::mouse_input(0, 0, up)];
        Self::send_inputs(&inputs)
    }

    fn send_mouse_down(&self, button: MouseButtonKind) -> Result<(), InputError> {
        let (down, _) = Self::mouse_flags(button);
        Self::send_inputs(&[Self::mouse_input(0, 0, down)])
    }

    fn send_mouse_up(&self, button: MouseButtonKind) -> Result<(), InputError> {
        let (_, up) = Self::mouse_flags(button);
        Self::send_inputs(&[Self::mouse_input(0, 0, up)])
    }

    fn send_mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        let (nx, ny) = Self::normalize_screen_point(x, y);
        let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        Self::send_inputs(&[Self::mouse_input(nx, ny, flags)])
    }

    fn send_key_down(&self, vk: u16, extended: bool) -> Result<(), InputError> {
        Self::send_inputs(&[Self::key_input(vk, extended, false)])
    }

    fn send_key_up(&self, vk: u16, extended: bool) -> Result<(), InputError> {
        Self::send_inputs(&[Self::key_input(vk, extended, true)])
    }

    fn send_mouse_click_and_restore(
        &self,
        x: i32,
        y: i32,
        button: MouseButtonKind,
        double: bool,
    ) -> Result<(), InputError> {
        let mut orig = POINT::default();
        let has_orig = unsafe { GetCursorPos(&mut orig) }.is_ok();
        let (tx, ty) = Self::normalize_screen_point(x, y);
        let move_flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        let (down, up) = Self::mouse_flags(button);

        let mut inputs = Vec::with_capacity(if double { 6 } else { 4 });
        inputs.push(Self::mouse_input(tx, ty, move_flags));
        inputs.push(Self::mouse_input(0, 0, down));
        inputs.push(Self::mouse_input(0, 0, up));
        if double {
            inputs.push(Self::mouse_input(0, 0, down));
            inputs.push(Self::mouse_input(0, 0, up));
        }
        if has_orig {
            let (ox, oy) = Self::normalize_screen_point(orig.x, orig.y);
            inputs.push(Self::mouse_input(ox, oy, move_flags));
        }
        Self::send_inputs(&inputs)
    }

    fn post_background_mouse_click(
        &self,
        target_root_hwnd: Option<isize>,
        screen_x: i32,
        screen_y: i32,
        button: MouseButtonKind,
        double: bool,
    ) -> Result<(), InputError> {
        let screen_pt = POINT {
            x: screen_x,
            y: screen_y,
        };
        let root = Self::resolve_target_root(target_root_hwnd, screen_pt)?;
        let (hwnd, client_pt) = Self::resolve_deepest_child(root, screen_pt)?;
        let lparam = pack_client_lparam(client_pt.x, client_pt.y);
        let (down_msg, up_msg, dbl_msg, mk_flag) = Self::bg_messages(button);

        Self::post_msg(hwnd, down_msg, mk_flag, lparam)?;
        Self::post_msg(hwnd, up_msg, 0, lparam)?;
        if double {
            let class_style = unsafe { GetClassLongW(hwnd, GCL_STYLE) };
            let second_down = if (class_style & CS_DBLCLKS.0) != 0 {
                dbl_msg
            } else {
                down_msg
            };
            Self::post_msg(hwnd, second_down, mk_flag, lparam)?;
            Self::post_msg(hwnd, up_msg, 0, lparam)?;
        }
        Ok(())
    }

    fn post_background_mouse_down(
        &self,
        target_root_hwnd: Option<isize>,
        screen_x: i32,
        screen_y: i32,
        button: MouseButtonKind,
    ) -> Result<BackgroundHoldHandle, InputError> {
        let screen_pt = POINT {
            x: screen_x,
            y: screen_y,
        };
        let root = Self::resolve_target_root(target_root_hwnd, screen_pt)?;
        let (hwnd, client_pt) = Self::resolve_deepest_child(root, screen_pt)?;
        let lparam = pack_client_lparam(client_pt.x, client_pt.y);
        let (down_msg, _, _, mk_flag) = Self::bg_messages(button);
        Self::post_msg(hwnd, down_msg, mk_flag, lparam)?;
        Ok(BackgroundHoldHandle {
            hwnd: hwnd.0 as usize as isize,
            client_x: client_pt.x,
            client_y: client_pt.y,
            button,
        })
    }

    fn post_background_mouse_up(&self, handle: BackgroundHoldHandle) -> Result<(), InputError> {
        let hwnd = HWND(handle.hwnd as usize as *mut c_void);
        if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return Err(InputError::TargetNotFound);
        }
        let lparam = pack_client_lparam(handle.client_x, handle.client_y);
        let (_, up_msg, _, _) = Self::bg_messages(handle.button);
        Self::post_msg(hwnd, up_msg, 0, lparam)
    }

    fn post_background_key_down(
        &self,
        target_root_hwnd: isize,
        vk: u16,
        extended: bool,
    ) -> Result<(), InputError> {
        let hwnd = HWND(target_root_hwnd as usize as *mut c_void);
        if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return Err(InputError::TargetNotFound);
        }
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
        let lparam = pack_key_lparam(scan, extended, false);
        Self::post_msg(hwnd, WM_KEYDOWN, vk as usize, lparam)
    }

    fn post_background_key_up(
        &self,
        target_root_hwnd: isize,
        vk: u16,
        extended: bool,
    ) -> Result<(), InputError> {
        let hwnd = HWND(target_root_hwnd as usize as *mut c_void);
        if hwnd.0.is_null() || !unsafe { IsWindow(Some(hwnd)).as_bool() } {
            return Err(InputError::TargetNotFound);
        }
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 };
        let lparam = pack_key_lparam(scan, extended, true);
        Self::post_msg(hwnd, WM_KEYUP, vk as usize, lparam)
    }
}
