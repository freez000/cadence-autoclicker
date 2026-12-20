use crate::models::{MouseButtonKind, WindowEntry};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputError {
    UipiBlocked,
    Failed,
}

pub trait InputInjector: Send + Sync {
    fn send_mouse_click(&self, button: MouseButtonKind) -> Result<(), InputError>;
    fn send_mouse_down(&self, button: MouseButtonKind) -> Result<(), InputError>;
    fn send_mouse_up(&self, button: MouseButtonKind) -> Result<(), InputError>;
    fn send_mouse_move(&self, x: i32, y: i32) -> Result<(), InputError>;
    fn send_key_down(&self, vk: u16, extended: bool) -> Result<(), InputError>;
    fn send_key_up(&self, vk: u16, extended: bool) -> Result<(), InputError>;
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
    fn cursor_position(&self) -> Option<(i32, i32)>;
    fn list_windows(&self) -> Vec<WindowEntry>;
    fn is_window_minimized(&self, hwnd: isize) -> bool;
}
