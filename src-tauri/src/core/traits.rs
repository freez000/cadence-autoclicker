use crate::models::{MouseButtonKind, WindowEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    UipiBlocked,
    TargetNotFound,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BackgroundHoldHandle {
    pub hwnd: isize,
    pub client_x: i32,
    pub client_y: i32,
    pub button: MouseButtonKind,
}

pub trait InputInjector: Send + Sync {
    fn send_mouse_click(&self, button: MouseButtonKind) -> Result<(), InputError>;
    fn send_mouse_down(&self, button: MouseButtonKind) -> Result<(), InputError>;
    fn send_mouse_up(&self, button: MouseButtonKind) -> Result<(), InputError>;
    fn send_mouse_move(&self, x: i32, y: i32) -> Result<(), InputError>;
    fn send_key_down(&self, vk: u16, extended: bool) -> Result<(), InputError>;
    fn send_key_up(&self, vk: u16, extended: bool) -> Result<(), InputError>;

    /// Atomic move -> down -> up -> restore cursor in a single `SendInput` batch.
    fn send_mouse_click_and_restore(
        &self,
        _x: i32,
        _y: i32,
        _button: MouseButtonKind,
        _double: bool,
    ) -> Result<(), InputError> {
        Err(InputError::Failed)
    }

    /// Posts WM_*BUTTONDOWN/UP (and DBLCLK when `double` is true) directly to the target
    /// window/deepest child without moving the cursor or stealing focus.
    fn post_background_mouse_click(
        &self,
        _target_root_hwnd: Option<isize>,
        _screen_x: i32,
        _screen_y: i32,
        _button: MouseButtonKind,
        _double: bool,
    ) -> Result<(), InputError> {
        Err(InputError::Failed)
    }

    fn post_background_mouse_down(
        &self,
        _target_root_hwnd: Option<isize>,
        _screen_x: i32,
        _screen_y: i32,
        _button: MouseButtonKind,
    ) -> Result<BackgroundHoldHandle, InputError> {
        Err(InputError::Failed)
    }

    fn post_background_mouse_up(&self, _handle: BackgroundHoldHandle) -> Result<(), InputError> {
        Err(InputError::Failed)
    }

    fn post_background_key_down(
        &self,
        _target_root_hwnd: isize,
        _vk: u16,
        _extended: bool,
    ) -> Result<(), InputError> {
        Err(InputError::Failed)
    }

    fn post_background_key_up(
        &self,
        _target_root_hwnd: isize,
        _vk: u16,
        _extended: bool,
    ) -> Result<(), InputError> {
        Err(InputError::Failed)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WindowInfo {
    pub root_hwnd: isize,
    pub root_pid: u32,
    pub title: String,
    pub process_name: String,
    pub is_minimized: bool,
}

pub trait WindowInspector: Send + Sync {
    fn foreground_window(&self) -> Option<WindowInfo>;
    fn window_at_point(&self, x: i32, y: i32) -> Option<WindowInfo>;
    fn window_info(&self, _hwnd: isize) -> Option<WindowInfo> {
        None
    }
    fn cursor_position(&self) -> Option<(i32, i32)>;
    fn list_windows(&self) -> Vec<WindowEntry>;
    fn is_window_minimized(&self, hwnd: isize) -> bool;
}
