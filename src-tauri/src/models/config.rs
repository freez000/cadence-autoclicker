use serde::{Deserialize, Serialize};

use super::macro_model::MacroProfileConfig;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButtonKind {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickKind {
    Single,
    Double,
    Hold,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum PositionMode {
    FollowCursor,
    Fixed { x: i32, y: i32 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum FixedClickMode {
    #[default]
    Background,
    SnapReturn,
    Standard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    Toggle,
    Hold,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum StopCondition {
    Unlimited,
    ClickCount(u64),
    DurationSecs(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RateMode {
    Cps,
    IntervalMs,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub vk: u16,
    pub label: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub is_mouse: bool,
}

impl HotkeyBinding {
    pub fn key(vk: u16, label: impl Into<String>) -> Self {
        Self {
            vk,
            label: label.into(),
            ctrl: false,
            alt: false,
            shift: false,
            is_mouse: false,
        }
    }

    pub fn matches_event(
        &self,
        vk: u16,
        ctrl: bool,
        alt: bool,
        shift: bool,
        is_mouse: bool,
    ) -> bool {
        self.vk == vk
            && self.is_mouse == is_mouse
            && self.ctrl == ctrl
            && self.alt == alt
            && self.shift == shift
    }
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MouseConfig {
    pub button: MouseButtonKind,
    pub click_kind: ClickKind,
    pub rate_mode: RateMode,
    pub cps: f64,
    pub interval_ms: u64,
    pub jitter_enabled: bool,
    pub jitter_ms: u64,
    pub position_mode: PositionMode,
    #[serde(default)]
    pub fixed_click_mode: FixedClickMode,
    #[serde(default = "default_true")]
    pub show_fixed_reticle: bool,
    pub trigger_mode: TriggerMode,
    pub stop_condition: StopCondition,
    pub hotkey: Option<HotkeyBinding>,
}

impl Default for MouseConfig {
    fn default() -> Self {
        Self {
            button: MouseButtonKind::Left,
            click_kind: ClickKind::Single,
            rate_mode: RateMode::Cps,
            cps: 12.0,
            interval_ms: 83,
            jitter_enabled: false,
            jitter_ms: 8,
            position_mode: PositionMode::FollowCursor,
            fixed_click_mode: FixedClickMode::Background,
            show_fixed_reticle: true,
            trigger_mode: TriggerMode::Toggle,
            stop_condition: StopCondition::Unlimited,
            hotkey: Some(HotkeyBinding::key(0x75, "F6")), // VK_F6
        }
    }
}

impl MouseConfig {
    pub fn sanitize(&mut self) {
        if !self.cps.is_finite() {
            self.cps = 12.0;
        }
        self.cps = self.cps.clamp(0.1, 250.0);
        self.interval_ms = self.interval_ms.clamp(1, 3_600_000);
        self.jitter_ms = self.jitter_ms.min(5_000);
        if let StopCondition::ClickCount(n) = self.stop_condition {
            self.stop_condition = StopCondition::ClickCount(n.max(1));
        }
        if let StopCondition::DurationSecs(s) = self.stop_condition {
            self.stop_condition = StopCondition::DurationSecs(s.max(1));
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyPressMode {
    Tap,
    Hold,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyboardConfig {
    pub target_vk: u16,
    pub target_label: String,
    pub press_mode: KeyPressMode,
    pub dwell_ms: u64,
    pub rate_mode: RateMode,
    pub kps: f64,
    pub interval_ms: u64,
    pub jitter_enabled: bool,
    pub jitter_ms: u64,
    pub trigger_mode: TriggerMode,
    pub stop_condition: StopCondition,
    pub hotkey: Option<HotkeyBinding>,
}

impl Default for KeyboardConfig {
    fn default() -> Self {
        Self {
            target_vk: 0x45, // 'E'
            target_label: "E".to_string(),
            press_mode: KeyPressMode::Tap,
            dwell_ms: 25,
            rate_mode: RateMode::Cps,
            kps: 8.0,
            interval_ms: 125,
            jitter_enabled: false,
            jitter_ms: 12,
            trigger_mode: TriggerMode::Toggle,
            stop_condition: StopCondition::Unlimited,
            hotkey: Some(HotkeyBinding::key(0x76, "F7")), // VK_F7
        }
    }
}

impl KeyboardConfig {
    pub fn sanitize(&mut self) {
        if !self.kps.is_finite() {
            self.kps = 8.0;
        }
        self.kps = self.kps.clamp(0.1, 250.0);
        self.interval_ms = self.interval_ms.clamp(1, 3_600_000);
        self.dwell_ms = self.dwell_ms.clamp(1, 5_000);
        self.jitter_ms = self.jitter_ms.min(5_000);
        if self.target_label.trim().is_empty() {
            self.target_label = "E".to_string();
            self.target_vk = 0x45;
        }
        if let StopCondition::ClickCount(n) = self.stop_condition {
            self.stop_condition = StopCondition::ClickCount(n.max(1));
        }
        if let StopCondition::DurationSecs(s) = self.stop_condition {
            self.stop_condition = StopCondition::DurationSecs(s.max(1));
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TargetWindowConfig {
    pub enabled: bool,
    pub hwnd: Option<isize>,
    pub process_name: Option<String>,
    pub title_contains: Option<String>,
    pub pause_on_focus_loss: bool,
}

impl Default for TargetWindowConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            hwnd: None,
            process_name: None,
            title_contains: None,
            pause_on_focus_loss: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimPreset {
    Mechanical,
    Pulse,
    Flat,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HudCorner {
    TopRight,
    TopLeft,
    BottomRight,
    BottomLeft,
    Custom,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HudConfig {
    pub visible: bool,
    pub click_through: bool,
    pub corner: HudCorner,
    pub custom_x: Option<i32>,
    pub custom_y: Option<i32>,
    pub show_rate: bool,
    pub show_count: bool,
    pub show_target: bool,
}

impl Default for HudConfig {
    fn default() -> Self {
        Self {
            visible: false,
            click_through: true,
            corner: HudCorner::TopRight,
            custom_x: None,
            custom_y: None,
            show_rate: true,
            show_count: true,
            show_target: true,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UiSettings {
    pub anim_preset: AnimPreset,
    pub anim_intensity: f64,
    pub anim_speed: f64,
    #[serde(default = "default_true")]
    pub show_3d_keyboard: bool,
    #[serde(default = "default_true")]
    pub show_3d_mouse: bool,
    #[serde(default = "default_true")]
    pub live_gui_preview: bool,
    pub always_on_top: bool,
    pub minimize_to_tray: bool,
    pub language: String,
    pub hud: HudConfig,
    pub panic_hotkey: Option<HotkeyBinding>,
}

impl Default for UiSettings {
    fn default() -> Self {
        Self {
            anim_preset: AnimPreset::Mechanical,
            anim_intensity: 1.0,
            anim_speed: 1.0,
            show_3d_keyboard: true,
            show_3d_mouse: true,
            live_gui_preview: true,
            always_on_top: false,
            minimize_to_tray: false,
            language: "en".to_string(),
            hud: HudConfig::default(),
            panic_hotkey: Some(HotkeyBinding::key(0x7B, "F12")), // VK_F12
        }
    }
}

impl UiSettings {
    pub fn sanitize(&mut self) {
        if !self.anim_intensity.is_finite() {
            self.anim_intensity = 1.0;
        }
        if !self.anim_speed.is_finite() {
            self.anim_speed = 1.0;
        }
        self.anim_intensity = self.anim_intensity.clamp(0.0, 1.5);
        self.anim_speed = self.anim_speed.clamp(0.5, 2.0);
        if self.language != "fr" && self.language != "en" {
            self.language = "en".to_string();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub mouse: MouseConfig,
    pub keyboard: KeyboardConfig,
    pub macro_config: MacroProfileConfig,
    pub target_window: TargetWindowConfig,
}

impl Profile {
    pub fn new_default(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            mouse: MouseConfig::default(),
            keyboard: KeyboardConfig::default(),
            macro_config: MacroProfileConfig::default(),
            target_window: TargetWindowConfig::default(),
        }
    }

    pub fn sanitize(&mut self) {
        let trimmed = self.name.trim();
        if trimmed.is_empty() {
            self.name = "Profile".to_string();
        } else if trimmed.len() > 48 {
            self.name = trimmed.chars().take(48).collect();
        } else {
            self.name = trimmed.to_string();
        }
        self.mouse.sanitize();
        self.keyboard.sanitize();
        self.macro_config.sanitize();
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AppConfigStore {
    pub version: u32,
    pub active_profile_id: String,
    pub profiles: Vec<Profile>,
    pub ui: UiSettings,
}

impl Default for AppConfigStore {
    fn default() -> Self {
        let default_profile = Profile::new_default("default", "Default");
        Self {
            version: 1,
            active_profile_id: default_profile.id.clone(),
            profiles: vec![default_profile],
            ui: UiSettings::default(),
        }
    }
}

impl AppConfigStore {
    pub fn sanitize(&mut self) {
        if self.profiles.is_empty() {
            self.profiles.push(Profile::new_default("default", "Default"));
        }
        if self.profiles.len() > 100 {
            self.profiles.truncate(100);
        }
        for p in &mut self.profiles {
            p.sanitize();
        }
        if !self.profiles.iter().any(|p| p.id == self.active_profile_id) {
            self.active_profile_id = self.profiles[0].id.clone();
        }
        self.ui.sanitize();
    }

    pub fn active_profile(&self) -> &Profile {
        self.profiles
            .iter()
            .find(|p| p.id == self.active_profile_id)
            .unwrap_or(&self.profiles[0])
    }

    pub fn active_profile_mut(&mut self) -> &mut Profile {
        let target_id = self.active_profile_id.clone();
        if let Some(pos) = self.profiles.iter().position(|p| p.id == target_id) {
            &mut self.profiles[pos]
        } else {
            &mut self.profiles[0]
        }
    }
}
