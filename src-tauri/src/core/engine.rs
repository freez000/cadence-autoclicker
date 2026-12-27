use crate::models::{
    ClickKind, FixedClickMode, GuardStatus, KeyPressMode, KeyboardConfig, MacroReplayTarget,
    MacroStep, MouseButtonKind, MouseConfig, PositionMode, TargetWindowConfig, MAX_GROUP_DEPTH,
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
    if let PositionMode::Fixed { x, y } = cfg.position_mode {
        match cfg.fixed_click_mode {
            FixedClickMode::Background => {
                let target_root = if target.enabled { target.hwnd } else { None };
                let dest = target_root
                    .and_then(|h| inspector.window_info(h))
                    .or_else(|| inspector.window_at_point(x, y));
                if let Err(reason) =
                    SafetyPolicy::check_background_mouse_action(dest.as_ref(), target, own)
                {
                    return TickOutcome::GuardBlocked(reason);
                }
                let res = match cfg.click_kind {
                    ClickKind::Single => {
                        injector.post_background_mouse_click(target_root, x, y, cfg.button, false)
                    }
                    ClickKind::Double => {
                        injector.post_background_mouse_click(target_root, x, y, cfg.button, true)
                    }
                    ClickKind::Hold => injector
                        .post_background_mouse_down(target_root, x, y, cfg.button)
                        .map(|_| ()),
                };
                return match res {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                };
            }
            FixedClickMode::SnapReturn if cfg.click_kind != ClickKind::Hold => {
                let fg = inspector.foreground_window();
                let fw = inspector.window_at_point(x, y);
                if let Err(reason) =
                    SafetyPolicy::check_mouse_action(fg.as_ref(), None, fw.as_ref(), target, own)
                {
                    return TickOutcome::GuardBlocked(reason);
                }
                let res = injector.send_mouse_click_and_restore(
                    x,
                    y,
                    cfg.button,
                    cfg.click_kind == ClickKind::Double,
                );
                return match res {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                };
            }
            FixedClickMode::Standard | FixedClickMode::SnapReturn => {
                // Standard mode, or SnapReturn in Hold mode (never restore cursor mid-Hold).
            }
        }
    }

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

#[derive(Debug, Clone, Copy, Default)]
pub struct MacroExecContext {
    pub replay_target: MacroReplayTarget,
    pub captured_hwnd: Option<isize>,
}

pub fn execute_macro_step(
    step: &MacroStep,
    speed_multiplier: f64,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: impl FnMut(u64),
) -> TickOutcome {
    execute_macro_step_with_ctx(
        step,
        speed_multiplier,
        MacroExecContext::default(),
        target,
        own,
        injector,
        inspector,
        sleep_ms,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_macro_step_with_ctx(
    step: &MacroStep,
    speed_multiplier: f64,
    ctx: MacroExecContext,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: impl FnMut(u64),
) -> TickOutcome {
    execute_macro_step_with_stop(
        step,
        speed_multiplier,
        ctx,
        target,
        own,
        injector,
        inspector,
        sleep_ms,
        || false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_macro_step_with_stop(
    step: &MacroStep,
    speed_multiplier: f64,
    ctx: MacroExecContext,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: impl FnMut(u64),
    should_stop: impl FnMut() -> bool,
) -> TickOutcome {
    execute_macro_step_with_pulse(
        step,
        speed_multiplier,
        ctx,
        target,
        own,
        injector,
        inspector,
        sleep_ms,
        should_stop,
        |_| {},
    )
}

#[allow(clippy::too_many_arguments)]
pub fn execute_macro_step_with_pulse(
    step: &MacroStep,
    speed_multiplier: f64,
    ctx: MacroExecContext,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    mut sleep_ms: impl FnMut(u64),
    mut should_stop: impl FnMut() -> bool,
    mut on_pulse: impl FnMut(&MacroStep),
) -> TickOutcome {
    execute_macro_step_inner(
        step,
        speed_multiplier,
        ctx,
        target,
        own,
        injector,
        inspector,
        &mut sleep_ms,
        &mut should_stop,
        &mut on_pulse,
        0,
    )
}

#[allow(clippy::too_many_arguments)]
fn execute_macro_step_inner(
    step: &MacroStep,
    speed_multiplier: f64,
    ctx: MacroExecContext,
    target: &TargetWindowConfig,
    own: &OwnAppContext,
    injector: &dyn InputInjector,
    inspector: &dyn WindowInspector,
    sleep_ms: &mut impl FnMut(u64),
    should_stop: &mut impl FnMut() -> bool,
    on_pulse: &mut impl FnMut(&MacroStep),
    depth: usize,
) -> TickOutcome {
    if !step.is_enabled() {
        return TickOutcome::Executed;
    }

    let speed = if speed_multiplier.is_finite() && speed_multiplier > 0.0 {
        speed_multiplier.clamp(0.1, 10.0)
    } else {
        1.0
    };

    let scale = |ms: u64| -> u64 { ((ms as f64) / speed).round().max(1.0) as u64 };
    let wants_bg = ctx.replay_target == MacroReplayTarget::BackgroundWindow;
    let bg_hwnd = if wants_bg {
        ctx.captured_hwnd
            .or(if target.enabled { target.hwnd } else { None })
    } else {
        None
    };
    // If BackgroundWindow mode has no target window ("All windows" and no captured HWND),
    // fall back cleanly to Direct input so Play still executes instead of spinning forever.
    let is_bg = wants_bg && bg_hwnd.is_some();

    let outcome = match step {
        MacroStep::Delay { ms, .. } => {
            sleep_ms(scale(*ms));
            TickOutcome::Executed
        }
        MacroStep::MouseMove { x, y, .. } => {
            if is_bg {
                // Do not move physical cursor in BackgroundWindow mode, but still run delay_after().
                TickOutcome::Executed
            } else {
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
        }
        MacroStep::MousePath { points, .. } => {
            if is_bg {
                // Do not move physical cursor in BackgroundWindow mode, but still run delay_after().
                TickOutcome::Executed
            } else {
                for pt in points {
                    if should_stop() {
                        return TickOutcome::Executed;
                    }
                    if pt.dt_ms > 0 {
                        sleep_ms(scale(pt.dt_ms));
                        if should_stop() {
                            return TickOutcome::Executed;
                        }
                    }
                    let fg = inspector.foreground_window();
                    let fw = inspector.window_at_point(pt.x, pt.y);
                    if let Err(reason) =
                        SafetyPolicy::check_mouse_action(fg.as_ref(), None, fw.as_ref(), target, own)
                    {
                        return TickOutcome::GuardBlocked(reason);
                    }
                    if let Err(e) = injector.send_mouse_move(pt.x, pt.y) {
                        return map_input_err(e);
                    }
                }
                TickOutcome::Executed
            }
        }
        MacroStep::MouseClick {
            button,
            click_kind,
            x,
            y,
            repeat,
            ..
        } => {
            if is_bg {
                let (px, py) = match (x, y) {
                    (Some(px), Some(py)) => (*px, *py),
                    _ => match inspector.cursor_position() {
                        Some(pt) => pt,
                        None => return TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost),
                    },
                };
                let dest = bg_hwnd
                    .and_then(|h| inspector.window_info(h))
                    .or_else(|| inspector.window_at_point(px, py));
                if let Some(ref d) = dest {
                    if d.is_minimized {
                        return TickOutcome::GuardBlocked(GuardStatus::TargetWindowMinimized);
                    }
                }
                if let Err(reason) = SafetyPolicy::check_background_mouse_action(
                    dest.as_ref(),
                    &TargetWindowConfig::default(),
                    own,
                ) {
                    return TickOutcome::GuardBlocked(reason);
                }
                let reps = if *click_kind == ClickKind::Hold {
                    1
                } else {
                    (*repeat).clamp(1, 999)
                };
                let mut last = Ok(());
                for r in 0..reps {
                    if should_stop() {
                        break;
                    }
                    last = if *click_kind == ClickKind::Hold {
                        injector
                            .post_background_mouse_down(bg_hwnd, px, py, *button)
                            .map(|_| ())
                    } else {
                        injector.post_background_mouse_click(
                            bg_hwnd,
                            px,
                            py,
                            *button,
                            *click_kind == ClickKind::Double,
                        )
                    };
                    if last.is_err() {
                        break;
                    }
                    on_pulse(step);
                    if r + 1 < reps && !should_stop() {
                        sleep_ms(scale(35));
                    }
                }
                match last {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                }
            } else {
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
                if let Err(reason) = SafetyPolicy::check_mouse_action(
                    fg.as_ref(),
                    cw.as_ref(),
                    fw.as_ref(),
                    target,
                    own,
                ) {
                    return TickOutcome::GuardBlocked(reason);
                }
                if let (Some(px), Some(py)) = (x, y) {
                    if let Err(e) = injector.send_mouse_move(*px, *py) {
                        return map_input_err(e);
                    }
                }
                let reps = if *click_kind == ClickKind::Hold {
                    1
                } else {
                    (*repeat).clamp(1, 999)
                };
                let mut last = Ok(());
                for r in 0..reps {
                    if should_stop() {
                        break;
                    }
                    last = send_click(injector, *button, *click_kind, sleep_ms);
                    if last.is_err() {
                        break;
                    }
                    on_pulse(step);
                    if r + 1 < reps && !should_stop() {
                        sleep_ms(scale(35));
                    }
                }
                match last {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                }
            }
        }
        MacroStep::KeyTap {
            vk,
            dwell_ms,
            extended,
            ctrl,
            alt,
            shift,
            repeat,
            ..
        } => {
            let ext = *extended || is_extended_vk(*vk);
            let effective_dwell = scale(*dwell_ms).max((*dwell_ms).min(12));
            if is_bg {
                let Some(hwnd) = bg_hwnd else {
                    return TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost);
                };
                let dest = inspector.window_info(hwnd);
                if let Some(ref d) = dest {
                    if d.is_minimized {
                        return TickOutcome::GuardBlocked(GuardStatus::TargetWindowMinimized);
                    }
                }
                if let Err(reason) = SafetyPolicy::check_background_mouse_action(
                    dest.as_ref(),
                    &TargetWindowConfig::default(),
                    own,
                ) {
                    return TickOutcome::GuardBlocked(reason);
                }
                let reps = (*repeat).clamp(1, 999);
                let mut mods_down: Vec<u16> = Vec::with_capacity(3);
                if *ctrl {
                    if let Err(e) = injector.post_background_key_down(hwnd, 0x11, false) {
                        return map_input_err(e);
                    }
                    mods_down.push(0x11);
                }
                if *alt {
                    if let Err(e) = injector.post_background_key_down(hwnd, 0x12, false) {
                        for m in mods_down.iter().rev() {
                            let _ = injector.post_background_key_up(hwnd, *m, false);
                        }
                        return map_input_err(e);
                    }
                    mods_down.push(0x12);
                }
                if *shift {
                    if let Err(e) = injector.post_background_key_down(hwnd, 0x10, false) {
                        for m in mods_down.iter().rev() {
                            let _ = injector.post_background_key_up(hwnd, *m, false);
                        }
                        return map_input_err(e);
                    }
                    mods_down.push(0x10);
                }
                let mut res = Ok(());
                for r in 0..reps {
                    if should_stop() {
                        break;
                    }
                    if let Err(e) = injector.post_background_key_down(hwnd, *vk, ext) {
                        res = Err(e);
                        break;
                    }
                    on_pulse(step);
                    sleep_ms(effective_dwell);
                    if let Err(e) = injector.post_background_key_up(hwnd, *vk, ext) {
                        res = Err(e);
                        break;
                    }
                    if r + 1 < reps && !should_stop() {
                        sleep_ms(scale(35));
                    }
                }
                for m in mods_down.iter().rev() {
                    let _ = injector.post_background_key_up(hwnd, *m, false);
                }
                match res {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                }
            } else {
                let fg = inspector.foreground_window();
                if let Err(reason) = SafetyPolicy::check_keyboard_action(fg.as_ref(), target, own) {
                    return TickOutcome::GuardBlocked(reason);
                }
                let reps = (*repeat).clamp(1, 999);
                let mut mods_down: Vec<u16> = Vec::with_capacity(3);
                if *ctrl {
                    if let Err(e) = injector.send_key_down(0x11, false) {
                        return map_input_err(e);
                    }
                    mods_down.push(0x11);
                }
                if *alt {
                    if let Err(e) = injector.send_key_down(0x12, false) {
                        for m in mods_down.iter().rev() {
                            let _ = injector.send_key_up(*m, false);
                        }
                        return map_input_err(e);
                    }
                    mods_down.push(0x12);
                }
                if *shift {
                    if let Err(e) = injector.send_key_down(0x10, false) {
                        for m in mods_down.iter().rev() {
                            let _ = injector.send_key_up(*m, false);
                        }
                        return map_input_err(e);
                    }
                    mods_down.push(0x10);
                }

                let mut res = Ok(());
                for r in 0..reps {
                    if should_stop() {
                        break;
                    }
                    if let Err(e) = injector.send_key_down(*vk, ext) {
                        res = Err(e);
                        break;
                    }
                    on_pulse(step);
                    sleep_ms(effective_dwell);
                    if let Err(e) = injector.send_key_up(*vk, ext) {
                        res = Err(e);
                        break;
                    }
                    if r + 1 < reps && !should_stop() {
                        sleep_ms(scale(35));
                    }
                }

                for m in mods_down.iter().rev() {
                    let _ = injector.send_key_up(*m, false);
                }
                match res {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                }
            }
        }
        MacroStep::KeyDown { vk, extended, .. } => {
            let ext = *extended || is_extended_vk(*vk);
            if is_bg {
                let Some(hwnd) = bg_hwnd else {
                    return TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost);
                };
                let dest = inspector.window_info(hwnd);
                if let Some(ref d) = dest {
                    if d.is_minimized {
                        return TickOutcome::GuardBlocked(GuardStatus::TargetWindowMinimized);
                    }
                }
                if let Err(reason) = SafetyPolicy::check_background_mouse_action(
                    dest.as_ref(),
                    &TargetWindowConfig::default(),
                    own,
                ) {
                    return TickOutcome::GuardBlocked(reason);
                }
                match injector.post_background_key_down(hwnd, *vk, ext) {
                    Ok(()) => {
                        on_pulse(step);
                        TickOutcome::Executed
                    }
                    Err(e) => map_input_err(e),
                }
            } else {
                let fg = inspector.foreground_window();
                if let Err(reason) = SafetyPolicy::check_keyboard_action(fg.as_ref(), target, own) {
                    return TickOutcome::GuardBlocked(reason);
                }
                match injector.send_key_down(*vk, ext) {
                    Ok(()) => {
                        on_pulse(step);
                        TickOutcome::Executed
                    }
                    Err(e) => map_input_err(e),
                }
            }
        }
        MacroStep::KeyUp { vk, extended, .. } => {
            let ext = *extended || is_extended_vk(*vk);
            if is_bg {
                let Some(hwnd) = bg_hwnd else {
                    return TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost);
                };
                let dest = inspector.window_info(hwnd);
                if let Some(ref d) = dest {
                    if d.is_minimized {
                        return TickOutcome::GuardBlocked(GuardStatus::TargetWindowMinimized);
                    }
                }
                if let Err(reason) = SafetyPolicy::check_background_mouse_action(
                    dest.as_ref(),
                    &TargetWindowConfig::default(),
                    own,
                ) {
                    return TickOutcome::GuardBlocked(reason);
                }
                match injector.post_background_key_up(hwnd, *vk, ext) {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                }
            } else {
                match injector.send_key_up(*vk, ext) {
                    Ok(()) => TickOutcome::Executed,
                    Err(e) => map_input_err(e),
                }
            }
        }
        MacroStep::Group {
            steps, repeat, ..
        } => {
            if depth >= MAX_GROUP_DEPTH {
                TickOutcome::Executed
            } else {
                let reps = (*repeat).clamp(1, 999);
                for r in 0..reps {
                    if should_stop() {
                        return TickOutcome::Executed;
                    }
                    for child in steps {
                        if should_stop() {
                            return TickOutcome::Executed;
                        }
                        if !child.is_enabled() {
                            continue;
                        }
                        let child_out = execute_macro_step_inner(
                            child,
                            speed_multiplier,
                            ctx,
                            target,
                            own,
                            injector,
                            inspector,
                            sleep_ms,
                            should_stop,
                            on_pulse,
                            depth + 1,
                        );
                        if child_out != TickOutcome::Executed {
                            return child_out;
                        }
                    }
                    if r + 1 < reps && !should_stop() {
                        sleep_ms(scale(35));
                    }
                }
                TickOutcome::Executed
            }
        }
    };

    if outcome == TickOutcome::Executed && !should_stop() {
        let after = step.delay_after();
        if after > 0 {
            sleep_ms(scale(after));
        }
    }

    outcome
}

fn send_click(
    injector: &dyn InputInjector,
    button: MouseButtonKind,
    click_kind: ClickKind,
    sleep_ms: &mut impl FnMut(u64),
) -> Result<(), InputError> {
    match click_kind {
        ClickKind::Single => injector.send_mouse_click(button),
        ClickKind::Double => injector.send_mouse_click(button).and_then(|_| {
            sleep_ms(25);
            injector.send_mouse_click(button)
        }),
        ClickKind::Hold => injector.send_mouse_down(button),
    }
}

fn map_input_err(err: InputError) -> TickOutcome {
    match err {
        InputError::TargetNotFound => TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost),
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
    use crate::core::traits::{BackgroundHoldHandle, WindowInfo};
    use crate::models::WindowEntry;

    #[derive(Default)]
    struct MockInjector {
        events: Mutex<Vec<String>>,
        fail_uipi: bool,
        fail_target_not_found: bool,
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
        fn send_mouse_click_and_restore(
            &self,
            x: i32,
            y: i32,
            button: MouseButtonKind,
            double: bool,
        ) -> Result<(), InputError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("snap:{},{}:{:?}:{}", x, y, button, double));
            Ok(())
        }
        fn post_background_mouse_click(
            &self,
            _target_root_hwnd: Option<isize>,
            screen_x: i32,
            screen_y: i32,
            button: MouseButtonKind,
            double: bool,
        ) -> Result<(), InputError> {
            if self.fail_target_not_found {
                return Err(InputError::TargetNotFound);
            }
            if self.fail_uipi {
                return Err(InputError::UipiBlocked);
            }
            self.events.lock().unwrap().push(format!(
                "bg:{},{}:{:?}:{}",
                screen_x, screen_y, button, double
            ));
            Ok(())
        }
        fn post_background_mouse_down(
            &self,
            target_root_hwnd: Option<isize>,
            screen_x: i32,
            screen_y: i32,
            button: MouseButtonKind,
        ) -> Result<BackgroundHoldHandle, InputError> {
            self.events.lock().unwrap().push(format!(
                "bgdown:{},{}:{:?}",
                screen_x, screen_y, button
            ));
            Ok(BackgroundHoldHandle {
                hwnd: target_root_hwnd.unwrap_or(500),
                client_x: screen_x,
                client_y: screen_y,
                button,
            })
        }
        fn post_background_mouse_up(&self, handle: BackgroundHoldHandle) -> Result<(), InputError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("bgup:{:?}", handle.button));
            Ok(())
        }
        fn post_background_key_down(
            &self,
            hwnd: isize,
            vk: u16,
            _extended: bool,
        ) -> Result<(), InputError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("bgkdown:{}:{}", hwnd, vk));
            Ok(())
        }
        fn post_background_key_up(
            &self,
            hwnd: isize,
            vk: u16,
            _extended: bool,
        ) -> Result<(), InputError> {
            self.events
                .lock()
                .unwrap()
                .push(format!("bgkup:{}:{}", hwnd, vk));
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
        fn window_info(&self, _hwnd: isize) -> Option<WindowInfo> {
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
            fixed_click_mode: FixedClickMode::Standard,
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
    fn mouse_fixed_background_and_snap_return_dispatch_correctly() {
        let own_win = WindowInfo {
            root_hwnd: 10,
            root_pid: 1,
            title: "Cadence".to_string(),
            process_name: "cadence.exe".to_string(),
            is_minimized: false,
        };
        let game = WindowInfo {
            root_hwnd: 500,
            root_pid: 900,
            title: "Game".to_string(),
            process_name: "game.exe".to_string(),
            is_minimized: false,
        };
        let inj = MockInjector::default();
        let insp = MockInspector {
            fg: Some(own_win),
            at_point: Some(game.clone()),
        };
        let own = OwnAppContext {
            own_pid: 1,
            own_hwnds: vec![10],
            own_window_map: std::collections::HashMap::new(),
        };
        let bg_cfg = MouseConfig {
            button: MouseButtonKind::Left,
            click_kind: ClickKind::Double,
            position_mode: PositionMode::Fixed { x: 100, y: 200 },
            fixed_click_mode: FixedClickMode::Background,
            ..Default::default()
        };
        assert_eq!(
            execute_mouse_tick(&bg_cfg, &TargetWindowConfig::default(), &own, &inj, &insp, |_| {}),
            TickOutcome::Executed
        );
        assert_eq!(*inj.events.lock().unwrap(), vec!["bg:100,200:Left:true"]);

        let insp_game_fg = MockInspector {
            fg: Some(game.clone()),
            at_point: Some(game),
        };
        let snap_cfg = MouseConfig {
            fixed_click_mode: FixedClickMode::SnapReturn,
            ..bg_cfg
        };
        assert_eq!(
            execute_mouse_tick(
                &snap_cfg,
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp_game_fg,
                |_| {}
            ),
            TickOutcome::Executed
        );
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec!["bg:100,200:Left:true", "snap:100,200:Left:true"]
        );
    }

    #[test]
    fn background_target_not_found_maps_to_target_window_lost() {
        let game = WindowInfo {
            root_hwnd: 500,
            root_pid: 900,
            title: "Game".to_string(),
            process_name: "game.exe".to_string(),
            is_minimized: false,
        };
        let inj = MockInjector {
            fail_target_not_found: true,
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
        let cfg = MouseConfig {
            position_mode: PositionMode::Fixed { x: 100, y: 200 },
            fixed_click_mode: FixedClickMode::Background,
            ..Default::default()
        };
        assert_eq!(
            execute_mouse_tick(&cfg, &TargetWindowConfig::default(), &own, &inj, &insp, |_| {}),
            TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost)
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
            enabled: true,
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

    #[test]
    fn macro_key_tap_respects_repeat_chords_delay_after_and_muted_step() {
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

        let muted = MacroStep::KeyTap {
            id: "m1".to_string(),
            vk: 0x46,
            label: "F".to_string(),
            dwell_ms: 20,
            extended: false,
            ctrl: false,
            alt: false,
            shift: false,
            repeat: 3,
            delay_after_ms: 100,
            enabled: false,
        };
        assert_eq!(
            execute_macro_step(&muted, 1.0, &TargetWindowConfig::default(), &own, &inj, &insp, |_| {}),
            TickOutcome::Executed
        );
        assert!(inj.events.lock().unwrap().is_empty());

        let chord_repeat = MacroStep::KeyTap {
            id: "k1".to_string(),
            vk: 0x46,
            label: "F".to_string(),
            dwell_ms: 20,
            extended: false,
            ctrl: true,
            alt: false,
            shift: true,
            repeat: 3,
            delay_after_ms: 90,
            enabled: true,
        };
        let mut sleeps = Vec::new();
        assert_eq!(
            execute_macro_step(
                &chord_repeat,
                1.0,
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |ms| sleeps.push(ms)
            ),
            TickOutcome::Executed
        );
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec![
                "kdown:17", "kdown:16", "kdown:70", "kup:70", "kdown:70", "kup:70", "kdown:70",
                "kup:70", "kup:16", "kup:17"
            ]
        );
        assert_eq!(sleeps, vec![20, 35, 20, 35, 20, 90]);
    }

    #[test]
    fn macro_background_window_replay_posts_keys_clicks_and_blocks_own_gui() {
        let game = WindowInfo {
            root_hwnd: 500,
            root_pid: 900,
            title: "Game".to_string(),
            process_name: "game.exe".to_string(),
            is_minimized: false,
        };
        let own_win = WindowInfo {
            root_hwnd: 10,
            root_pid: 1,
            title: "Cadence".to_string(),
            process_name: "cadence.exe".to_string(),
            is_minimized: false,
        };
        let inj = MockInjector::default();
        let insp = MockInspector {
            fg: Some(own_win.clone()),
            at_point: Some(game),
        };
        let own = OwnAppContext {
            own_pid: 1,
            own_hwnds: vec![10],
            own_window_map: std::collections::HashMap::new(),
        };
        let ctx = MacroExecContext {
            replay_target: MacroReplayTarget::BackgroundWindow,
            captured_hwnd: Some(500),
        };

        let key = MacroStep::KeyTap {
            id: "k1".to_string(),
            vk: 0x45,
            label: "E".to_string(),
            dwell_ms: 20,
            extended: false,
            ctrl: true,
            alt: false,
            shift: false,
            repeat: 2,
            delay_after_ms: 0,
            enabled: true,
        };
        assert_eq!(
            execute_macro_step_with_ctx(
                &key,
                1.0,
                ctx,
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |_| {}
            ),
            TickOutcome::Executed
        );
        let click = MacroStep::MouseClick {
            id: "c1".to_string(),
            button: MouseButtonKind::Left,
            click_kind: ClickKind::Single,
            x: Some(300),
            y: Some(400),
            repeat: 1,
            delay_after_ms: 0,
            enabled: true,
        };
        assert_eq!(
            execute_macro_step_with_ctx(
                &click,
                1.0,
                ctx,
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |_| {}
            ),
            TickOutcome::Executed
        );
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec![
                "bgkdown:500:17",
                "bgkdown:500:69",
                "bgkup:500:69",
                "bgkdown:500:69",
                "bgkup:500:69",
                "bgkup:500:17",
                "bg:300,400:Left:false"
            ]
        );

        // Must block if destination resolves to Cadence itself.
        let own_insp = MockInspector {
            fg: Some(own_win.clone()),
            at_point: Some(own_win),
        };
        let blocked_ctx = MacroExecContext {
            replay_target: MacroReplayTarget::BackgroundWindow,
            captured_hwnd: Some(10),
        };
        assert_eq!(
            execute_macro_step_with_ctx(
                &click,
                1.0,
                blocked_ctx,
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &own_insp,
                |_| {}
            ),
            TickOutcome::GuardBlocked(GuardStatus::FixedPointOverGui)
        );
    }

    #[test]
    fn macro_mouse_path_executes_ordered_moves_in_direct_and_skips_in_bg() {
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
        let path_step = MacroStep::MousePath {
            id: "p1".to_string(),
            points: vec![
                crate::models::MousePathPoint {
                    x: 10,
                    y: 20,
                    dt_ms: 0,
                },
                crate::models::MousePathPoint {
                    x: 30,
                    y: 40,
                    dt_ms: 40,
                },
                crate::models::MousePathPoint {
                    x: 50,
                    y: 60,
                    dt_ms: 60,
                },
            ],
            delay_after_ms: 80,
            enabled: true,
        };

        let mut sleeps = Vec::new();
        assert_eq!(
            execute_macro_step_with_ctx(
                &path_step,
                2.0,
                MacroExecContext::default(),
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |ms| sleeps.push(ms)
            ),
            TickOutcome::Executed
        );
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec!["move:10,20", "move:30,40", "move:50,60"]
        );
        assert_eq!(sleeps, vec![20, 30, 40]);

        inj.events.lock().unwrap().clear();
        assert_eq!(
            execute_macro_step_with_ctx(
                &path_step,
                1.0,
                MacroExecContext {
                    replay_target: MacroReplayTarget::BackgroundWindow,
                    captured_hwnd: Some(500),
                },
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |_| {}
            ),
            TickOutcome::Executed
        );
        assert!(inj.events.lock().unwrap().is_empty());
    }

    #[test]
    fn macro_group_executes_children_with_repeat_and_respects_stop() {
        let own = OwnAppContext {
            own_pid: 999,
            own_hwnds: vec![1],
            own_window_map: std::collections::HashMap::new(),
        };
        let inj = MockInjector::default();
        let notepad = WindowInfo {
            root_hwnd: 500,
            root_pid: 123,
            title: "Notepad".to_string(),
            process_name: "notepad.exe".to_string(),
            is_minimized: false,
        };
        let insp = MockInspector {
            fg: Some(notepad.clone()),
            at_point: Some(notepad),
        };

        let group = MacroStep::Group {
            id: "g1".to_string(),
            name: "Combo".to_string(),
            steps: vec![
                MacroStep::KeyTap {
                    id: "c1".to_string(),
                    vk: 69,
                    label: "E".to_string(),
                    dwell_ms: 10,
                    extended: false,
                    ctrl: false,
                    alt: false,
                    shift: false,
                    repeat: 1,
                    delay_after_ms: 0,
                    enabled: true,
                },
                MacroStep::KeyTap {
                    id: "c2".to_string(),
                    vk: 83,
                    label: "S".to_string(),
                    dwell_ms: 10,
                    extended: false,
                    ctrl: false,
                    alt: false,
                    shift: false,
                    repeat: 1,
                    delay_after_ms: 0,
                    enabled: false,
                },
            ],
            repeat: 2,
            delay_after_ms: 50,
            enabled: true,
        };

        let mut sleeps = Vec::new();
        assert_eq!(
            execute_macro_step_with_stop(
                &group,
                1.0,
                MacroExecContext::default(),
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |ms| sleeps.push(ms),
                || false,
            ),
            TickOutcome::Executed
        );
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec!["kdown:69", "kup:69", "kdown:69", "kup:69"]
        );
        assert_eq!(sleeps, vec![10, 35, 10, 50]);

        inj.events.lock().unwrap().clear();
        let mut checks = 0;
        assert_eq!(
            execute_macro_step_with_stop(
                &group,
                1.0,
                MacroExecContext::default(),
                &TargetWindowConfig::default(),
                &own,
                &inj,
                &insp,
                |_| {},
                || {
                    checks += 1;
                    checks > 3
                },
            ),
            TickOutcome::Executed
        );
        assert_eq!(*inj.events.lock().unwrap(), vec!["kdown:69", "kup:69"]);
    }

    #[test]
    fn bg_mode_without_target_falls_back_to_direct_and_preserves_nested_groups() {
        let own = OwnAppContext {
            own_pid: 999,
            own_hwnds: vec![10],
            own_window_map: std::collections::HashMap::new(),
        };
        let game = WindowInfo {
            root_hwnd: 200,
            root_pid: 222,
            title: "Game".to_string(),
            process_name: "game.exe".to_string(),
            is_minimized: false,
        };
        let insp = MockInspector {
            fg: Some(game.clone()),
            at_point: Some(game),
        };
        let inj = MockInjector::default();
        let nested = MacroStep::Group {
            id: "outer".to_string(),
            name: "Outer".to_string(),
            steps: vec![MacroStep::Group {
                id: "inner".to_string(),
                name: "Inner".to_string(),
                steps: vec![MacroStep::KeyTap {
                    id: "k1".to_string(),
                    vk: 0x26, // VK_UP (extended)
                    label: "UP".to_string(),
                    dwell_ms: 15,
                    extended: false, // should auto-derive extended
                    ctrl: false,
                    alt: false,
                    shift: false,
                    repeat: 1,
                    delay_after_ms: 0,
                    enabled: true,
                }],
                repeat: 2,
                delay_after_ms: 0,
                enabled: true,
            }],
            repeat: 1,
            delay_after_ms: 0,
            enabled: true,
        };
        let mut pulses = 0usize;
        let mut sleeps = Vec::new();
        let out = execute_macro_step_with_pulse(
            &nested,
            10.0, // high speed should still keep dwell floor >= 12ms
            MacroExecContext {
                replay_target: MacroReplayTarget::BackgroundWindow,
                captured_hwnd: None,
            },
            &TargetWindowConfig::default(),
            &own,
            &inj,
            &insp,
            |ms| sleeps.push(ms),
            || false,
            |_| pulses += 1,
        );
        assert_eq!(out, TickOutcome::Executed);
        assert_eq!(pulses, 2);
        // [dwell1 >= 12, inter-repeat gap 35/10=4, dwell2 >= 12]
        assert_eq!(sleeps, vec![12, 4, 12]);
        assert_eq!(
            *inj.events.lock().unwrap(),
            vec!["kdown:38", "kup:38", "kdown:38", "kup:38"]
        );
    }
}
