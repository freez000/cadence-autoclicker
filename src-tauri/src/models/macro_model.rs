use serde::{Deserialize, Serialize};

use super::config::{ClickKind, HotkeyBinding, MouseButtonKind, TriggerMode};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MacroStep {
    MouseClick {
        id: String,
        button: MouseButtonKind,
        click_kind: ClickKind,
        x: Option<i32>,
        y: Option<i32>,
    },
    MouseMove {
        id: String,
        x: i32,
        y: i32,
    },
    KeyTap {
        id: String,
        vk: u16,
        label: String,
        dwell_ms: u64,
        #[serde(default)]
        extended: bool,
    },
    KeyDown {
        id: String,
        vk: u16,
        label: String,
        #[serde(default)]
        extended: bool,
    },
    KeyUp {
        id: String,
        vk: u16,
        label: String,
        #[serde(default)]
        extended: bool,
    },
    Delay {
        id: String,
        ms: u64,
    },
}

impl MacroStep {
    pub fn sanitize(&mut self) {
        match self {
            MacroStep::KeyTap { dwell_ms, .. } => {
                *dwell_ms = (*dwell_ms).clamp(1, 5_000);
            }
            MacroStep::Delay { ms, .. } => {
                *ms = (*ms).clamp(1, 600_000);
            }
            _ => {}
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", content = "value", rename_all = "snake_case")]
pub enum MacroRepeatMode {
    Once,
    Count(u32),
    Loop,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroScript {
    pub id: String,
    pub name: String,
    pub steps: Vec<MacroStep>,
    pub repeat_mode: MacroRepeatMode,
    pub speed_multiplier: f64,
}

impl MacroScript {
    pub fn new_empty(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            steps: Vec::new(),
            repeat_mode: MacroRepeatMode::Once,
            speed_multiplier: 1.0,
        }
    }

    pub fn sanitize(&mut self) {
        if self.name.trim().is_empty() {
            self.name = "Macro".to_string();
        }
        if !self.speed_multiplier.is_finite() {
            self.speed_multiplier = 1.0;
        }
        self.speed_multiplier = self.speed_multiplier.clamp(0.1, 10.0);
        if let MacroRepeatMode::Count(n) = self.repeat_mode {
            self.repeat_mode = MacroRepeatMode::Count(n.max(1));
        }
        for step in &mut self.steps {
            step.sanitize();
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroProfileConfig {
    pub active_macro_id: String,
    pub macros: Vec<MacroScript>,
    pub record_delays: bool,
    pub record_mouse_moves: bool,
    pub play_hotkey: Option<HotkeyBinding>,
    pub record_hotkey: Option<HotkeyBinding>,
    pub trigger_mode: TriggerMode,
}

impl Default for MacroProfileConfig {
    fn default() -> Self {
        let initial = MacroScript::new_empty("macro-1", "Sequence 1");
        Self {
            active_macro_id: initial.id.clone(),
            macros: vec![initial],
            record_delays: true,
            record_mouse_moves: false,
            play_hotkey: Some(HotkeyBinding::key(0x77, "F8")), // VK_F8
            record_hotkey: Some(HotkeyBinding::key(0x78, "F9")), // VK_F9
            trigger_mode: TriggerMode::Toggle,
        }
    }
}

impl MacroProfileConfig {
    pub fn sanitize(&mut self) {
        if self.macros.is_empty() {
            self.macros.push(MacroScript::new_empty("macro-1", "Sequence 1"));
        }
        for m in &mut self.macros {
            m.sanitize();
        }
        if !self.macros.iter().any(|m| m.id == self.active_macro_id) {
            self.active_macro_id = self.macros[0].id.clone();
        }
    }

    pub fn active_macro(&self) -> &MacroScript {
        self.macros
            .iter()
            .find(|m| m.id == self.active_macro_id)
            .unwrap_or(&self.macros[0])
    }
}
