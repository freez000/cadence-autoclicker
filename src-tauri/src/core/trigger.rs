use std::collections::HashSet;

use crate::models::{CaptureRequest, HotkeyBinding, ModuleKind, TriggerMode};

use super::timing::vk_to_label;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawInputEvent {
    KeyDown {
        vk: u16,
        extended: bool,
        ctrl: bool,
        alt: bool,
        shift: bool,
    },
    KeyUp {
        vk: u16,
        extended: bool,
    },
    MouseDown {
        button_vk: u16,
        x: i32,
        y: i32,
    },
    MouseUp {
        button_vk: u16,
        x: i32,
        y: i32,
    },
    MouseMove {
        x: i32,
        y: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerAction {
    Start(ModuleKind),
    Stop(ModuleKind),
    StopAll,
    StartRecording,
    StopRecording,
    CapturedBinding(HotkeyBinding),
    ClearBinding(String),
    CapturedPoint { x: i32, y: i32 },
    CancelCapture,
    BlockedSelfFocus,
    None,
}

#[derive(Debug, Clone)]
pub struct TriggerBindings {
    pub mouse_hotkey: Option<HotkeyBinding>,
    pub mouse_mode: TriggerMode,
    pub mouse_allow_self_focus: bool,
    pub keyboard_hotkey: Option<HotkeyBinding>,
    pub keyboard_mode: TriggerMode,
    pub macro_play_hotkey: Option<HotkeyBinding>,
    pub macro_record_hotkey: Option<HotkeyBinding>,
    pub macro_mode: TriggerMode,
    pub macro_allow_self_focus: bool,
    pub panic_hotkey: Option<HotkeyBinding>,
}

impl Default for TriggerBindings {
    fn default() -> Self {
        Self {
            mouse_hotkey: Some(HotkeyBinding::key(0x75, "F6")),
            mouse_mode: TriggerMode::Toggle,
            mouse_allow_self_focus: false,
            keyboard_hotkey: Some(HotkeyBinding::key(0x76, "F7")),
            keyboard_mode: TriggerMode::Toggle,
            macro_play_hotkey: Some(HotkeyBinding::key(0x77, "F8")),
            macro_record_hotkey: Some(HotkeyBinding::key(0x78, "F9")),
            macro_mode: TriggerMode::Toggle,
            macro_allow_self_focus: false,
            panic_hotkey: Some(HotkeyBinding::key(0x7B, "F12")),
        }
    }
}

#[derive(Debug, Clone, Default)]
pub struct ModuleRunningFlags {
    pub mouse: bool,
    pub keyboard: bool,
    pub macro_run: bool,
    pub macro_rec: bool,
    pub macro_countdown: bool,
}

pub struct TriggerStateMachine {
    pressed_keys: HashSet<u16>,
    capture: CaptureRequest,
}

impl Default for TriggerStateMachine {
    fn default() -> Self {
        Self {
            pressed_keys: HashSet::new(),
            capture: CaptureRequest::None,
        }
    }
}

impl TriggerStateMachine {
    pub fn set_capture(&mut self, req: CaptureRequest) {
        // Always clear stuck pressed-key state when entering/exiting capture mode.
        self.pressed_keys.clear();
        self.capture = req;
    }

    pub fn capture_mode(&self) -> &CaptureRequest {
        &self.capture
    }

    fn is_modifier_vk(vk: u16) -> bool {
        matches!(vk, 0x10..=0x12 | 0xA0..=0xA5)
    }

    pub fn process_event(
        &mut self,
        event: &RawInputEvent,
        bindings: &TriggerBindings,
        running: &ModuleRunningFlags,
        own_app_focused: bool,
    ) -> TriggerAction {
        match event {
            RawInputEvent::KeyDown {
                vk,
                ctrl,
                alt,
                shift,
                ..
            } => {
                // 1. Capture modes ALWAYS intercept input first, even if a key was stuck.
                match self.capture.clone() {
                    CaptureRequest::Hotkey { slot } => {
                        if *vk == 0x1B {
                            self.capture = CaptureRequest::None;
                            return TriggerAction::CancelCapture;
                        }
                        if *vk == 0x08 && !ctrl && !alt && !shift {
                            self.capture = CaptureRequest::None;
                            return TriggerAction::ClearBinding(slot);
                        }
                        if Self::is_modifier_vk(*vk) {
                            return TriggerAction::None;
                        }
                        self.capture = CaptureRequest::None;
                        return TriggerAction::CapturedBinding(HotkeyBinding {
                            vk: *vk,
                            label: format_binding_label(*vk, *ctrl, *alt, *shift),
                            ctrl: *ctrl,
                            alt: *alt,
                            shift: *shift,
                            is_mouse: false,
                        });
                    }
                    CaptureRequest::TargetKey => {
                        if *vk == 0x1B {
                            self.capture = CaptureRequest::None;
                            return TriggerAction::CancelCapture;
                        }
                        self.capture = CaptureRequest::None;
                        return TriggerAction::CapturedBinding(HotkeyBinding::key(
                            *vk,
                            vk_to_label(*vk),
                        ));
                    }
                    CaptureRequest::PickPoint => {
                        if *vk == 0x1B {
                            self.capture = CaptureRequest::None;
                            return TriggerAction::CancelCapture;
                        }
                        return TriggerAction::None;
                    }
                    CaptureRequest::None => {}
                }

                // 2. Exclusive stop-key lock while recording or counting down:
                // Stop hotkey (or fallback F9 if cleared) stops capture/countdown.
                // Panic hotkey also exits if record_hotkey was cleared.
                if running.macro_rec || running.macro_countdown {
                    let matches_rec = if let Some(ref rec) = bindings.macro_record_hotkey {
                        let no_mods = !rec.ctrl && !rec.alt && !rec.shift;
                        if no_mods {
                            !rec.is_mouse && rec.vk == *vk
                        } else {
                            rec.matches_event(*vk, *ctrl, *alt, *shift, false)
                        }
                    } else {
                        let fallback_f9 = *vk == 0x78;
                        let matches_panic = bindings.panic_hotkey.as_ref().is_some_and(|p| {
                            let no_mods = !p.ctrl && !p.alt && !p.shift;
                            if no_mods {
                                !p.is_mouse && p.vk == *vk
                            } else {
                                p.matches_event(*vk, *ctrl, *alt, *shift, false)
                            }
                        });
                        fallback_f9 || matches_panic
                    };
                    if matches_rec {
                        // Deduplicate OS auto-repeat so holding F9 when starting doesn't stop immediately.
                        if !self.pressed_keys.insert(*vk) {
                            return TriggerAction::None;
                        }
                        return TriggerAction::StopRecording;
                    }
                    return TriggerAction::None;
                }

                // 3. Panic Stop ALWAYS wins when not recording, even if stuck or GUI focused.
                if let Some(ref panic) = bindings.panic_hotkey {
                    let no_mods = !panic.ctrl && !panic.alt && !panic.shift;
                    let matched = if no_mods {
                        !panic.is_mouse && panic.vk == *vk
                    } else {
                        panic.matches_event(*vk, *ctrl, *alt, *shift, false)
                    };
                    if matched {
                        self.pressed_keys.insert(*vk);
                        return TriggerAction::StopAll;
                    }
                }

                // 3. Deduplicate OS key auto-repeat while a key is physically held down.
                if !self.pressed_keys.insert(*vk) {
                    return TriggerAction::None;
                }

                // 4. Macro record hotkey (starts recording; StopRecording is handled above under lock)
                if let Some(ref rec) = bindings.macro_record_hotkey {
                    if rec.matches_event(*vk, *ctrl, *alt, *shift, false) {
                        return TriggerAction::StartRecording;
                    }
                }

                // 5. Module hotkeys
                self.check_module_down(
                    ModuleKind::Mouse,
                    bindings.mouse_hotkey.as_ref(),
                    bindings.mouse_mode,
                    running.mouse,
                    *vk,
                    *ctrl,
                    *alt,
                    *shift,
                    false,
                    own_app_focused && !bindings.mouse_allow_self_focus,
                )
                .or_else(|| {
                    self.check_module_down(
                        ModuleKind::Keyboard,
                        bindings.keyboard_hotkey.as_ref(),
                        bindings.keyboard_mode,
                        running.keyboard,
                        *vk,
                        *ctrl,
                        *alt,
                        *shift,
                        false,
                        own_app_focused,
                    )
                })
                .or_else(|| {
                    self.check_module_down(
                        ModuleKind::Macro,
                        bindings.macro_play_hotkey.as_ref(),
                        bindings.macro_mode,
                        running.macro_run,
                        *vk,
                        *ctrl,
                        *alt,
                        *shift,
                        false,
                        own_app_focused && !bindings.macro_allow_self_focus,
                    )
                })
                .unwrap_or(TriggerAction::None)
            }
            RawInputEvent::KeyUp { vk, .. } => {
                self.pressed_keys.remove(vk);

                if !matches!(self.capture, CaptureRequest::None) {
                    return TriggerAction::None;
                }

                // Release stops any Hold-mode module bound to this VK.
                if bindings.mouse_mode == TriggerMode::Hold && running.mouse {
                    if let Some(ref hk) = bindings.mouse_hotkey {
                        if !hk.is_mouse && hk.vk == *vk {
                            return TriggerAction::Stop(ModuleKind::Mouse);
                        }
                    }
                }
                if bindings.keyboard_mode == TriggerMode::Hold && running.keyboard {
                    if let Some(ref hk) = bindings.keyboard_hotkey {
                        if !hk.is_mouse && hk.vk == *vk {
                            return TriggerAction::Stop(ModuleKind::Keyboard);
                        }
                    }
                }
                if bindings.macro_mode == TriggerMode::Hold && running.macro_run {
                    if let Some(ref hk) = bindings.macro_play_hotkey {
                        if !hk.is_mouse && hk.vk == *vk {
                            return TriggerAction::Stop(ModuleKind::Macro);
                        }
                    }
                }
                TriggerAction::None
            }
            RawInputEvent::MouseDown { button_vk, x, y } => {
                if let CaptureRequest::PickPoint = self.capture {
                    if *button_vk == 0x01 {
                        self.capture = CaptureRequest::None;
                        return TriggerAction::CapturedPoint { x: *x, y: *y };
                    }
                    return TriggerAction::None;
                }
                if let CaptureRequest::Hotkey { ref slot } = self.capture {
                    // Do not bind mouse buttons onto keyboard-only macro steps.
                    if slot.starts_with("macro_step:") {
                        return TriggerAction::None;
                    }
                    // Allow binding side mouse buttons (M4/M5) and middle mouse button.
                    if matches!(*button_vk, 0x04..=0x06) {
                        self.capture = CaptureRequest::None;
                        return TriggerAction::CapturedBinding(HotkeyBinding {
                            vk: *button_vk,
                            label: vk_to_label(*button_vk),
                            ctrl: false,
                            alt: false,
                            shift: false,
                            is_mouse: true,
                        });
                    }
                    return TriggerAction::None;
                }

                // Exclusive stop-key lock while recording or counting down:
                // Only match macro_record_hotkey if it is a mouse binding.
                if running.macro_rec || running.macro_countdown {
                    if let Some(ref rec) = bindings.macro_record_hotkey {
                        if rec.is_mouse && rec.vk == *button_vk {
                            return TriggerAction::StopRecording;
                        }
                    }
                    return TriggerAction::None;
                }

                if !self.pressed_keys.insert(*button_vk | 0x8000) {
                    return TriggerAction::None;
                }

                // Allow mouse-bound macro_record_hotkey to start recording (matching StopRecording).
                if let Some(ref rec) = bindings.macro_record_hotkey {
                    if rec.is_mouse && rec.vk == *button_vk {
                        return TriggerAction::StartRecording;
                    }
                }

                self.check_module_down(
                    ModuleKind::Mouse,
                    bindings.mouse_hotkey.as_ref(),
                    bindings.mouse_mode,
                    running.mouse,
                    *button_vk,
                    false,
                    false,
                    false,
                    true,
                    own_app_focused && !bindings.mouse_allow_self_focus,
                )
                .or_else(|| {
                    self.check_module_down(
                        ModuleKind::Keyboard,
                        bindings.keyboard_hotkey.as_ref(),
                        bindings.keyboard_mode,
                        running.keyboard,
                        *button_vk,
                        false,
                        false,
                        false,
                        true,
                        own_app_focused,
                    )
                })
                .or_else(|| {
                    self.check_module_down(
                        ModuleKind::Macro,
                        bindings.macro_play_hotkey.as_ref(),
                        bindings.macro_mode,
                        running.macro_run,
                        *button_vk,
                        false,
                        false,
                        false,
                        true,
                        own_app_focused && !bindings.macro_allow_self_focus,
                    )
                })
                .unwrap_or(TriggerAction::None)
            }
            RawInputEvent::MouseUp { button_vk, .. } => {
                self.pressed_keys.remove(&(*button_vk | 0x8000));
                if bindings.mouse_mode == TriggerMode::Hold && running.mouse {
                    if let Some(ref hk) = bindings.mouse_hotkey {
                        if hk.is_mouse && hk.vk == *button_vk {
                            return TriggerAction::Stop(ModuleKind::Mouse);
                        }
                    }
                }
                if bindings.keyboard_mode == TriggerMode::Hold && running.keyboard {
                    if let Some(ref hk) = bindings.keyboard_hotkey {
                        if hk.is_mouse && hk.vk == *button_vk {
                            return TriggerAction::Stop(ModuleKind::Keyboard);
                        }
                    }
                }
                if bindings.macro_mode == TriggerMode::Hold && running.macro_run {
                    if let Some(ref hk) = bindings.macro_play_hotkey {
                        if hk.is_mouse && hk.vk == *button_vk {
                            return TriggerAction::Stop(ModuleKind::Macro);
                        }
                    }
                }
                TriggerAction::None
            }
            RawInputEvent::MouseMove { .. } => TriggerAction::None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn check_module_down(
        &self,
        module: ModuleKind,
        binding: Option<&HotkeyBinding>,
        mode: TriggerMode,
        is_running: bool,
        vk: u16,
        ctrl: bool,
        alt: bool,
        shift: bool,
        is_mouse: bool,
        own_app_focused: bool,
    ) -> Option<TriggerAction> {
        let hk = binding?;
        if !hk.matches_event(vk, ctrl, alt, shift, is_mouse) {
            return None;
        }
        match mode {
            TriggerMode::Toggle => {
                if is_running {
                    // Stop ALWAYS wins, even when our own GUI is focused.
                    Some(TriggerAction::Stop(module))
                } else if own_app_focused {
                    Some(TriggerAction::BlockedSelfFocus)
                } else {
                    Some(TriggerAction::Start(module))
                }
            }
            TriggerMode::Hold => {
                if own_app_focused {
                    Some(TriggerAction::BlockedSelfFocus)
                } else if !is_running {
                    Some(TriggerAction::Start(module))
                } else {
                    Some(TriggerAction::None)
                }
            }
        }
    }
}

pub fn format_binding_label(vk: u16, ctrl: bool, alt: bool, shift: bool) -> String {
    let mut parts = Vec::with_capacity(4);
    if ctrl {
        parts.push("CTRL".to_string());
    }
    if alt {
        parts.push("ALT".to_string());
    }
    if shift {
        parts.push("SHIFT".to_string());
    }
    parts.push(vk_to_label(vk));
    parts.join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kd(vk: u16) -> RawInputEvent {
        RawInputEvent::KeyDown {
            vk,
            extended: false,
            ctrl: false,
            alt: false,
            shift: false,
        }
    }

    fn ku(vk: u16) -> RawInputEvent {
        RawInputEvent::KeyUp {
            vk,
            extended: false,
        }
    }

    #[test]
    fn toggle_blocks_start_when_self_focused_but_allows_stop() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();
        let running = ModuleRunningFlags {
            mouse: true,
            ..Default::default()
        };

        assert_eq!(
            sm.process_event(&kd(0x75), &bindings, &idle, true),
            TriggerAction::BlockedSelfFocus
        );
        sm.process_event(&ku(0x75), &bindings, &idle, true);
        assert_eq!(
            sm.process_event(&kd(0x75), &bindings, &running, true),
            TriggerAction::Stop(ModuleKind::Mouse)
        );
    }

    #[test]
    fn hold_mode_starts_on_down_ignores_repeat_and_stops_on_up() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings {
            mouse_mode: TriggerMode::Hold,
            ..Default::default()
        };
        let idle = ModuleRunningFlags::default();
        let running = ModuleRunningFlags {
            mouse: true,
            ..Default::default()
        };

        assert_eq!(
            sm.process_event(&kd(0x75), &bindings, &idle, false),
            TriggerAction::Start(ModuleKind::Mouse)
        );
        // Repeat while held must be ignored.
        assert_eq!(
            sm.process_event(&kd(0x75), &bindings, &running, false),
            TriggerAction::None
        );
        assert_eq!(
            sm.process_event(&ku(0x75), &bindings, &running, false),
            TriggerAction::Stop(ModuleKind::Mouse)
        );
    }

    #[test]
    fn panic_stop_always_wins_even_in_own_gui() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let running = ModuleRunningFlags {
            mouse: true,
            keyboard: true,
            macro_run: true,
            macro_rec: false,
            macro_countdown: false,
        };
        assert_eq!(
            sm.process_event(&kd(0x7B), &bindings, &running, true),
            TriggerAction::StopAll
        );
    }

    #[test]
    fn capture_mode_handles_combo_cancel_and_clear() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();

        sm.set_capture(CaptureRequest::Hotkey {
            slot: "mouse".to_string(),
        });
        assert_eq!(
            sm.process_event(&kd(0x1B), &bindings, &idle, true),
            TriggerAction::CancelCapture
        );
        sm.process_event(&ku(0x1B), &bindings, &idle, true);

        sm.set_capture(CaptureRequest::Hotkey {
            slot: "mouse".to_string(),
        });
        assert_eq!(
            sm.process_event(&kd(0x08), &bindings, &idle, true),
            TriggerAction::ClearBinding("mouse".to_string())
        );
        sm.process_event(&ku(0x08), &bindings, &idle, true);

        sm.set_capture(CaptureRequest::Hotkey {
            slot: "mouse".to_string(),
        });
        let action = sm.process_event(
            &RawInputEvent::KeyDown {
                vk: 0x47,
                extended: false,
                ctrl: true,
                alt: false,
                shift: true,
            },
            &bindings,
            &idle,
            true,
        );
        assert_eq!(
            action,
            TriggerAction::CapturedBinding(HotkeyBinding {
                vk: 0x47,
                label: "CTRL + SHIFT + G".to_string(),
                ctrl: true,
                alt: false,
                shift: true,
                is_mouse: false,
            })
        );
    }

    #[test]
    fn pick_point_captures_left_click_coordinates() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();

        sm.set_capture(CaptureRequest::PickPoint);
        let action = sm.process_event(
            &RawInputEvent::MouseDown {
                button_vk: 0x01,
                x: 960,
                y: 540,
            },
            &bindings,
            &idle,
            false,
        );
        assert_eq!(action, TriggerAction::CapturedPoint { x: 960, y: 540 });
        assert_eq!(*sm.capture_mode(), CaptureRequest::None);
    }

    #[test]
    fn capture_supports_side_mouse_button_m4() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();

        sm.set_capture(CaptureRequest::Hotkey {
            slot: "mouse".to_string(),
        });
        let action = sm.process_event(
            &RawInputEvent::MouseDown {
                button_vk: 0x05,
                x: 0,
                y: 0,
            },
            &bindings,
            &idle,
            true,
        );
        assert_eq!(
            action,
            TriggerAction::CapturedBinding(HotkeyBinding {
                vk: 0x05,
                label: "M4".to_string(),
                ctrl: false,
                alt: false,
                shift: false,
                is_mouse: true,
            })
        );
    }

    #[test]
    fn mouse_hold_mode_stops_on_release() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings {
            mouse_hotkey: Some(HotkeyBinding {
                vk: 0x06,
                label: "M5".to_string(),
                ctrl: false,
                alt: false,
                shift: false,
                is_mouse: true,
            }),
            mouse_mode: TriggerMode::Hold,
            ..Default::default()
        };
        let idle = ModuleRunningFlags::default();
        let running = ModuleRunningFlags {
            mouse: true,
            ..Default::default()
        };
        assert_eq!(
            sm.process_event(
                &RawInputEvent::MouseDown {
                    button_vk: 0x06,
                    x: 10,
                    y: 20
                },
                &bindings,
                &idle,
                false
            ),
            TriggerAction::Start(ModuleKind::Mouse)
        );
        assert_eq!(
            sm.process_event(
                &RawInputEvent::MouseUp {
                    button_vk: 0x06,
                    x: 10,
                    y: 20
                },
                &bindings,
                &running,
                false
            ),
            TriggerAction::Stop(ModuleKind::Mouse)
        );
    }

    #[test]
    fn capture_works_even_if_key_was_stuck_in_pressed_keys() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();

        // Simulate missed KeyUp on VK 'G' (0x47)
        sm.process_event(&kd(0x47), &bindings, &idle, true);
        // Entering capture must clear stuck state and accept 'G' immediately.
        sm.set_capture(CaptureRequest::TargetKey);
        assert_eq!(
            sm.process_event(&kd(0x47), &bindings, &idle, true),
            TriggerAction::CapturedBinding(HotkeyBinding::key(0x47, "G"))
        );
    }

    #[test]
    fn panic_stop_fires_with_extra_modifiers_and_even_if_stuck() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let running = ModuleRunningFlags {
            keyboard: true,
            ..Default::default()
        };

        // Simulate F12 pressed previously with no KeyUp
        sm.process_event(&kd(0x7B), &bindings, &running, false);
        // Pressing Ctrl+F12 while running must still trigger StopAll immediately.
        let action = sm.process_event(
            &RawInputEvent::KeyDown {
                vk: 0x7B,
                extended: false,
                ctrl: true,
                alt: false,
                shift: false,
            },
            &bindings,
            &running,
            true,
        );
        assert_eq!(action, TriggerAction::StopAll);
    }

    #[test]
    fn mouse_allow_self_focus_permits_background_start_only_for_mouse() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings {
            mouse_allow_self_focus: true,
            ..Default::default()
        };
        let idle = ModuleRunningFlags::default();
        assert_eq!(
            sm.process_event(&kd(0x75), &bindings, &idle, true),
            TriggerAction::Start(ModuleKind::Mouse)
        );
        assert_eq!(
            sm.process_event(&kd(0x76), &bindings, &idle, true),
            TriggerAction::BlockedSelfFocus
        );
    }

    #[test]
    fn recording_locks_out_all_hotkeys_except_record_stop_key() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let rec = ModuleRunningFlags {
            macro_rec: true,
            ..Default::default()
        };

        for vk in [0x75u16, 0x76, 0x77, 0x7B, 0x1B, 0x45] {
            assert_eq!(
                sm.process_event(&kd(vk), &bindings, &rec, false),
                TriggerAction::None,
                "vk 0x{:02X} must not stop recording",
                vk
            );
            sm.process_event(&ku(vk), &bindings, &rec, false);
        }

        assert_eq!(
            sm.process_event(&kd(0x78), &bindings, &rec, false),
            TriggerAction::StopRecording
        );
    }

    #[test]
    fn f9_during_countdown_stops_instead_of_restarting() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let countdown_on = ModuleRunningFlags {
            macro_countdown: true,
            ..Default::default()
        };
        assert_eq!(
            sm.process_event(&kd(0x78), &bindings, &countdown_on, true),
            TriggerAction::StopRecording
        );
    }

    #[test]
    fn fallback_f9_and_panic_stop_work_when_record_hotkey_is_none() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings {
            macro_record_hotkey: None,
            ..Default::default()
        };
        let rec_on = ModuleRunningFlags {
            macro_rec: true,
            ..Default::default()
        };
        assert_eq!(
            sm.process_event(&kd(0x78), &bindings, &rec_on, false),
            TriggerAction::StopRecording
        );
        sm.process_event(&ku(0x78), &bindings, &rec_on, false);
        assert_eq!(
            sm.process_event(&kd(0x7B), &bindings, &rec_on, false),
            TriggerAction::StopRecording
        );
    }

    #[test]
    fn held_f9_auto_repeat_does_not_immediately_stop() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();
        let rec_on = ModuleRunningFlags {
            macro_rec: true,
            ..Default::default()
        };
        assert_eq!(
            sm.process_event(&kd(0x78), &bindings, &idle, false),
            TriggerAction::StartRecording
        );
        // OS auto-repeat while F9 is still physically held down must NOT stop recording.
        assert_eq!(
            sm.process_event(&kd(0x78), &bindings, &rec_on, false),
            TriggerAction::None
        );
        // After releasing and pressing F9 again, it stops cleanly.
        sm.process_event(&ku(0x78), &bindings, &rec_on, false);
        assert_eq!(
            sm.process_event(&kd(0x78), &bindings, &rec_on, false),
            TriggerAction::StopRecording
        );
    }

    #[test]
    fn macro_step_capture_ignores_mouse_buttons_without_exiting_capture() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings::default();
        let idle = ModuleRunningFlags::default();

        sm.set_capture(CaptureRequest::Hotkey {
            slot: "macro_step:s1".to_string(),
        });
        assert_eq!(
            sm.process_event(
                &RawInputEvent::MouseDown {
                    button_vk: 0x05,
                    x: 10,
                    y: 20,
                },
                &bindings,
                &idle,
                true
            ),
            TriggerAction::None
        );
        assert_eq!(
            *sm.capture_mode(),
            CaptureRequest::Hotkey {
                slot: "macro_step:s1".to_string(),
            }
        );
    }

    #[test]
    fn mouse_bound_record_hotkey_starts_recording() {
        let mut sm = TriggerStateMachine::default();
        let bindings = TriggerBindings {
            macro_record_hotkey: Some(HotkeyBinding {
                vk: 0x05,
                label: "M4".to_string(),
                ctrl: false,
                alt: false,
                shift: false,
                is_mouse: true,
            }),
            ..Default::default()
        };
        let idle = ModuleRunningFlags::default();
        assert_eq!(
            sm.process_event(
                &RawInputEvent::MouseDown {
                    button_vk: 0x05,
                    x: 100,
                    y: 100,
                },
                &bindings,
                &idle,
                false
            ),
            TriggerAction::StartRecording
        );
    }
}
