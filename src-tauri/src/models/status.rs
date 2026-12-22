use serde::{Deserialize, Serialize};

use super::config::AppConfigStore;
use super::macro_model::MacroRecordMode;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModuleKind {
    Mouse,
    Keyboard,
    Macro,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardStatus {
    Clear,
    OwnAppFocused,
    CursorOverGui,
    FixedPointOverGui,
    TargetWindowLost,
    TargetWindowMinimized,
    BlockedUipi,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum CaptureRequest {
    None,
    Hotkey { slot: String },
    TargetKey,
    PickPoint,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WindowEntry {
    pub hwnd: isize,
    pub pid: u32,
    pub title: String,
    pub process_name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TelemetrySnapshot {
    pub mouse_running: bool,
    pub keyboard_running: bool,
    pub macro_running: bool,
    pub macro_recording: bool,
    #[serde(default)]
    pub record_countdown_secs: Option<u32>,
    #[serde(default)]
    pub record_mode: Option<MacroRecordMode>,
    pub macro_step_index: Option<usize>,
    pub guard: GuardStatus,
    pub mouse_clicks: u64,
    pub keyboard_presses: u64,
    pub macro_cycles: u64,
    pub effective_mouse_cps: f64,
    pub effective_keyboard_kps: f64,
    pub active_profile_name: String,
    pub target_window_label: String,
    pub capture_mode: CaptureRequest,
    pub uipi_warning: Option<String>,
}

impl Default for TelemetrySnapshot {
    fn default() -> Self {
        Self {
            mouse_running: false,
            keyboard_running: false,
            macro_running: false,
            macro_recording: false,
            record_countdown_secs: None,
            record_mode: None,
            macro_step_index: None,
            guard: GuardStatus::Clear,
            mouse_clicks: 0,
            keyboard_presses: 0,
            macro_cycles: 0,
            effective_mouse_cps: 0.0,
            effective_keyboard_kps: 0.0,
            active_profile_name: "Default".to_string(),
            target_window_label: String::new(),
            capture_mode: CaptureRequest::None,
            uipi_warning: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputPulse {
    pub kind: String,
    pub code: String,
    pub vk: Option<u16>,
    #[serde(default)]
    pub pressed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FullAppState {
    pub store: AppConfigStore,
    pub telemetry: TelemetrySnapshot,
    pub version: String,
}
