#[cfg(windows)]
pub mod file_dialog_win32;
#[cfg(windows)]
pub mod hooks;
#[cfg(windows)]
pub mod hud_win32;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod rec_border_win32;
#[cfg(windows)]
pub mod reticle_win32;
#[cfg(windows)]
pub mod timer;
#[cfg(windows)]
pub mod webview_mem_win32;
#[cfg(windows)]
pub mod windows;

/// Unique tag stamped on `dwExtraInfo` of every synthetic event injected by Cadence
/// so our low-level hooks ignore ONLY our own synthetic inputs.
pub const SELF_INJECT_TAG: usize = 0x4341_4445;
