use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN,
    MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP,
    MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, MOUSE_EVENT_FLAGS, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::core::timing::normalize_virtual_desktop;
use crate::core::traits::{InputError, InputInjector};
use crate::models::MouseButtonKind;

use super::SELF_INJECT_TAG;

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
        let vx = unsafe { GetSystemMetrics(SM_XVIRTUALSCREEN) };
        let vy = unsafe { GetSystemMetrics(SM_YVIRTUALSCREEN) };
        let vw = unsafe { GetSystemMetrics(SM_CXVIRTUALSCREEN) };
        let vh = unsafe { GetSystemMetrics(SM_CYVIRTUALSCREEN) };
        let (nx, ny) = normalize_virtual_desktop(x, y, vx, vy, vw, vh);
        let flags = MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK;
        Self::send_inputs(&[Self::mouse_input(nx, ny, flags)])
    }

    fn send_key_down(&self, vk: u16, extended: bool) -> Result<(), InputError> {
        Self::send_inputs(&[Self::key_input(vk, extended, false)])
    }

    fn send_key_up(&self, vk: u16, extended: bool) -> Result<(), InputError> {
        Self::send_inputs(&[Self::key_input(vk, extended, true)])
    }
}
