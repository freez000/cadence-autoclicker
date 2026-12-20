#[cfg(windows)]
pub mod hooks;
#[cfg(windows)]
pub mod hud_win32;
#[cfg(windows)]
pub mod input;
#[cfg(windows)]
pub mod timer;
#[cfg(windows)]
pub mod windows;

/// Unique tag stamped on `dwExtraInfo` of every synthetic event injected by Cadence
/// so our low-level hooks can ignore our own inputs unconditionally.
pub const SELF_INJECT_TAG: usize = 0x4341_4445;
