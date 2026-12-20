use crate::models::{
    ClickKind, GuardStatus, KeyPressMode, KeyboardConfig, MacroStep, MouseButtonKind, MouseConfig,
    PositionMode, TargetWindowConfig,
};

use super::safety::{OwnAppContext, SafetyPolicy};
use super::timing::is_extended_vk;
use super::traits::{InputError, InputInjector, WindowInspector};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TickOutcome {
    Executed,
    GuardBlocked(GuardStatus),
}

pub fn execute_mouse_tick(
    cfg: &MouseConfig,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: impl FnOnce(u64),
) -> TickOutcome {
    let fg = inspector.foreground_window();
    let (cursor_win, fixed_win) = match cfg.position_mode {
        PositionMode::FollowCursor => {
            let cw = inspector
                .cursor_position()
                .and_then(|(x, y)| inspector.window_at_point(x, y));
            (cw, None)
        }
        PositionMode::Fixed { x, y } => {
            let fw = inspector.window_at_point(x, y);
            (None, fw)
        }
    };

    if let Err(reason) = SafetyPolicy::check_mouse_action(
        fg.as_ref(),
        cursor_win.as_ref(),
        fixed_point_ref(fixed_win.as_ref()),
        target,
        own,
    ) {
        return TickOutcome::GuardBlocked(reason);
    }

    if let PositionMode::Fixed { x, y } = cfg.position_mode {
        if let Err(e) = injector.send_mouse_move(x, y) {
            return map_input_err(e);
        }
    }

    let res = match cfg.click_kind {
        ClickKind::Single => injector.send_mouse_click(cfg.button),
        ClickKind::Double => injector.send_mouse_click(cfg.button).and_then(|_| {
            // Keep a realistic 25 ms gap so games/apps do not coalesce double clicks into one.
            sleep_ms(25);
            injector.send_mouse_click(cfg.button)
        }),
        ClickKind::Hold => injector.send_mouse_down(cfg.button),
    };

    match res {
        Ok(()) => TickOutcome::Executed,
        Err(e) => map_input_err(e),
    }
}

pub fn execute_keyboard_tick(
    cfg: &KeyboardConfig,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: impl FnOnce(u64),
) -> TickOutcome {
    let fg = inspector.foreground_window();
    if let Err(reason) = SafetyPolicy::check_keyboard_action(fg.as_ref(), target, own) {
        return TickOutcome::GuardBlocked(reason);
    }

    let extended = is_extended_vk(cfg.target_vk);
    let res = match cfg.press_mode {
        KeyPressMode::Tap => {
            let down = injector.send_key_down(cfg.target_vk, extended);
            if down.is_ok() {
                sleep_ms(cfg.dwell_ms.clamp(1, 5_000));
                injector.send_key_up(cfg.target_vk, extended)
            } else {
                down
            }
        }
        KeyPressMode::Hold => injector.send_key_down(cfg.target_vk, extended),
    };

    match res {
        Ok(()) => TickOutcome::Executed,
        Err(e) => map_input_err(e),
    }
}

pub fn execute_macro_step(
    step: &MacroStep,
    speed_multiplier: f64,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: impl FnOnce(u64),
) -> TickOutcome {
    let speed = if speed_multiplier.is_finite() && speed_multiplier > 0.0 {
        speed_multiplier.clamp(0.1, 10.0)
    } else {
        1.0
    };

    match step {
        MacroStep::Delay { ms, .. } => {
            let scaled = ((*ms as f64) / speed).round().max(1.0) as u64;
            sleep_ms(scaled);
            TickOutcome::Executed
        }
        MacroStep::MouseMove { x, y, .. } => {
            let fg = inspector.foreground_window();
            let fw = inspector.window_at_point(*x, *y);
            if let Err(reason) =
                SafetyPolicy::check_mouse_action(fg.as_ref(), None, fw.as_ref(), target, own)
            {
                return TickOutcome::GuardBlocked(reason);
            }
            match injector.send_mouse_move(*x, *y) {
                Ok(()) => TickOutcome::Executed,
                Err(e) => map_input_err(e),
            }
        }
        MacroStep::MouseClick {
            button,
            click_kind,
            x,
            y,
            ..
        } => {
            let fg = inspector.foreground_window();
            let (cw, fw) = match (x, y) {
                (Some(px), Some(py)) => (None, inspector.window_at_point(*px, *py)),
                _ => (
                    inspector
                        .cursor_position()
                        .and_then(|(cx, cy)| inspector.window_at_point(cx, cy)),
                    None,
                ),
            };
            if let Err(reason) =
                SafetyPolicy::check_mouse_action(fg.as_ref(), cw.as_ref(), fw.as_ref(), target, own)
            {
                return TickOutcome::GuardBlocked(reason);
            }
            if let (Some(px), Some(py)) = (x, y) {
                if let Err(e) = injector.send_mouse_move(*px, *py) {
                    return map_input_err(e);
                }
            }
            let res = send_click(injector, *button, *click_kind);
            match res {
                Ok(()) => TickOutcome::Executed,
                Err(e) => map_input_err(e),
            }
        }
        MacroStep::KeyTap {
            vk,
            dwell_ms,
            extended,
            ..
        } => {
            let fg = inspector.foreground_window();
            if let Err(reason) = SafetyPolicy::check_keyboard_action(fg.as_ref(), target, own) {
                return TickOutcome::GuardBlocked(reason);
            }
            if let Err(e) = injector.send_key_down(*vk, *extended) {
                return map_input_err(e);
            }
            let scaled = ((*dwell_ms as f64) / speed).round().max(1.0) as u64;
            sleep_ms(scaled);
            match injector.send_key_up(*vk, *extended) {
                Ok(()) => TickOutcome::Executed,
                Err(e) => map_input_err(e),
            }
        }
        MacroStep::KeyDown { vk, extended, .. } => {
            let fg = inspector.foreground_window();
            if let Err(reason) = SafetyPolicy::check_keyboard_action(fg.as_ref(), target, own) {
                return TickOutcome::GuardBlocked(reason);
            }
            match injector.send_key_down(*vk, *extended) {
                Ok(()) => TickOutcome::Executed,
                Err(e) => map_input_err(e),
            }
        }
        MacroStep::KeyUp { vk, extended, .. } => match injector.send_key_up(*vk, *extended) {
            Ok(()) => TickOutcome::Executed,
            Err(e) => map_input_err(e),
        },
    }
}

fn send_click(
    injector: &dyn InputInjector,
    button: MouseButtonKind,
    click_kind: ClickKind,
) -> Result<(), InputError> {
    match click_kind {
        ClickKind::Single => injector.send_mouse_click(button),
        ClickKind::Double => injector
            .send_mouse_click(button)
            .and_then(|_| injector.send_mouse_click(button)),
        ClickKind::Hold => injector.send_mouse_down(button),
    }
}

fn map_input_err(err: InputError) -> TickOutcome {
    match err {
        InputError::UipiBlocked | InputError::Failed => {
            TickOutcome::GuardBlocked(GuardStatus::BlockedUipi)
        }
    }
}

fn fixed_point_ref<T>(opt: Option<&T>) -> Option<&T> {
    opt
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;
    use crate::core::traits::WindowInfo;
    use crate::models::WindowEntry;

    #[derive(Default)]
    struct MockInjector {
        events: Mutex<Vec<String>>,
        fail_uipi: bool,
    }

    impl InputInjector for MockInjector {
        fn send_mouse_click(&self, button: MouseButtonKind) -> Result<(), InputError> {
            if self.fail_uipi {
                return Err(InputError::UipiBlocked);
            }
            self.events.lock().unwrap().push(format!("click:{:?}", button));
            Ok(())
        }
        fn send_mouse_down(&self, button: MouseButtonKind) -> Result<(), InputError> {
            self.events.lock().unwrap().push(format!("mdown:{:?}", button));
            Ok(())
        }
        fn send_mouse_up(&self, button: MouseButtonKind) -> Result<(), InputError> {
            self.events.lock().unwrap().push(format!("mup:{:?}", button));
            Ok(())
        }
        fn send_mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
            self.events.lock().unwrap().push(format!("move:{},{}", x, y));
            Ok(())
        }
        fn send_key_down(&self, vk: u16, _extended: bool) -> Result<(), InputError> {
            self.events.lock().unwrap().push(format!("kdown:{}", vk));
            Ok(())
        }
        fn send_key_up(&self, vk: u16, _extended: bool) -> Result<(), InputError> {
            self.events.lock().unwrap().push(format!("kup:{}", vk));
            Ok(())
        }
    }

    struct MockInspector {
        fg: Option<WindowInfo>,
        at_point: Option<WindowInfo>,
    }

    impl WindowInspector for MockInspector {
        fn foreground_window(&self) -> Option<WindowInfo> {
            self.fg.clone()
        }
        fn window_at_point(&self, _x: i32, _y: i32) -> Option<WindowInfo> {
            self.at_point.clone()
        }
        fn cursor_position(&self) -> Option<(i32, i32)> {
            Some((100, 100))
        }
        fn list_windows(&self) -> Vec<WindowEntry> {
            Vec::new()
        }
        fn is_window_minimized(&self, _hwnd: isize) -> bool {
            false
        }
    }

    #[test]
    fn mouse_fixed_double_click_moves_then_clicks_twice() {
        let game = WindowInfo {
            root_hwnd: 500,
            root_pid: 900,
            title: "Game".to_string(),
            process_name: "game.exe".to_string(),
            is_minimized: false,
        };
        let inj = MockInjector::default();
        let insp = MockInspector {
            fg: Some(game.clone()),
            at_point: Some(game),
        };
        let own = OwnAppContext {
            own_pid: 1,
            own_hwnds: vec![10],
            own_window_map: std::collections::HashMap::new(),
        };
        let cfg = MouseConfig {
            button: MouseButtonKind::Right,
            click_kind: ClickKind::Double,
            position_mode: PositionMode::Fixed { x: 640, y: 360 },
            ..Default::default()
        };

        let mut slept = 0u64;
        let out = execute_mouse_tick(
            &cfg,
            &TargetWindowConfig::default(),
            &own,
            &inj,
            &insp,
            |ms| slept = ms,
        );
        assert_eq!(out, TickOutcome::Executed);
        assert_eq!(slept, 25);
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec!["move:640,360", "click:Right", "click:Right"]
        );
    }

    #[test]
    fn mouse_tick_blocks_when_uipi_fails() {
        let game = WindowInfo {
            root_hwnd: 500,
            root_pid: 900,
            title: "AdminApp".to_string(),
            process_name: "admin.exe".to_string(),
            is_minimized: false,
        };
        let inj = MockInjector {
            fail_uipi: true,
            ..Default::default()
        };
        let insp = MockInspector {
            fg: Some(game.clone()),
            at_point: Some(game),
        };
        let own = OwnAppContext {
            own_pid: 1,
            own_hwnds: vec![10],
            own_window_map: std::collections::HashMap::new(),
        };
        let out = execute_mouse_tick(
            &MouseConfig::default(),
            &TargetWindowConfig::default(),
            &own,
            &inj,
            &insp,
            |_| {},
        );
        assert_eq!(out, TickOutcome::GuardBlocked(GuardStatus::BlockedUipi));
    }

    #[test]
    fn keyboard_tap_and_macro_delay_scale_by_speed() {
        let game = WindowInfo {
            root_hwnd: 500,
            root_pid: 900,
            title: "Game".to_string(),
            process_name: "game.exe".to_string(),
            is_minimized: false,
        };
        let inj = MockInjector::default();
        let insp = MockInspector {
            fg: Some(game.clone()),
            at_point: Some(game),
        };
        let own = OwnAppContext {
            own_pid: 1,
            own_hwnds: vec![10],
            own_window_map: std::collections::HashMap::new(),
        };
        let mut slept = 0u64;
        let out = execute_keyboard_tick(
            &KeyboardConfig::default(),
            &TargetWindowConfig::default(),
            &own,
            &inj,
            &insp,
            |ms| slept = ms,
        );
        assert_eq!(out, TickOutcome::Executed);
        assert_eq!(slept, 25);
        assert_eq!(*inj.events.lock().unwrap(), vec!["kdown:69", "kup:69"]);

        let mut macro_slept = 0u64;
        let delay = MacroStep::Delay {
            id: "d1".to_string(),
            ms: 200,
        };
        execute_macro_step(
            &delay,
            2.0,
            &TargetWindowConfig::default(),
            &own,
            &inj,
            &insp,
            |ms| macro_slept = ms,
        );
        assert_eq!(macro_slept, 100);
    }
}
