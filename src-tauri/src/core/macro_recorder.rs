use crate::models::{ClickKind, MacroStep, MouseButtonKind, MousePathPoint};

use super::timing::vk_to_label;
use super::trigger::RawInputEvent;

pub const MAX_RECORDED_RAW_STEPS: usize = 4_000;

pub struct MacroRecorder {
    recording: bool,
    record_delays: bool,
    record_mouse_moves: bool,
    last_event_ms: Option<u64>,
    last_move_ms: Option<u64>,
    next_id: u64,
    steps: Vec<MacroStep>,
    pending_key_down_idx: Option<(usize, u16, u64)>,
    held_keys: Vec<(u16, bool)>,
}

impl Default for MacroRecorder {
    fn default() -> Self {
        Self {
            recording: false,
            record_delays: true,
            record_mouse_moves: false,
            last_event_ms: None,
            last_move_ms: None,
            next_id: 1,
            steps: Vec::new(),
            pending_key_down_idx: None,
            held_keys: Vec::new(),
        }
    }
}

impl MacroRecorder {
    pub fn start(&mut self, record_delays: bool, record_mouse_moves: bool) {
        self.recording = true;
        self.record_delays = record_delays;
        self.record_mouse_moves = record_mouse_moves;
        self.last_event_ms = None;
        self.last_move_ms = None;
        self.pending_key_down_idx = None;
        self.held_keys.clear();
        self.steps.clear();
    }

    pub fn stop(&mut self) -> Vec<MacroStep> {
        self.recording = false;
        self.pending_key_down_idx = None;
        // Auto-close any still-held keys in reverse order so replay never leaves a key stuck down.
        let unclosed: Vec<(u16, bool)> = std::mem::take(&mut self.held_keys);
        for (vk, extended) in unclosed.into_iter().rev() {
            let id = self.alloc_id();
            self.steps.push(MacroStep::KeyUp {
                id,
                vk,
                label: vk_to_label(vk).to_string(),
                extended,
                delay_after_ms: 0,
                enabled: true,
            });
        }
        std::mem::take(&mut self.steps)
    }

    pub fn is_recording(&self) -> bool {
        self.recording
    }

    fn alloc_id(&mut self) -> String {
        let id = format!("rec-{}", self.next_id);
        self.next_id += 1;
        id
    }

    fn push_delay_if_needed(&mut self, now_ms: u64) {
        if !self.record_delays {
            return;
        }
        if let Some(prev) = self.last_event_ms {
            let delta = now_ms.saturating_sub(prev);
            if delta >= 5 {
                let id = self.alloc_id();
                self.steps.push(MacroStep::Delay {
                    id,
                    ms: delta.min(60_000),
                    enabled: true,
                });
            }
        }
    }

    pub fn record(&mut self, event: &RawInputEvent, now_ms: u64, ignore_vk: Option<u16>) {
        if !self.recording || self.steps.len() >= MAX_RECORDED_RAW_STEPS {
            return;
        }

        match event {
            RawInputEvent::KeyDown { vk, extended, .. } => {
                if ignore_vk == Some(*vk) {
                    return;
                }
                self.push_delay_if_needed(now_ms);
                let id = self.alloc_id();
                let idx = self.steps.len();
                self.steps.push(MacroStep::KeyDown {
                    id,
                    vk: *vk,
                    label: vk_to_label(*vk),
                    extended: *extended,
                    delay_after_ms: 0,
                    enabled: true,
                });
                if !self.held_keys.iter().any(|(hvk, _)| *hvk == *vk) {
                    self.held_keys.push((*vk, *extended));
                }
                self.pending_key_down_idx = Some((idx, *vk, now_ms));
                self.last_event_ms = Some(now_ms);
            }
            RawInputEvent::KeyUp { vk, extended } => {
                if ignore_vk == Some(*vk) {
                    return;
                }
                self.held_keys.retain(|(hvk, _)| *hvk != *vk);
                // Merge consecutive KeyDown + KeyUp of the same key into a clean KeyTap.
                if let Some((idx, down_vk, down_ms)) = self.pending_key_down_idx {
                    if down_vk == *vk && idx == self.steps.len().saturating_sub(1) {
                        let dwell = now_ms.saturating_sub(down_ms).clamp(1, 5_000);
                        let id = self.alloc_id();
                        self.steps[idx] = MacroStep::KeyTap {
                            id,
                            vk: *vk,
                            label: vk_to_label(*vk),
                            dwell_ms: dwell,
                            extended: *extended,
                            ctrl: false,
                            alt: false,
                            shift: false,
                            repeat: 1,
                            delay_after_ms: 0,
                            enabled: true,
                        };
                        self.pending_key_down_idx = None;
                        self.last_event_ms = Some(now_ms);
                        return;
                    }
                }
                self.push_delay_if_needed(now_ms);
                let id = self.alloc_id();
                self.steps.push(MacroStep::KeyUp {
                    id,
                    vk: *vk,
                    label: vk_to_label(*vk),
                    extended: *extended,
                    delay_after_ms: 0,
                    enabled: true,
                });
                self.pending_key_down_idx = None;
                self.last_event_ms = Some(now_ms);
            }
            RawInputEvent::MouseDown { button_vk, x, y } => {
                let button = match *button_vk {
                    0x01 => MouseButtonKind::Left,
                    0x02 => MouseButtonKind::Right,
                    0x04 => MouseButtonKind::Middle,
                    _ => return,
                };
                self.push_delay_if_needed(now_ms);
                let id = self.alloc_id();
                self.steps.push(MacroStep::MouseClick {
                    id,
                    button,
                    click_kind: ClickKind::Single,
                    x: Some(*x),
                    y: Some(*y),
                    repeat: 1,
                    delay_after_ms: 0,
                    enabled: true,
                });
                self.pending_key_down_idx = None;
                self.last_event_ms = Some(now_ms);
            }
            RawInputEvent::MouseMove { x, y } => {
                if !self.record_mouse_moves {
                    return;
                }
                if let Some(prev) = self.last_move_ms {
                    if now_ms.saturating_sub(prev) < 20 {
                        return;
                    }
                }
                self.push_delay_if_needed(now_ms);
                let id = self.alloc_id();
                self.steps.push(MacroStep::MouseMove {
                    id,
                    x: *x,
                    y: *y,
                    delay_after_ms: 0,
                    enabled: true,
                });
                self.last_move_ms = Some(now_ms);
                self.last_event_ms = Some(now_ms);
            }
            RawInputEvent::MouseUp { .. } => {}
        }
    }
}

fn mod_flag_for_vk(vk: u16) -> Option<u8> {
    match vk {
        0x11 | 0xA2 | 0xA3 => Some(1), // CTRL
        0x12 | 0xA4 | 0xA5 => Some(2), // ALT
        0x10 | 0xA0 | 0xA1 => Some(4), // SHIFT
        _ => None,
    }
}

/// Cleans up freshly recorded macro steps:
/// 1. Collapses `KeyDown(mod) + [Delay] + KeyTap(key) + [Delay] + KeyUp(mod)` chords into a single `KeyTap` with modifier flags.
/// 2. Folds standalone `Delay` steps into the previous step's `delay_after_ms`.
/// 3. Groups consecutive `MouseMove` steps into a single `MousePath` block preserving exact per-point `dt_ms` and trailing `delay_after_ms`.
pub fn compact_recorded_steps(raw: Vec<MacroStep>) -> Vec<MacroStep> {
    // Pass 1: collapse simple single-modifier chords (allows optional Delay nodes inside).
    let mut chorded: Vec<MacroStep> = Vec::with_capacity(raw.len());
    let mut i = 0usize;
    while i < raw.len() {
        if let MacroStep::KeyDown { vk: mvk, .. } = &raw[i] {
            if let Some(flag) = mod_flag_for_vk(*mvk) {
                // Find matching KeyTap followed by matching KeyUp (skipping optional delays).
                let mut j = i + 1;
                while j < raw.len() && matches!(raw[j], MacroStep::Delay { .. }) {
                    j += 1;
                }
                if j < raw.len() {
                    if let MacroStep::KeyTap { .. } = &raw[j] {
                        let mut k = j + 1;
                        while k < raw.len() && matches!(raw[k], MacroStep::Delay { .. }) {
                            k += 1;
                        }
                        if k < raw.len() {
                            if let MacroStep::KeyUp { vk: uvk, .. } = &raw[k] {
                                if mod_flag_for_vk(*uvk) == Some(flag) {
                                    let mut tap = raw[j].clone();
                                    if let MacroStep::KeyTap {
                                        ctrl, alt, shift, ..
                                    } = &mut tap
                                    {
                                        if flag == 1 {
                                            *ctrl = true;
                                        } else if flag == 2 {
                                            *alt = true;
                                        } else if flag == 4 {
                                            *shift = true;
                                        }
                                    }
                                    chorded.push(tap);
                                    i = k + 1;
                                    continue;
                                }
                            }
                        }
                    }
                }
            }
        }
        chorded.push(raw[i].clone());
        i += 1;
    }

    // Pass 2: fold Delay steps into the preceding action's `delay_after_ms`.
    let mut delayed: Vec<MacroStep> = Vec::with_capacity(chorded.len());
    for step in chorded {
        if let MacroStep::Delay { ms, enabled, .. } = &step {
            if *enabled {
                if let Some(last) = delayed.last_mut() {
                    match last {
                        MacroStep::MouseClick { delay_after_ms, .. }
                        | MacroStep::MouseMove { delay_after_ms, .. }
                        | MacroStep::MousePath { delay_after_ms, .. }
                        | MacroStep::KeyTap { delay_after_ms, .. }
                        | MacroStep::KeyDown { delay_after_ms, .. }
                        | MacroStep::KeyUp { delay_after_ms, .. }
                        | MacroStep::Group { delay_after_ms, .. } => {
                            *delay_after_ms = delay_after_ms.saturating_add(*ms).min(600_000);
                            continue;
                        }
                        MacroStep::Delay { ms: prev_ms, .. } => {
                            *prev_ms = prev_ms.saturating_add(*ms).min(600_000);
                            continue;
                        }
                    }
                }
            }
        }
        delayed.push(step);
    }

    // Pass 3: group runs of 2+ consecutive MouseMove steps into a single MousePath block.
    let mut out: Vec<MacroStep> = Vec::with_capacity(delayed.len());
    let mut m = 0usize;
    while m < delayed.len() {
        if let MacroStep::MouseMove {
            id,
            x,
            y,
            delay_after_ms,
            enabled,
        } = &delayed[m]
        {
            if *enabled {
                let mut end = m + 1;
                while end < delayed.len() {
                    if let MacroStep::MouseMove { enabled: e2, .. } = &delayed[end] {
                        if *e2 {
                            end += 1;
                            continue;
                        }
                    }
                    break;
                }
                if end - m >= 2 {
                    let mut points: Vec<MousePathPoint> = Vec::with_capacity(end - m);
                    points.push(MousePathPoint {
                        x: *x,
                        y: *y,
                        dt_ms: 0,
                    });
                    let mut prev_delay = *delay_after_ms;
                    for item in &delayed[m + 1..end] {
                        if let MacroStep::MouseMove {
                            x: nx,
                            y: ny,
                            delay_after_ms: nd,
                            ..
                        } = item
                        {
                            points.push(MousePathPoint {
                                x: *nx,
                                y: *ny,
                                dt_ms: prev_delay.min(60_000),
                            });
                            prev_delay = *nd;
                        }
                    }
                    points.truncate(5_000);
                    out.push(MacroStep::MousePath {
                        id: id.clone(),
                        points,
                        delay_after_ms: prev_delay,
                        enabled: true,
                    });
                    m = end;
                    continue;
                }
            }
        }
        out.push(delayed[m].clone());
        m += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_consecutive_key_down_and_up_into_key_tap_with_delays() {
        let mut rec = MacroRecorder::default();
        rec.start(true, false);

        rec.record(
            &RawInputEvent::KeyDown {
                vk: 0x45,
                extended: false,
                ctrl: false,
                alt: false,
                shift: false,
            },
            100,
            Some(0x78),
        );
        rec.record(
            &RawInputEvent::KeyUp {
                vk: 0x45,
                extended: false,
            },
            135,
            Some(0x78),
        );
        rec.record(
            &RawInputEvent::MouseDown {
                button_vk: 0x01,
                x: 500,
                y: 300,
            },
            255,
            Some(0x78),
        );
        // Ignore record hotkey itself
        rec.record(
            &RawInputEvent::KeyDown {
                vk: 0x78,
                extended: false,
                ctrl: false,
                alt: false,
                shift: false,
            },
            300,
            Some(0x78),
        );

        let steps = rec.stop();
        assert_eq!(steps.len(), 3);
        match &steps[0] {
            MacroStep::KeyTap { vk, dwell_ms, .. } => {
                assert_eq!(*vk, 0x45);
                assert_eq!(*dwell_ms, 35);
            }
            other => panic!("expected KeyTap, got {:?}", other),
        }
        match &steps[1] {
            MacroStep::Delay { ms, .. } => assert_eq!(*ms, 120),
            other => panic!("expected Delay, got {:?}", other),
        }
        match &steps[2] {
            MacroStep::MouseClick { button, x, y, .. } => {
                assert_eq!(*button, MouseButtonKind::Left);
                assert_eq!((*x, *y), (Some(500), Some(300)));
            }
            other => panic!("expected MouseClick, got {:?}", other),
        }
    }

    #[test]
    fn throttles_mouse_moves_when_enabled() {
        let mut rec = MacroRecorder::default();
        rec.start(false, true);
        rec.record(&RawInputEvent::MouseMove { x: 10, y: 10 }, 100, None);
        rec.record(&RawInputEvent::MouseMove { x: 15, y: 15 }, 105, None); // throttled (<20ms)
        rec.record(&RawInputEvent::MouseMove { x: 50, y: 50 }, 130, None);
        let steps = rec.stop();
        assert_eq!(steps.len(), 2);
    }

    #[test]
    fn preserves_overlapping_key_down_and_key_up() {
        let mut rec = MacroRecorder::default();
        rec.start(false, false);
        rec.record(
            &RawInputEvent::KeyDown {
                vk: 0xA0, // SHIFT
                extended: false,
                ctrl: false,
                alt: false,
                shift: true,
            },
            10,
            None,
        );
        rec.record(
            &RawInputEvent::KeyDown {
                vk: 0x41, // A
                extended: false,
                ctrl: false,
                alt: false,
                shift: true,
            },
            20,
            None,
        );
        rec.record(
            &RawInputEvent::KeyUp {
                vk: 0x41,
                extended: false,
            },
            50,
            None,
        );
        rec.record(
            &RawInputEvent::KeyUp {
                vk: 0xA0,
                extended: false,
            },
            60,
            None,
        );
        let steps = rec.stop();
        assert_eq!(steps.len(), 3);
        assert!(matches!(steps[0], MacroStep::KeyDown { vk: 0xA0, .. }));
        assert!(matches!(steps[1], MacroStep::KeyTap { vk: 0x41, .. }));
        assert!(matches!(steps[2], MacroStep::KeyUp { vk: 0xA0, .. }));

        let compacted = compact_recorded_steps(steps);
        assert_eq!(compacted.len(), 1);
        assert!(matches!(
            compacted[0],
            MacroStep::KeyTap {
                vk: 0x41,
                shift: true,
                ..
            }
        ));
    }

    #[test]
    fn compact_folds_delays_into_previous_step_delay_after() {
        let raw = vec![
            MacroStep::KeyTap {
                id: "1".to_string(),
                vk: 0x45,
                label: "E".to_string(),
                dwell_ms: 25,
                extended: false,
                ctrl: false,
                alt: false,
                shift: false,
                repeat: 1,
                delay_after_ms: 0,
                enabled: true,
            },
            MacroStep::Delay {
                id: "2".to_string(),
                ms: 120,
                enabled: true,
            },
            MacroStep::KeyTap {
                id: "3".to_string(),
                vk: 0x53,
                label: "S".to_string(),
                dwell_ms: 25,
                extended: false,
                ctrl: false,
                alt: false,
                shift: false,
                repeat: 1,
                delay_after_ms: 0,
                enabled: true,
            },
        ];
        let out = compact_recorded_steps(raw);
        assert_eq!(out.len(), 2);
        assert_eq!(out[0].delay_after(), 120);
        assert_eq!(out[1].delay_after(), 0);
    }

    #[test]
    fn compact_groups_consecutive_mouse_moves_into_single_mouse_path() {
        let mv = |id: &str, x: i32, y: i32| MacroStep::MouseMove {
            id: id.to_string(),
            x,
            y,
            delay_after_ms: 0,
            enabled: true,
        };
        let dl = |id: &str, ms: u64| MacroStep::Delay {
            id: id.to_string(),
            ms,
            enabled: true,
        };
        let raw = vec![
            mv("m1", 10, 10),
            dl("d1", 22),
            mv("m2", 30, 40),
            dl("d2", 25),
            mv("m3", 60, 80),
            dl("d3", 30),
            mv("m4", 100, 120),
            dl("d4", 90),
            MacroStep::MouseClick {
                id: "c1".to_string(),
                button: MouseButtonKind::Left,
                click_kind: ClickKind::Single,
                x: Some(100),
                y: Some(120),
                repeat: 1,
                delay_after_ms: 0,
                enabled: true,
            },
        ];
        let out = compact_recorded_steps(raw);
        assert_eq!(out.len(), 2);
        match &out[0] {
            MacroStep::MousePath {
                points,
                delay_after_ms,
                enabled,
                ..
            } => {
                assert!(*enabled);
                assert_eq!(points.len(), 4);
                assert_eq!(points[0], MousePathPoint { x: 10, y: 10, dt_ms: 0 });
                assert_eq!(points[1], MousePathPoint { x: 30, y: 40, dt_ms: 22 });
                assert_eq!(points[2], MousePathPoint { x: 60, y: 80, dt_ms: 25 });
                assert_eq!(points[3], MousePathPoint { x: 100, y: 120, dt_ms: 30 });
                assert_eq!(*delay_after_ms, 90);
            }
            other => panic!("expected MousePath, got {:?}", other),
        }
        assert!(matches!(out[1], MacroStep::MouseClick { .. }));
    }

    #[test]
    fn stop_auto_closes_unreleased_held_keys() {
        let mut rec = MacroRecorder::default();
        rec.start(false, false);
        rec.record(
            &RawInputEvent::KeyDown {
                vk: 0x11,
                extended: false,
                ctrl: true,
                alt: false,
                shift: false,
            },
            100,
            None,
        );
        rec.record(
            &RawInputEvent::KeyDown {
                vk: 0x57,
                extended: false,
                ctrl: true,
                alt: false,
                shift: false,
            },
            120,
            None,
        );
        let steps = rec.stop();
        assert_eq!(steps.len(), 4);
        assert!(matches!(steps[2], MacroStep::KeyUp { vk: 0x57, .. }));
        assert!(matches!(steps[3], MacroStep::KeyUp { vk: 0x11, .. }));
    }

    #[test]
    fn caps_recorded_raw_steps_to_prevent_unbounded_memory_growth() {
        let mut rec = MacroRecorder::default();
        rec.start(false, true);
        for i in 0..(MAX_RECORDED_RAW_STEPS + 500) {
            rec.record(
                &RawInputEvent::MouseMove {
                    x: i as i32,
                    y: i as i32,
                },
                (i as u64) * 25,
                None,
            );
        }
        let steps = rec.stop();
        assert_eq!(steps.len(), MAX_RECORDED_RAW_STEPS);
    }
}
