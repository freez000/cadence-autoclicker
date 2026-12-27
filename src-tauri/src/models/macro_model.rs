use serde::{Deserialize, Serialize};

use super::config::{ClickKind, HotkeyBinding, MouseButtonKind, TriggerMode};

fn default_true() -> bool {
    true
}

fn default_one() -> u32 {
    1
}

fn default_gap_ms() -> u64 {
    60
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MousePathPoint {
    pub x: i32,
    pub y: i32,
    #[serde(default)]
    pub dt_ms: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum MacroStep {
    MouseClick {
        id: String,
        button: MouseButtonKind,
        click_kind: ClickKind,
        x: Option<i32>,
        y: Option<i32>,
        #[serde(default = "default_one")]
        repeat: u32,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    MouseMove {
        id: String,
        x: i32,
        y: i32,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    MousePath {
        id: String,
        points: Vec<MousePathPoint>,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    KeyTap {
        id: String,
        vk: u16,
        label: String,
        dwell_ms: u64,
        #[serde(default)]
        extended: bool,
        #[serde(default)]
        ctrl: bool,
        #[serde(default)]
        alt: bool,
        #[serde(default)]
        shift: bool,
        #[serde(default = "default_one")]
        repeat: u32,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    KeyDown {
        id: String,
        vk: u16,
        label: String,
        #[serde(default)]
        extended: bool,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    KeyUp {
        id: String,
        vk: u16,
        label: String,
        #[serde(default)]
        extended: bool,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    Delay {
        id: String,
        ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
    Group {
        id: String,
        name: String,
        steps: Vec<MacroStep>,
        #[serde(default = "default_one")]
        repeat: u32,
        #[serde(default)]
        delay_after_ms: u64,
        #[serde(default = "default_true")]
        enabled: bool,
    },
}

pub const MAX_MACRO_STEPS: usize = 2_000;
pub const MAX_GROUP_STEPS: usize = 500;
pub const MAX_GROUP_DEPTH: usize = 4;
pub const MAX_MOUSE_PATH_POINTS: usize = 5_000;
pub const MAX_TOTAL_PATH_POINTS: usize = 25_000;
pub const MAX_MACRO_NAME_CHARS: usize = 64;
pub const MAX_STEP_LABEL_CHARS: usize = 32;

fn truncate_trimmed(s: &mut String, max_chars: usize, fallback: &str) {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        *s = fallback.to_string();
        return;
    }
    let truncated: String = trimmed.chars().take(max_chars).collect();
    *s = truncated;
}

impl MacroStep {
    pub fn id(&self) -> &str {
        match self {
            MacroStep::MouseClick { id, .. }
            | MacroStep::MouseMove { id, .. }
            | MacroStep::MousePath { id, .. }
            | MacroStep::KeyTap { id, .. }
            | MacroStep::KeyDown { id, .. }
            | MacroStep::KeyUp { id, .. }
            | MacroStep::Delay { id, .. }
            | MacroStep::Group { id, .. } => id,
        }
    }

    pub fn is_enabled(&self) -> bool {
        match self {
            MacroStep::MouseClick { enabled, .. }
            | MacroStep::MouseMove { enabled, .. }
            | MacroStep::MousePath { enabled, .. }
            | MacroStep::KeyTap { enabled, .. }
            | MacroStep::KeyDown { enabled, .. }
            | MacroStep::KeyUp { enabled, .. }
            | MacroStep::Delay { enabled, .. }
            | MacroStep::Group { enabled, .. } => *enabled,
        }
    }

    pub fn repeat_count(&self) -> u32 {
        match self {
            MacroStep::MouseClick { repeat, .. }
            | MacroStep::KeyTap { repeat, .. }
            | MacroStep::Group { repeat, .. } => (*repeat).clamp(1, 999),
            _ => 1,
        }
    }

    pub fn delay_after(&self) -> u64 {
        match self {
            MacroStep::MouseClick { delay_after_ms, .. }
            | MacroStep::MouseMove { delay_after_ms, .. }
            | MacroStep::MousePath { delay_after_ms, .. }
            | MacroStep::KeyTap { delay_after_ms, .. }
            | MacroStep::KeyDown { delay_after_ms, .. }
            | MacroStep::KeyUp { delay_after_ms, .. }
            | MacroStep::Group { delay_after_ms, .. } => *delay_after_ms,
            MacroStep::Delay { .. } => 0,
        }
    }

    pub fn sanitize(&mut self) {
        let mut budget = MAX_TOTAL_PATH_POINTS;
        self.sanitize_with_budget(&mut budget, 0);
    }

    pub fn sanitize_with_budget(&mut self, point_budget: &mut usize, depth: usize) {
        match self {
            MacroStep::MouseClick {
                repeat,
                delay_after_ms,
                ..
            } => {
                *repeat = (*repeat).clamp(1, 999);
                *delay_after_ms = (*delay_after_ms).min(600_000);
            }
            MacroStep::MousePath {
                points,
                delay_after_ms,
                ..
            } => {
                let cap = MAX_MOUSE_PATH_POINTS.min(*point_budget);
                if points.len() > cap {
                    points.truncate(cap);
                }
                *point_budget = point_budget.saturating_sub(points.len());
                for pt in points.iter_mut() {
                    pt.dt_ms = pt.dt_ms.min(60_000);
                }
                *delay_after_ms = (*delay_after_ms).min(600_000);
            }
            MacroStep::MouseMove { delay_after_ms, .. } => {
                *delay_after_ms = (*delay_after_ms).min(600_000);
            }
            MacroStep::KeyDown {
                label,
                delay_after_ms,
                ..
            }
            | MacroStep::KeyUp {
                label,
                delay_after_ms,
                ..
            } => {
                truncate_trimmed(label, MAX_STEP_LABEL_CHARS, "KEY");
                *delay_after_ms = (*delay_after_ms).min(600_000);
            }
            MacroStep::KeyTap {
                label,
                dwell_ms,
                repeat,
                delay_after_ms,
                ..
            } => {
                truncate_trimmed(label, MAX_STEP_LABEL_CHARS, "KEY");
                *dwell_ms = (*dwell_ms).clamp(1, 5_000);
                *repeat = (*repeat).clamp(1, 999);
                *delay_after_ms = (*delay_after_ms).min(600_000);
            }
            MacroStep::Delay { ms, .. } => {
                *ms = (*ms).clamp(1, 600_000);
            }
            MacroStep::Group {
                name,
                steps,
                repeat,
                delay_after_ms,
                ..
            } => {
                truncate_trimmed(name, MAX_MACRO_NAME_CHARS, "Block");
                *repeat = (*repeat).clamp(1, 999);
                *delay_after_ms = (*delay_after_ms).min(600_000);

                // Preserve nested Group blocks up to MAX_GROUP_DEPTH.
                // Any group encountered beyond MAX_GROUP_DEPTH is flattened (or dropped if muted).
                if depth + 1 >= MAX_GROUP_DEPTH {
                    let mut flattened = Vec::with_capacity(steps.len());
                    fn drain_flat(list: Vec<MacroStep>, out: &mut Vec<MacroStep>, rem_depth: usize) {
                        for item in list {
                            if out.len() >= MAX_GROUP_STEPS {
                                break;
                            }
                            if let MacroStep::Group {
                                steps: inner,
                                enabled,
                                ..
                            } = item
                            {
                                if enabled && rem_depth > 0 {
                                    drain_flat(inner, out, rem_depth - 1);
                                }
                            } else {
                                out.push(item);
                            }
                        }
                    }
                    let orig = std::mem::take(steps);
                    drain_flat(orig, &mut flattened, 8);
                    *steps = flattened;
                }

                if steps.len() > MAX_GROUP_STEPS {
                    steps.truncate(MAX_GROUP_STEPS);
                }
                for child in steps.iter_mut() {
                    child.sanitize_with_budget(point_budget, depth + 1);
                }
            }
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MacroReplayTarget {
    #[default]
    Direct,
    BackgroundWindow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MacroRecordMode {
    #[default]
    Live,
    Window,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroRecordSessionOptions {
    #[serde(default)]
    pub mode: MacroRecordMode,
    pub target_hwnd: Option<isize>,
    pub target_label: Option<String>,
    #[serde(default)]
    pub countdown_secs: u32,
    pub record_delays: bool,
    pub record_mouse_moves: bool,
    pub append: bool,
    #[serde(default = "default_true")]
    pub as_block: bool,
    #[serde(default)]
    pub active_macro_id: Option<String>,
    #[serde(default)]
    pub block_name_prefix: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroScript {
    pub id: String,
    pub name: String,
    pub steps: Vec<MacroStep>,
    pub repeat_mode: MacroRepeatMode,
    pub speed_multiplier: f64,
    #[serde(default)]
    pub jitter_enabled: bool,
    #[serde(default)]
    pub jitter_ms: u64,
    #[serde(default = "default_gap_ms")]
    pub default_gap_ms: u64,
    #[serde(default)]
    pub replay_target: MacroReplayTarget,
    #[serde(default)]
    pub captured_window_hwnd: Option<isize>,
    #[serde(default)]
    pub captured_window_label: Option<String>,
}

impl MacroScript {
    pub fn new_empty(id: impl Into<String>, name: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            steps: Vec::new(),
            repeat_mode: MacroRepeatMode::Once,
            speed_multiplier: 1.0,
            jitter_enabled: false,
            jitter_ms: 0,
            default_gap_ms: default_gap_ms(),
            replay_target: MacroReplayTarget::Direct,
            captured_window_hwnd: None,
            captured_window_label: None,
        }
    }

    pub fn sanitize(&mut self) {
        truncate_trimmed(&mut self.name, MAX_MACRO_NAME_CHARS, "Macro");
        if !self.speed_multiplier.is_finite() {
            self.speed_multiplier = 1.0;
        }
        self.speed_multiplier = self.speed_multiplier.clamp(0.1, 10.0);
        self.jitter_ms = self.jitter_ms.min(5_000);
        self.default_gap_ms = self.default_gap_ms.min(60_000);
        if let MacroRepeatMode::Count(n) = self.repeat_mode {
            self.repeat_mode = MacroRepeatMode::Count(n.max(1));
        }
        if self.steps.len() > MAX_MACRO_STEPS {
            self.steps.truncate(MAX_MACRO_STEPS);
        }
        let mut point_budget = MAX_TOTAL_PATH_POINTS;
        for step in &mut self.steps {
            step.sanitize_with_budget(&mut point_budget, 0);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MacroProfileConfig {
    pub active_macro_id: String,
    pub macros: Vec<MacroScript>,
    pub record_delays: bool,
    pub record_mouse_moves: bool,
    #[serde(default)]
    pub record_countdown_secs: u32,
    #[serde(default)]
    pub record_append: bool,
    #[serde(default = "default_true")]
    pub record_as_block: bool,
    #[serde(default)]
    pub record_mode: MacroRecordMode,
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
            record_countdown_secs: 0,
            record_append: true,
            record_as_block: true,
            record_mode: MacroRecordMode::Live,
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
        if self.macros.len() > 200 {
            self.macros.truncate(200);
        }
        self.record_countdown_secs = self.record_countdown_secs.min(10);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_group(id: &str, name: &str, enabled: bool, steps: Vec<MacroStep>) -> MacroStep {
        MacroStep::Group {
            id: id.to_string(),
            name: name.to_string(),
            steps,
            repeat: 2,
            delay_after_ms: 40,
            enabled,
        }
    }

    fn mk_delay(id: &str, ms: u64) -> MacroStep {
        MacroStep::Delay {
            id: id.to_string(),
            ms,
            enabled: true,
        }
    }

    #[test]
    fn nested_groups_preserved_up_to_max_depth_and_muted_deep_dropped() {
        let mut s = mk_group(
            "g0",
            "L0",
            true,
            vec![mk_group(
                "g1",
                "L1",
                true,
                vec![mk_group(
                    "g2",
                    "L2",
                    true,
                    vec![mk_group(
                        "g3",
                        "L3",
                        true,
                        vec![
                            mk_group("g4-muted", "DeepMuted", false, vec![mk_delay("d-drop", 50)]),
                            mk_group("g4-ok", "DeepOk", true, vec![mk_delay("d-keep", 25)]),
                        ],
                    )],
                )],
            )],
        );
        s.sanitize();
        let MacroStep::Group { steps: s1, repeat: r0, .. } = &s else {
            panic!("expected g0");
        };
        assert_eq!(*r0, 2);
        let MacroStep::Group { steps: s2, .. } = &s1[0] else {
            panic!("expected g1");
        };
        let MacroStep::Group { steps: s3, .. } = &s2[0] else {
            panic!("expected g2");
        };
        let MacroStep::Group { steps: s4, .. } = &s3[0] else {
            panic!("expected g3");
        };
        assert_eq!(s4.len(), 1, "muted group beyond MAX_GROUP_DEPTH must be dropped");
        assert!(matches!(s4[0], MacroStep::Delay { ms: 25, .. }));
    }
}
