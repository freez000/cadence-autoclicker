use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;
use tauri::{AppHandle, Emitter, Manager};
#[cfg(not(windows))]
use tauri::{WebviewUrl, WebviewWindowBuilder};

use crate::core::engine::{
    execute_keyboard_tick, execute_macro_step_with_pulse, execute_mouse_tick, MacroExecContext,
    TickOutcome,
};
use crate::core::limits::LimitTracker;
use crate::core::macro_recorder::{compact_recorded_steps, MacroRecorder};
use crate::core::safety::{OwnAppContext, SafetyPolicy};
use crate::core::storage::ProfileStorage;
use crate::core::timing::{
    compute_jittered_interval_ms, effective_interval_ms, vk_to_label, XorShift64Rng,
};
use crate::core::traits::{BackgroundHoldHandle, InputError, InputInjector, WindowInspector};
use crate::core::trigger::{
    ModuleRunningFlags, RawInputEvent, TriggerAction, TriggerBindings, TriggerStateMachine,
};
use crate::models::{
    AppConfigStore, CaptureRequest, FixedClickMode, GuardStatus, HotkeyBinding, HudConfig,
    InputPulse, KeyPressMode, MacroRecordMode, MacroRecordSessionOptions, MacroRepeatMode,
    MacroReplayTarget, MacroStep, ModuleKind, MouseButtonKind, PositionMode, TelemetrySnapshot,
};

#[cfg(windows)]
use crate::platform::{
    hooks::{GlobalHookThread, HOOK_MODE_CAPTURE_KEY, HOOK_MODE_NORMAL, HOOK_MODE_PICK_POINT},
    hud_win32::{HudViewState, NativeHudOverlay},
    input::Win32InputInjector,
    rec_border_win32::RecordingOverlay,
    reticle_win32::ReticleOverlay,
    timer::Win32TimerGuard,
    windows::{focus_window, Win32WindowInspector},
};

struct WorkerHandle {
    stop_flag: Arc<AtomicBool>,
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<JoinHandle<()>>,
}

impl WorkerHandle {
    fn request_stop(&self) {
        self.stop_flag.store(true, Ordering::Release);
        let (lock, cvar) = &*self.stop_signal;
        if let Ok(mut stopped) = lock.lock() {
            *stopped = true;
            cvar.notify_all();
        }
    }

    fn join(mut self) {
        self.request_stop();
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for WorkerHandle {
    fn drop(&mut self) {
        self.request_stop();
    }
}

fn sleep_hybrid_interruptible(
    duration: Duration,
    stop_signal: &(Mutex<bool>, Condvar),
    stop_flag: &AtomicBool,
) -> bool {
    let deadline = Instant::now() + duration;
    let (lock, cvar) = stop_signal;
    loop {
        if stop_flag.load(Ordering::Relaxed) {
            return false;
        }
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        let remaining = deadline - now;
        if remaining > Duration::from_millis(2) {
            let wait_for = remaining - Duration::from_millis(2);
            let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
            if *guard || stop_flag.load(Ordering::Relaxed) {
                return false;
            }
            let (guard, _) = cvar
                .wait_timeout(guard, wait_for)
                .unwrap_or_else(|p| p.into_inner());
            if *guard || stop_flag.load(Ordering::Relaxed) {
                return false;
            }
        } else {
            if stop_flag.load(Ordering::Relaxed) {
                return false;
            }
            std::hint::spin_loop();
        }
    }
}

pub struct RuntimeCounters {
    pub mouse_clicks: AtomicU64,
    pub keyboard_presses: AtomicU64,
    pub macro_cycles: AtomicU64,
    pub mouse_running: AtomicBool,
    pub keyboard_running: AtomicBool,
    pub macro_running: AtomicBool,
    pub macro_recording: AtomicBool,
    pub last_pulse_ms: AtomicU64,
    pub last_emit_ms: AtomicU64,
    pub last_macro_step_emit_ms: AtomicU64,
}

impl Default for RuntimeCounters {
    fn default() -> Self {
        Self {
            mouse_clicks: AtomicU64::new(0),
            keyboard_presses: AtomicU64::new(0),
            macro_cycles: AtomicU64::new(0),
            mouse_running: AtomicBool::new(false),
            keyboard_running: AtomicBool::new(false),
            macro_running: AtomicBool::new(false),
            macro_recording: AtomicBool::new(false),
            last_pulse_ms: AtomicU64::new(0),
            last_emit_ms: AtomicU64::new(0),
            last_macro_step_emit_ms: AtomicU64::new(0),
        }
    }
}

static MACRO_REC_ID_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_rec_id(prefix: &str) -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let seq = MACRO_REC_ID_SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{}", prefix, ms, seq)
}

fn collect_group_names_lower(steps: &[MacroStep], out: &mut std::collections::HashSet<String>) {
    for step in steps {
        if let MacroStep::Group { name, steps: inner, .. } = step {
            out.insert(name.trim().to_lowercase());
            collect_group_names_lower(inner, out);
        }
    }
}

fn next_recording_block_name(steps: &[MacroStep], prefix: &str) -> String {
    let clean = prefix.trim();
    let base = if clean.is_empty() { "Recording" } else { clean };
    let mut existing = std::collections::HashSet::new();
    collect_group_names_lower(steps, &mut existing);
    let mut n: usize = 1;
    loop {
        let candidate = format!("{} {}", base, n);
        if !existing.contains(&candidate.to_lowercase()) {
            return candidate;
        }
        n += 1;
    }
}

struct ActiveRecordSession {
    mode: MacroRecordMode,
    target_hwnd: Option<isize>,
    target_label: Option<String>,
    target_macro_id: Option<String>,
    block_name_prefix: String,
    append: bool,
    as_block: bool,
    countdown_remaining: Option<u32>,
    cancel_countdown: Arc<AtomicBool>,
}

impl Default for ActiveRecordSession {
    fn default() -> Self {
        Self {
            mode: MacroRecordMode::Live,
            target_hwnd: None,
            target_label: None,
            target_macro_id: None,
            block_name_prefix: "Recording".to_string(),
            append: true,
            as_block: true,
            countdown_remaining: None,
            cancel_countdown: Arc::new(AtomicBool::new(false)),
        }
    }
}

pub struct CadenceRuntime {
    pub app: AppHandle,
    pub config_path: PathBuf,
    pub store: Arc<Mutex<AppConfigStore>>,
    pub save_lock: Mutex<()>,
    pub own_ctx: Arc<Mutex<OwnAppContext>>,
    pub counters: Arc<RuntimeCounters>,
    pub dialog_open: AtomicBool,
    pub main_visible: AtomicBool,
    pub main_suspended: AtomicBool,
    pub minimize_to_tray: AtomicBool,
    shutting_down: AtomicBool,
    worker_lifecycle_lock: Mutex<()>,
    record_lifecycle_lock: Mutex<()>,
    pub guard: Arc<Mutex<GuardStatus>>,
    pub macro_step_index: Arc<Mutex<Option<usize>>>,
    pub uipi_warning: Arc<Mutex<Option<String>>>,
    pub trigger_sm: Arc<Mutex<TriggerStateMachine>>,
    pub recorder: Arc<Mutex<MacroRecorder>>,
    record_session: Arc<Mutex<ActiveRecordSession>>,
    countdown_handle: Mutex<Option<JoinHandle<()>>>,
    last_tray_tooltip: Mutex<String>,
    start_instant: Instant,
    mouse_worker: Mutex<Option<WorkerHandle>>,
    keyboard_worker: Mutex<Option<WorkerHandle>>,
    macro_worker: Mutex<Option<WorkerHandle>>,
    #[cfg(windows)]
    hook_thread: Mutex<Option<GlobalHookThread>>,
    #[cfg(windows)]
    reticle: Mutex<Option<ReticleOverlay>>,
    #[cfg(windows)]
    rec_border: Mutex<Option<RecordingOverlay>>,
    #[cfg(windows)]
    native_hud: Mutex<Option<NativeHudOverlay>>,
    dispatcher_stop: Arc<AtomicBool>,
    dispatcher_handle: Mutex<Option<JoinHandle<()>>>,
}

impl CadenceRuntime {
    pub fn new(app: AppHandle, config_path: PathBuf) -> Arc<Self> {
        let loaded = ProfileStorage::load_or_default(&config_path);
        let minimize_to_tray = loaded.ui.minimize_to_tray;
        let own_ctx = OwnAppContext {
            own_pid: std::process::id(),
            own_hwnds: Vec::new(),
            own_window_map: std::collections::HashMap::new(),
        };

        let rt = Arc::new(Self {
            app,
            config_path,
            store: Arc::new(Mutex::new(loaded)),
            save_lock: Mutex::new(()),
            own_ctx: Arc::new(Mutex::new(own_ctx)),
            counters: Arc::new(RuntimeCounters::default()),
            dialog_open: AtomicBool::new(false),
            main_visible: AtomicBool::new(true),
            main_suspended: AtomicBool::new(false),
            minimize_to_tray: AtomicBool::new(minimize_to_tray),
            shutting_down: AtomicBool::new(false),
            worker_lifecycle_lock: Mutex::new(()),
            record_lifecycle_lock: Mutex::new(()),
            guard: Arc::new(Mutex::new(GuardStatus::Clear)),
            macro_step_index: Arc::new(Mutex::new(None)),
            uipi_warning: Arc::new(Mutex::new(None)),
            trigger_sm: Arc::new(Mutex::new(TriggerStateMachine::default())),
            recorder: Arc::new(Mutex::new(MacroRecorder::default())),
            record_session: Arc::new(Mutex::new(ActiveRecordSession::default())),
            countdown_handle: Mutex::new(None),
            last_tray_tooltip: Mutex::new(String::new()),
            start_instant: Instant::now(),
            mouse_worker: Mutex::new(None),
            keyboard_worker: Mutex::new(None),
            macro_worker: Mutex::new(None),
            #[cfg(windows)]
            hook_thread: Mutex::new(None),
            #[cfg(windows)]
            reticle: Mutex::new(None),
            #[cfg(windows)]
            rec_border: Mutex::new(None),
            #[cfg(windows)]
            native_hud: Mutex::new(None),
            dispatcher_stop: Arc::new(AtomicBool::new(false)),
            dispatcher_handle: Mutex::new(None),
        });

        rt.start_hooks_and_dispatcher();
        rt
    }

    pub fn is_shutting_down(&self) -> bool {
        self.shutting_down.load(Ordering::Acquire)
    }

    pub fn has_active_capture(&self) -> bool {
        !matches!(
            self.trigger_sm
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .capture_mode(),
            CaptureRequest::None
        )
    }

    fn should_emit_to_webview(&self) -> bool {
        if self.shutting_down.load(Ordering::Acquire) {
            return false;
        }
        #[cfg(windows)]
        {
            self.main_visible.load(Ordering::Acquire)
        }
        #[cfg(not(windows))]
        {
            self.main_visible.load(Ordering::Acquire) || self.app.get_webview_window("hud").is_some()
        }
    }

    #[cfg(windows)]
    fn show_reticle_at(&self, x: i32, y: i32) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let mut guard = self.reticle.lock().unwrap_or_else(|p| p.into_inner());
        let ret = guard.get_or_insert_with(ReticleOverlay::start);
        ret.show_at(x, y);
    }

    #[cfg(windows)]
    fn hide_reticle(&self) {
        if let Some(ref ret) = *self.reticle.lock().unwrap_or_else(|p| p.into_inner()) {
            ret.hide();
        }
    }

    #[cfg(windows)]
    fn show_rec_border_screen(&self) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let mut guard = self.rec_border.lock().unwrap_or_else(|p| p.into_inner());
        let border = guard.get_or_insert_with(RecordingOverlay::start);
        border.show_screen();
    }

    #[cfg(windows)]
    fn show_rec_border_window(&self, hwnd: isize) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let mut guard = self.rec_border.lock().unwrap_or_else(|p| p.into_inner());
        let border = guard.get_or_insert_with(RecordingOverlay::start);
        border.show_window(hwnd);
    }

    #[cfg(windows)]
    fn hide_rec_border(&self) {
        if let Some(ref border) = *self.rec_border.lock().unwrap_or_else(|p| p.into_inner()) {
            border.hide();
        }
    }

    pub fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    pub fn set_own_hwnd(&self, label: &str, hwnd: isize) {
        let mut ctx = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner());
        ctx.set_hwnd(label, hwnd);
    }

    pub fn remove_own_hwnd(&self, label: &str) {
        let mut ctx = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner());
        ctx.remove_hwnd(label);
    }

    fn current_bindings(&self) -> TriggerBindings {
        let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
        let p = store.active_profile();
        let mouse_bg_fixed = matches!(p.mouse.position_mode, PositionMode::Fixed { .. })
            && p.mouse.fixed_click_mode == FixedClickMode::Background;
        let active_macro = p.macro_config.active_macro();
        let macro_bg = active_macro.replay_target == MacroReplayTarget::BackgroundWindow
            && (active_macro.captured_window_hwnd.is_some()
                || (p.target_window.enabled && p.target_window.hwnd.is_some()));
        TriggerBindings {
            mouse_hotkey: p.mouse.hotkey.clone(),
            mouse_mode: p.mouse.trigger_mode,
            mouse_allow_self_focus: mouse_bg_fixed,
            keyboard_hotkey: p.keyboard.hotkey.clone(),
            keyboard_mode: p.keyboard.trigger_mode,
            macro_play_hotkey: p.macro_config.play_hotkey.clone(),
            macro_record_hotkey: p.macro_config.record_hotkey.clone(),
            macro_mode: p.macro_config.trigger_mode,
            macro_allow_self_focus: macro_bg,
            panic_hotkey: store.ui.panic_hotkey.clone(),
        }
    }

    fn is_macro_background(&self) -> bool {
        let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
        let p = store.active_profile();
        let active_macro = p.macro_config.active_macro();
        active_macro.replay_target == MacroReplayTarget::BackgroundWindow
            && (active_macro.captured_window_hwnd.is_some()
                || (p.target_window.enabled && p.target_window.hwnd.is_some()))
    }

    fn is_mouse_background_fixed(&self) -> bool {
        let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
        let m = &store.active_profile().mouse;
        matches!(m.position_mode, PositionMode::Fixed { .. })
            && m.fixed_click_mode == FixedClickMode::Background
    }

    fn running_flags(&self) -> ModuleRunningFlags {
        let macro_countdown = self
            .record_session
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .countdown_remaining
            .is_some();
        ModuleRunningFlags {
            mouse: self.counters.mouse_running.load(Ordering::Acquire),
            keyboard: self.counters.keyboard_running.load(Ordering::Acquire),
            macro_run: self.counters.macro_running.load(Ordering::Acquire),
            macro_rec: self.counters.macro_recording.load(Ordering::Acquire),
            macro_countdown,
        }
    }

    fn is_own_focused(&self) -> bool {
        #[cfg(windows)]
        {
            let ctx = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner());
            let insp = Win32WindowInspector::new(ctx.own_pid);
            // Zero SendMessage / GetWindowTextW / heap clone - completely deadlock-free!
            insp.is_own_foreground(&ctx.own_hwnds)
        }
        #[cfg(not(windows))]
        {
            false
        }
    }

    pub fn snapshot(&self) -> TelemetrySnapshot {
        let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
        let p = store.active_profile();
        let mouse_running = self.counters.mouse_running.load(Ordering::Acquire);
        let keyboard_running = self.counters.keyboard_running.load(Ordering::Acquire);
        let macro_running = self.counters.macro_running.load(Ordering::Acquire);
        let macro_recording = self.counters.macro_recording.load(Ordering::Acquire);
        let mouse_interval =
            effective_interval_ms(p.mouse.rate_mode, p.mouse.cps, p.mouse.interval_ms);
        let kbd_interval =
            effective_interval_ms(p.keyboard.rate_mode, p.keyboard.kps, p.keyboard.interval_ms);

        let target_window_label = if p.target_window.enabled {
            p.target_window
                .process_name
                .clone()
                .or_else(|| p.target_window.title_contains.clone())
                .unwrap_or_default()
        } else {
            String::new()
        };

        let capture_mode = self
            .trigger_sm
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .capture_mode()
            .clone();

        let (record_countdown_secs, record_mode) = {
            let sess = self.record_session.lock().unwrap_or_else(|p| p.into_inner());
            let active_mode = if macro_recording || sess.countdown_remaining.is_some() {
                Some(sess.mode)
            } else {
                None
            };
            (sess.countdown_remaining, active_mode)
        };

        TelemetrySnapshot {
            mouse_running,
            keyboard_running,
            macro_running,
            macro_recording,
            record_countdown_secs,
            record_mode,
            macro_step_index: *self.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()),
            guard: *self.guard.lock().unwrap_or_else(|p| p.into_inner()),
            mouse_clicks: self.counters.mouse_clicks.load(Ordering::Relaxed),
            keyboard_presses: self.counters.keyboard_presses.load(Ordering::Relaxed),
            macro_cycles: self.counters.macro_cycles.load(Ordering::Relaxed),
            effective_mouse_cps: if mouse_running {
                1000.0 / mouse_interval.max(1) as f64
            } else {
                0.0
            },
            effective_keyboard_kps: if keyboard_running {
                1000.0 / kbd_interval.max(1) as f64
            } else {
                0.0
            },
            active_profile_name: p.name.clone(),
            target_window_label,
            capture_mode,
            uipi_warning: self.uipi_warning.lock().unwrap_or_else(|p| p.into_inner()).clone(),
        }
    }

    pub fn emit_telemetry(&self, force: bool) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let now = self.now_ms();
        let last = self.counters.last_emit_ms.load(Ordering::Relaxed);
        if !force && now.saturating_sub(last) < 40 {
            return;
        }
        self.counters.last_emit_ms.store(now, Ordering::Relaxed);
        let snap = self.snapshot();
        #[cfg(windows)]
        self.sync_native_hud(Some(&snap));
        if self.should_emit_to_webview() {
            let _ = self.app.emit("cadence:telemetry", &snap);
        }

        // Schedule tray tooltip asynchronously on the main thread (NON-BLOCKING)
        // and ONLY when the tooltip text actually changes.
        let tip = if snap.mouse_running || snap.keyboard_running || snap.macro_running {
            format!("Cadence - Active ({})", snap.active_profile_name)
        } else if snap.macro_recording {
            "Cadence - Recording macro".to_string()
        } else {
            format!("Cadence - Idle ({})", snap.active_profile_name)
        };
        let changed = {
            let mut prev = self.last_tray_tooltip.lock().unwrap_or_else(|p| p.into_inner());
            if *prev != tip {
                *prev = tip.clone();
                true
            } else {
                false
            }
        };
        if changed {
            let app = self.app.clone();
            let _ = self.app.run_on_main_thread(move || {
                if let Some(tray) = app.tray_by_id("main-tray") {
                    let _ = tray.set_tooltip(Some(tip));
                }
            });
        }
    }

    pub fn emit_pulse(&self, kind: &str, code: &str, vk: Option<u16>) {
        if !self.should_emit_to_webview() {
            return;
        }
        let now = self.now_ms();
        let last = self.counters.last_pulse_ms.load(Ordering::Relaxed);
        if now.saturating_sub(last) < 40 {
            return;
        }
        self.counters.last_pulse_ms.store(now, Ordering::Relaxed);
        let _ = self.app.emit(
            "cadence:pulse",
            InputPulse {
                kind: kind.to_string(),
                code: code.to_string(),
                vk,
                pressed: None,
            },
        );
    }

    pub fn emit_hold_state(&self, kind: &str, code: &str, vk: Option<u16>, pressed: bool) {
        if !self.should_emit_to_webview() {
            return;
        }
        let _ = self.app.emit(
            "cadence:pulse",
            InputPulse {
                kind: kind.to_string(),
                code: code.to_string(),
                vk,
                pressed: Some(pressed),
            },
        );
    }

    fn set_guard(&self, status: GuardStatus) {
        let changed = {
            let mut g = self.guard.lock().unwrap_or_else(|p| p.into_inner());
            if *g != status {
                *g = status;
                true
            } else {
                false
            }
        };
        if changed {
            if status == GuardStatus::BlockedUipi {
                *self.uipi_warning.lock().unwrap_or_else(|p| p.into_inner()) = Some(
                    "Input blocked by Windows UIPI. Target app may be running as Administrator."
                        .to_string(),
                );
            }
            self.emit_telemetry(true);
        }
    }

    fn start_hooks_and_dispatcher(self: &Arc<Self>) {
        #[cfg(windows)]
        {
            let (tx, rx) = bounded::<RawInputEvent>(1024);
            match GlobalHookThread::start(tx) {
                Ok(ht) => {
                    *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) = Some(ht);
                }
                Err(e) => {
                    *self.uipi_warning.lock().unwrap_or_else(|p| p.into_inner()) =
                        Some(format!("Global hooks unavailable: {}", e));
                }
            }

            let rt = Arc::clone(self);
            let stop_flag = Arc::clone(&self.dispatcher_stop);
            let handle = thread::Builder::new()
                .name("cadence-dispatcher".to_string())
                .spawn(move || {
                    let mut panic_was_down = false;
                    let mut rec_stop_armed = false;
                    let mut last_poll = Instant::now();
                    while !stop_flag.load(Ordering::Acquire) {
                        let any_running_hint = rt.counters.mouse_running.load(Ordering::Relaxed)
                            || rt.counters.keyboard_running.load(Ordering::Relaxed)
                            || rt.counters.macro_running.load(Ordering::Relaxed);
                        let is_recording_hint = rt.counters.macro_recording.load(Ordering::Relaxed);
                        let is_counting_hint = rt
                            .record_session
                            .lock()
                            .unwrap_or_else(|p| p.into_inner())
                            .countdown_remaining
                            .is_some();
                        let in_capture_hint = !matches!(
                            rt.trigger_sm
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .capture_mode(),
                            CaptureRequest::None
                        );
                        let is_active_state =
                            any_running_hint || is_recording_hint || is_counting_hint || in_capture_hint;
                        let timeout = if is_active_state {
                            Duration::from_millis(50)
                        } else {
                            Duration::from_millis(250)
                        };

                        match rx.recv_timeout(timeout) {
                            Ok(event) => rt.handle_raw_event(event),
                            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {}
                            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
                        }

                        if stop_flag.load(Ordering::Acquire) {
                            break;
                        }

                        // Skip background polling completely while idle.
                        if !is_active_state {
                            panic_was_down = false;
                            rec_stop_armed = false;
                            continue;
                        }

                        // Always run backup GetAsyncKeyState polling on a fixed 40ms cadence
                        // (NEVER starved by high-frequency MouseMove events).
                        if last_poll.elapsed() >= Duration::from_millis(40) {
                            last_poll = Instant::now();
                            let any_running = rt.counters.mouse_running.load(Ordering::Relaxed)
                                || rt.counters.keyboard_running.load(Ordering::Relaxed)
                                || rt.counters.macro_running.load(Ordering::Relaxed);
                            let is_recording = rt.counters.macro_recording.load(Ordering::Relaxed);
                            let is_counting = rt
                                .record_session
                                .lock()
                                .unwrap_or_else(|p| p.into_inner())
                                .countdown_remaining
                                .is_some();

                            if is_recording || is_counting {
                                let (rec_hk_opt, panic_hk_opt) = {
                                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                                    (
                                        s.active_profile().macro_config.record_hotkey.clone(),
                                        s.ui.panic_hotkey.clone(),
                                    )
                                };
                                let hotkey_down = |hk: &HotkeyBinding| -> bool {
                                    if hk.is_mouse {
                                        return false;
                                    }
                                    unsafe {
                                        let key_down = (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(
                                            hk.vk as i32,
                                        ) as u16
                                            & 0x8000)
                                            != 0;
                                        let ctrl_ok = !hk.ctrl
                                            || (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x11) as u16
                                                & 0x8000)
                                                != 0;
                                        let alt_ok = !hk.alt
                                            || (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x12) as u16
                                                & 0x8000)
                                                != 0;
                                        let shift_ok = !hk.shift
                                            || (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x10) as u16
                                                & 0x8000)
                                                != 0;
                                        key_down && ctrl_ok && alt_ok && shift_ok
                                    }
                                };
                                let down = match rec_hk_opt.as_ref() {
                                    Some(hk) if hk.is_mouse => false,
                                    Some(hk) => hotkey_down(hk),
                                    None => {
                                        let f9 = crate::models::HotkeyBinding::key(0x78, "F9");
                                        hotkey_down(&f9)
                                            || panic_hk_opt.as_ref().is_some_and(hotkey_down)
                                    }
                                };
                                // Require seeing the stop key released at least once before arming
                                // so holding F9 when starting via hotkey never instantly aborts.
                                if !down {
                                    rec_stop_armed = true;
                                } else if rec_stop_armed {
                                    rec_stop_armed = false;
                                    rt.stop_macro_recording();
                                }
                                panic_was_down = false;
                            } else {
                                rec_stop_armed = false;
                                if any_running {
                                    let panic_vk = rt
                                        .store
                                        .lock()
                                        .unwrap_or_else(|p| p.into_inner())
                                        .ui
                                        .panic_hotkey
                                        .as_ref()
                                        .filter(|h| !h.is_mouse)
                                        .map(|h| h.vk);
                                    if let Some(vk) = panic_vk {
                                        let down = unsafe {
                                            (windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(
                                                vk as i32,
                                            ) as u16
                                                & 0x8000)
                                                != 0
                                        };
                                        if down && !panic_was_down {
                                            rt.stop_all();
                                        }
                                        panic_was_down = down;
                                    }
                                } else {
                                    panic_was_down = false;
                                }
                            }

                            let own_focused = rt.is_own_focused();
                            let any_fg_running = rt
                                .counters
                                .keyboard_running
                                .load(Ordering::Relaxed)
                                || (rt.counters.macro_running.load(Ordering::Relaxed)
                                    && !rt.is_macro_background())
                                || (rt.counters.mouse_running.load(Ordering::Relaxed)
                                    && !rt.is_mouse_background_fixed());
                            if own_focused && any_fg_running {
                                rt.set_guard(GuardStatus::OwnAppFocused);
                            } else {
                                let cur = *rt.guard.lock().unwrap_or_else(|p| p.into_inner());
                                if cur == GuardStatus::OwnAppFocused {
                                    rt.set_guard(GuardStatus::Clear);
                                }
                            }
                        }
                    }
                })
                .ok();
            *self.dispatcher_handle.lock().unwrap_or_else(|p| p.into_inner()) = handle;
        }
    }

    fn handle_raw_event(self: &Arc<Self>, event: RawInputEvent) {
        let bindings = self.current_bindings();
        let running = self.running_flags();
        let own_focused = self.is_own_focused();
        let capture_is_pick = {
            let sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
            matches!(sm.capture_mode(), CaptureRequest::PickPoint)
        };

        // Live reticle follows cursor smoothly during PickPoint mode.
        #[cfg(windows)]
        if capture_is_pick {
            if let RawInputEvent::MouseMove { x, y } = event {
                self.show_reticle_at(x, y);
                return;
            }
        }

        // Feed macro recorder first if recording.
        // In Live Capture mode, DO NOT gate on `!own_focused` because WH_MOUSE_LL fires
        // BEFORE Windows updates foreground focus (dropping clicks on desktop/other apps).
        // Instead, reject only mouse events physically landing on Cadence's own HWND/PID.
        if running.macro_rec {
            let (mode, target_hwnd) = {
                let sess = self.record_session.lock().unwrap_or_else(|p| p.into_inner());
                (sess.mode, sess.target_hwnd)
            };
            let is_stop_event = match (&event, bindings.macro_record_hotkey.as_ref()) {
                (
                    RawInputEvent::KeyDown {
                        vk,
                        ctrl,
                        alt,
                        shift,
                        ..
                    },
                    Some(h),
                ) => {
                    let no_mods = !h.ctrl && !h.alt && !h.shift;
                    if no_mods {
                        !h.is_mouse && h.vk == *vk
                    } else {
                        h.matches_event(*vk, *ctrl, *alt, *shift, false)
                    }
                }
                (
                    RawInputEvent::KeyDown {
                        vk,
                        ctrl,
                        alt,
                        shift,
                        ..
                    },
                    None,
                ) => {
                    let matches_panic = bindings.panic_hotkey.as_ref().is_some_and(|p| {
                        let no_mods = !p.ctrl && !p.alt && !p.shift;
                        if no_mods {
                            !p.is_mouse && p.vk == *vk
                        } else {
                            p.matches_event(*vk, *ctrl, *alt, *shift, false)
                        }
                    });
                    *vk == 0x78 || matches_panic
                }
                (RawInputEvent::KeyUp { vk, .. }, Some(h)) => {
                    !h.is_mouse && h.vk == *vk && !h.ctrl && !h.alt && !h.shift
                }
                (RawInputEvent::KeyUp { vk, .. }, None) => {
                    let matches_panic = bindings
                        .panic_hotkey
                        .as_ref()
                        .is_some_and(|p| !p.is_mouse && p.vk == *vk && !p.ctrl && !p.alt && !p.shift);
                    *vk == 0x78 || matches_panic
                }
                (
                    RawInputEvent::MouseDown { button_vk, .. }
                    | RawInputEvent::MouseUp { button_vk, .. },
                    Some(h),
                ) => h.is_mouse && h.vk == *button_vk,
                _ => false,
            };
            if !is_stop_event {
                let mut allow = true;
                #[cfg(windows)]
                {
                    let own = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    let insp = Win32WindowInspector::new(own.own_pid);
                    // SendMessage-free coordinate check (safe at 60+ Hz over hung windows).
                    if let RawInputEvent::MouseDown { x, y, .. }
                    | RawInputEvent::MouseUp { x, y, .. }
                    | RawInputEvent::MouseMove { x, y } = &event
                    {
                        if let Some((hit_hwnd, hit_pid)) = insp.root_hwnd_pid_at_point(*x, *y) {
                            let is_own = own.own_hwnds.contains(&hit_hwnd)
                                || (own.own_pid != 0 && hit_pid == own.own_pid);
                            if is_own {
                                allow = false;
                            } else if mode == MacroRecordMode::Window {
                                if let Some(th) = target_hwnd {
                                    if hit_hwnd != th {
                                        allow = false;
                                    }
                                }
                            }
                        }
                    } else if mode == MacroRecordMode::Window {
                        if let Some(th) = target_hwnd {
                            match insp.foreground_root_hwnd_pid() {
                                Some((fg_hwnd, _)) if fg_hwnd == th => {}
                                _ => allow = false,
                            }
                        }
                    }
                }
                if allow {
                    // Only ignore the bare VK if the stop hotkey has NO modifiers and is NOT a mouse button.
                    // For modifier chords (e.g. Ctrl+Shift+R) or mouse bindings, keep typing R / F9.
                    let ignore_vk = match bindings.macro_record_hotkey.as_ref() {
                        Some(h) if !h.is_mouse && !h.ctrl && !h.alt && !h.shift => Some(h.vk),
                        Some(_) => None,
                        None => Some(0x78),
                    };
                    let mut rec = self.recorder.lock().unwrap_or_else(|p| p.into_inner());
                    rec.record(&event, self.now_ms(), ignore_vk);
                }
            }
        }

        let action = {
            let mut sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
            sm.process_event(&event, &bindings, &running, own_focused)
        };

        match action {
            TriggerAction::None => {}
            TriggerAction::Start(kind) => self.start_module(kind),
            TriggerAction::Stop(kind) => self.stop_module(kind),
            TriggerAction::StopAll => self.stop_all(),
            TriggerAction::StartRecording => self.start_macro_recording(),
            TriggerAction::StopRecording => {
                let _ = self.stop_macro_recording();
            }
            TriggerAction::BlockedSelfFocus => {
                self.set_guard(GuardStatus::OwnAppFocused);
            }
            TriggerAction::CapturedBinding(binding) => {
                self.sync_hook_capture_mode();
                let _ = self.app.emit("cadence:captured-binding", &binding);
                self.emit_telemetry(true);
            }
            TriggerAction::ClearBinding(slot) => {
                self.sync_hook_capture_mode();
                let _ = self.app.emit("cadence:cleared-binding", &slot);
                self.emit_telemetry(true);
            }
            TriggerAction::CapturedPoint { x, y } => {
                self.sync_hook_capture_mode();
                self.sync_reticle();
                let _ = self
                    .app
                    .emit("cadence:captured-point", serde_json::json!({ "x": x, "y": y }));
                self.emit_telemetry(true);
            }
            TriggerAction::CancelCapture => {
                self.sync_hook_capture_mode();
                self.sync_reticle();
                let _ = self.app.emit("cadence:capture-cancelled", ());
                self.emit_telemetry(true);
            }
        }
    }

    fn sync_hook_capture_mode(&self) {
        #[cfg(windows)]
        {
            let (mode, need_lr_mouse) = {
                let sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
                let rec = self.counters.macro_recording.load(Ordering::Acquire);
                let m = match sm.capture_mode() {
                    CaptureRequest::None => HOOK_MODE_NORMAL,
                    CaptureRequest::Hotkey { .. } | CaptureRequest::TargetKey => {
                        HOOK_MODE_CAPTURE_KEY
                    }
                    CaptureRequest::PickPoint => HOOK_MODE_PICK_POINT,
                };
                (m, m == HOOK_MODE_PICK_POINT || rec)
            };
            if let Some(ref ht) = *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) {
                ht.set_capture_mode(mode);
                ht.set_need_lr_mouse(need_lr_mouse);
            }
        }
    }

    pub fn sync_reticle(&self) {
        #[cfg(windows)]
        {
            let (show, pos) = {
                let s = self.store.lock().unwrap_or_else(|p| p.into_inner());
                let m = &s.active_profile().mouse;
                match m.position_mode {
                    PositionMode::Fixed { x, y } if m.show_fixed_reticle => (true, (x, y)),
                    _ => (false, (0, 0)),
                }
            };
            if show {
                self.show_reticle_at(pos.0, pos.1);
            } else {
                self.hide_reticle();
            }
        }
    }

    pub fn start_capture(&self, req: CaptureRequest) {
        let is_pick = matches!(req, CaptureRequest::PickPoint);
        {
            let mut sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
            sm.set_capture(req);
        }
        self.sync_hook_capture_mode();
        #[cfg(windows)]
        if is_pick {
            let insp = Win32WindowInspector::new(std::process::id());
            if let Some((x, y)) = insp.cursor_position() {
                self.show_reticle_at(x, y);
            }
        }
        self.emit_telemetry(true);
    }

    pub fn cancel_capture(&self) {
        {
            let mut sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
            sm.set_capture(CaptureRequest::None);
        }
        self.sync_hook_capture_mode();
        self.sync_reticle();
        self.emit_telemetry(true);
    }

    pub fn start_macro_recording(self: &Arc<Self>) {
        let opts = {
            let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
            let mc = &store.active_profile().macro_config;
            let active = mc.active_macro();
            let mut mode = mc.record_mode;
            let mut target_hwnd = active.captured_window_hwnd;
            let mut target_label = active.captured_window_label.clone();
            #[cfg(windows)]
            if mode == MacroRecordMode::Window
                && !target_hwnd.is_some_and(Win32WindowInspector::is_valid_window)
            {
                mode = MacroRecordMode::Live;
                target_hwnd = None;
                target_label = None;
            }
            let prefix = if store.ui.language == "fr" {
                "Enregistrement".to_string()
            } else {
                "Recording".to_string()
            };
            MacroRecordSessionOptions {
                mode,
                target_hwnd,
                target_label,
                countdown_secs: mc.record_countdown_secs,
                record_delays: mc.record_delays,
                record_mouse_moves: mc.record_mouse_moves,
                append: mc.record_append,
                as_block: mc.record_as_block,
                active_macro_id: Some(mc.active_macro_id.clone()),
                block_name_prefix: Some(prefix),
            }
        };
        let _ = self.start_macro_recording_session(opts);
    }

    pub fn cancel_macro_countdown(&self) {
        let _rl = self
            .record_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.cancel_macro_countdown_locked();
        self.emit_telemetry(true);
    }

    fn cancel_macro_countdown_locked(&self) {
        {
            let mut sess = self.record_session.lock().unwrap_or_else(|p| p.into_inner());
            sess.cancel_countdown.store(true, Ordering::Release);
            sess.countdown_remaining = None;
        }
        let prev = self
            .countdown_handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(h) = prev {
            if h.thread().id() != thread::current().id() {
                let _ = h.join();
            }
        }
        #[cfg(windows)]
        self.hide_rec_border();
    }

    pub fn start_macro_recording_session(
        self: &Arc<Self>,
        mut opts: MacroRecordSessionOptions,
    ) -> Result<TelemetrySnapshot, String> {
        let _rl = self
            .record_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        if self.shutting_down.load(Ordering::Acquire) {
            return Err("application is shutting down".to_string());
        }
        #[cfg(windows)]
        if self
            .hook_thread
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_none()
        {
            return Err("Global input hook unavailable".to_string());
        }
        self.cancel_macro_countdown_locked();
        // Mutual exclusion: stop any running clicker/macro before recording.
        self.stop_all_workers_only();

        // Automatically fall back to Live mode if Window target is missing or stale.
        #[cfg(windows)]
        if opts.mode == MacroRecordMode::Window
            && !opts.target_hwnd.is_some_and(Win32WindowInspector::is_valid_window)
        {
            opts.mode = MacroRecordMode::Live;
            opts.target_hwnd = None;
            opts.target_label = None;
        }

        let (active_macro_id, block_name_prefix, updated_store) = {
            let _save_guard = self.save_lock.lock().unwrap_or_else(|p| p.into_inner());
            let mut store = self.store.lock().unwrap_or_else(|p| p.into_inner());
            let lang_prefix = if store.ui.language == "fr" {
                "Enregistrement"
            } else {
                "Recording"
            };
            let prefix = opts
                .block_name_prefix
                .clone()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or_else(|| lang_prefix.to_string());
            let active_id = {
                let mc = &mut store.active_profile_mut().macro_config;
                mc.record_delays = opts.record_delays;
                mc.record_mouse_moves = opts.record_mouse_moves;
                mc.record_append = opts.append;
                mc.record_as_block = opts.as_block;
                mc.record_mode = opts.mode;
                mc.record_countdown_secs = opts.countdown_secs.min(10);
                if let Some(ref req_id) = opts.active_macro_id {
                    if mc.macros.iter().any(|m| m.id == *req_id) {
                        mc.active_macro_id = req_id.clone();
                    }
                }
                mc.active_macro_id.clone()
            };
            let snap = store.clone();
            drop(store);
            let _ = ProfileStorage::save_atomic(&self.config_path, &snap);
            (active_id, prefix, snap)
        };
        let _ = self.app.emit("cadence:store-updated", &updated_store);

        let cancel_flag = Arc::new(AtomicBool::new(false));
        let countdown = opts.countdown_secs.min(10);
        {
            let mut sess = self.record_session.lock().unwrap_or_else(|p| p.into_inner());
            sess.mode = opts.mode;
            sess.target_hwnd = opts.target_hwnd;
            sess.target_label = opts.target_label.clone();
            sess.target_macro_id = Some(active_macro_id);
            sess.block_name_prefix = block_name_prefix;
            sess.append = opts.append;
            sess.as_block = opts.as_block;
            sess.countdown_remaining = if countdown > 0 { Some(countdown) } else { None };
            sess.cancel_countdown = Arc::clone(&cancel_flag);
        }

        if countdown == 0 {
            self.begin_recording_now(
                opts.mode,
                opts.target_hwnd,
                opts.record_delays,
                opts.record_mouse_moves,
                &cancel_flag,
            );
            return Ok(self.snapshot());
        }

        let rt = Arc::clone(self);
        let mode = opts.mode;
        let target_hwnd = opts.target_hwnd;
        let record_delays = opts.record_delays;
        let record_mouse_moves = opts.record_mouse_moves;
        self.emit_telemetry(true);

        let handle = thread::Builder::new()
            .name("cadence-rec-countdown".to_string())
            .spawn(move || {
                for rem in (1..=countdown).rev() {
                    if cancel_flag.load(Ordering::Acquire) {
                        return;
                    }
                    {
                        let mut sess = rt.record_session.lock().unwrap_or_else(|p| p.into_inner());
                        if cancel_flag.load(Ordering::Acquire) {
                            return;
                        }
                        sess.countdown_remaining = Some(rem);
                    }
                    #[cfg(windows)]
                    {
                        if mode == MacroRecordMode::Window {
                            if let Some(h) = target_hwnd {
                                rt.show_rec_border_window(h);
                            } else {
                                rt.show_rec_border_screen();
                            }
                        } else {
                            rt.show_rec_border_screen();
                        }
                    }
                    rt.emit_telemetry(true);

                    for _ in 0..10 {
                        if cancel_flag.load(Ordering::Acquire) {
                            return;
                        }
                        thread::sleep(Duration::from_millis(100));
                    }
                }
                rt.begin_recording_now(
                    mode,
                    target_hwnd,
                    record_delays,
                    record_mouse_moves,
                    &cancel_flag,
                );
            })
            .ok();
        *self
            .countdown_handle
            .lock()
            .unwrap_or_else(|p| p.into_inner()) = handle;
        Ok(self.snapshot())
    }

    fn begin_recording_now(
        &self,
        mode: MacroRecordMode,
        target_hwnd: Option<isize>,
        record_delays: bool,
        record_mouse_moves: bool,
        cancel_flag: &AtomicBool,
    ) {
        if self.shutting_down.load(Ordering::Acquire) || cancel_flag.load(Ordering::Acquire) {
            return;
        }
        #[cfg(windows)]
        {
            if mode == MacroRecordMode::Window {
                if let Some(h) = target_hwnd {
                    let own = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    let insp = Win32WindowInspector::new(own.own_pid);
                    let is_own = insp
                        .window_info(h)
                        .is_some_and(|info| SafetyPolicy::is_own_window(&info, &own));
                    if !is_own {
                        focus_window(h);
                        thread::sleep(Duration::from_millis(40));
                    }
                }
            }
            if cancel_flag.load(Ordering::Acquire) {
                return;
            }
            if mode == MacroRecordMode::Window {
                if let Some(h) = target_hwnd {
                    self.show_rec_border_window(h);
                } else {
                    self.show_rec_border_screen();
                }
            } else {
                self.show_rec_border_screen();
            }
        }
        {
            let mut sess = self.record_session.lock().unwrap_or_else(|p| p.into_inner());
            if cancel_flag.load(Ordering::Acquire) || self.shutting_down.load(Ordering::Acquire) {
                #[cfg(windows)]
                self.hide_rec_border();
                return;
            }
            sess.countdown_remaining = None;
            let mut rec = self.recorder.lock().unwrap_or_else(|p| p.into_inner());
            rec.start(record_delays, record_mouse_moves);
            self.counters.macro_recording.store(true, Ordering::Release);
        }
        #[cfg(windows)]
        if let Some(ref ht) = *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) {
            ht.set_record_moves(record_mouse_moves);
            ht.set_need_lr_mouse(true);
        }
        self.emit_telemetry(true);
    }

    pub fn stop_macro_recording(&self) -> Vec<MacroStep> {
        let _rl = self
            .record_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.stop_macro_recording_locked()
    }

    fn stop_macro_recording_locked(&self) -> Vec<MacroStep> {
        let (mode, target_hwnd, target_label, target_macro_id, block_name_prefix, append, as_block) = {
            let mut sess = self.record_session.lock().unwrap_or_else(|p| p.into_inner());
            sess.cancel_countdown.store(true, Ordering::Release);
            sess.countdown_remaining = None;
            (
                sess.mode,
                sess.target_hwnd,
                sess.target_label.clone(),
                sess.target_macro_id.take(),
                sess.block_name_prefix.clone(),
                sess.append,
                sess.as_block,
            )
        };
        let prev_cd = self
            .countdown_handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(h) = prev_cd {
            if h.thread().id() != thread::current().id() {
                let _ = h.join();
            }
        }
        self.counters.macro_recording.store(false, Ordering::Release);
        #[cfg(windows)]
        {
            self.hide_rec_border();
            let need_lr = matches!(
                self.trigger_sm
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .capture_mode(),
                CaptureRequest::PickPoint
            );
            if let Some(ref ht) = *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) {
                ht.set_record_moves(false);
                ht.set_need_lr_mouse(need_lr);
            }
        }
        let mut steps = {
            let mut rec = self.recorder.lock().unwrap_or_else(|p| p.into_inner());
            compact_recorded_steps(rec.stop())
        };
        if !steps.is_empty() {
            let _save_guard = self.save_lock.lock().unwrap_or_else(|p| p.into_inner());
            let (updated_store, committed_steps) = {
                let mut store = self.store.lock().unwrap_or_else(|p| p.into_inner());
                let dest_id = target_macro_id
                    .unwrap_or_else(|| store.active_profile().macro_config.active_macro_id.clone());
                let mut final_steps = steps;
                if let Some(script) = store
                    .active_profile_mut()
                    .macro_config
                    .macros
                    .iter_mut()
                    .find(|m| m.id == dest_id)
                {
                    if as_block {
                        // In Replace mode compute block number against an empty list so it starts at 1.
                        let name_basis: &[MacroStep] = if append { &script.steps } else { &[] };
                        let block_name = next_recording_block_name(name_basis, &block_name_prefix);
                        let blk_id = unique_rec_id("blk");
                        let retagged_children: Vec<MacroStep> = final_steps
                            .iter()
                            .enumerate()
                            .map(|(i, s)| retag_step_id(s, format!("{}-{}", blk_id, i + 1)))
                            .collect();
                        let mut block = MacroStep::Group {
                            id: blk_id,
                            name: block_name,
                            steps: retagged_children,
                            repeat: 1,
                            delay_after_ms: 0,
                            enabled: true,
                        };
                        block.sanitize();
                        final_steps = vec![block];
                    } else {
                        final_steps = final_steps
                            .iter()
                            .map(|s| retag_step_id(s, unique_rec_id("rec")))
                            .collect();
                    }

                    if append {
                        script.steps.extend(final_steps.clone());
                    } else {
                        script.steps = final_steps.clone();
                    }
                    if mode == MacroRecordMode::Window && target_hwnd.is_some() {
                        script.captured_window_hwnd = target_hwnd;
                        script.captured_window_label = target_label;
                    } else if mode == MacroRecordMode::Live && !append {
                        script.captured_window_hwnd = None;
                        script.captured_window_label = None;
                    }
                    script.sanitize();
                }
                (store.clone(), final_steps)
            };
            steps = committed_steps;
            let _ = ProfileStorage::save_atomic(&self.config_path, &updated_store);
            let _ = self.app.emit("cadence:store-updated", &updated_store);
        }
        self.emit_telemetry(true);
        steps
    }

    pub fn toggle_module(self: &Arc<Self>, kind: ModuleKind) -> TelemetrySnapshot {
        let _lc = self
            .worker_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let is_running = match kind {
            ModuleKind::Mouse => self.counters.mouse_running.load(Ordering::Acquire),
            ModuleKind::Keyboard => self.counters.keyboard_running.load(Ordering::Acquire),
            ModuleKind::Macro => self.counters.macro_running.load(Ordering::Acquire),
        };
        if is_running {
            self.stop_module_locked(kind);
        } else {
            self.start_module_locked(kind);
        }
        self.snapshot()
    }

    pub fn start_module(self: &Arc<Self>, kind: ModuleKind) {
        let _lc = self
            .worker_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.start_module_locked(kind);
    }

    fn start_module_locked(self: &Arc<Self>, kind: ModuleKind) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        if kind == ModuleKind::Macro {
            let busy_rec = self.counters.macro_recording.load(Ordering::Acquire)
                || self
                    .record_session
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .countdown_remaining
                    .is_some();
            if busy_rec {
                return;
            }
        }
        self.stop_module_locked(kind);
        match kind {
            ModuleKind::Mouse => self.spawn_mouse_worker(),
            ModuleKind::Keyboard => self.spawn_keyboard_worker(),
            ModuleKind::Macro => self.spawn_macro_worker(),
        }
        self.emit_telemetry(true);
    }

    pub fn request_stop_all_nonblocking(&self) {
        self.counters.mouse_running.store(false, Ordering::Release);
        self.counters.keyboard_running.store(false, Ordering::Release);
        self.counters.macro_running.store(false, Ordering::Release);
        if let Ok(g) = self.mouse_worker.lock() {
            if let Some(ref w) = *g {
                w.request_stop();
            }
        }
        if let Ok(g) = self.keyboard_worker.lock() {
            if let Some(ref w) = *g {
                w.request_stop();
            }
        }
        if let Ok(g) = self.macro_worker.lock() {
            if let Some(ref w) = *g {
                w.request_stop();
            }
        }
    }

    pub fn stop_module(&self, kind: ModuleKind) {
        let _lc = self
            .worker_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.stop_module_locked(kind);
    }

    fn stop_module_locked(&self, kind: ModuleKind) {
        match kind {
            ModuleKind::Mouse => {
                self.counters.mouse_running.store(false, Ordering::Release);
                let worker = self.mouse_worker.lock().unwrap_or_else(|p| p.into_inner()).take();
                if let Some(w) = worker {
                    w.join();
                }
            }
            ModuleKind::Keyboard => {
                self.counters.keyboard_running.store(false, Ordering::Release);
                let worker = self
                    .keyboard_worker
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .take();
                if let Some(w) = worker {
                    w.join();
                }
            }
            ModuleKind::Macro => {
                self.counters.macro_running.store(false, Ordering::Release);
                let worker = self.macro_worker.lock().unwrap_or_else(|p| p.into_inner()).take();
                if let Some(w) = worker {
                    w.join();
                }
                *self.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()) = None;
                if self.should_emit_to_webview() {
                    let _ = self.app.emit("cadence:macro-step", Option::<usize>::None);
                }
            }
        }
        if !self.counters.mouse_running.load(Ordering::Relaxed)
            && !self.counters.keyboard_running.load(Ordering::Relaxed)
            && !self.counters.macro_running.load(Ordering::Relaxed)
        {
            self.set_guard(GuardStatus::Clear);
        }
        self.emit_telemetry(true);
    }

    fn stop_all_workers_only(&self) {
        self.request_stop_all_nonblocking();
        let _lc = self
            .worker_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.stop_module_locked(ModuleKind::Mouse);
        self.stop_module_locked(ModuleKind::Keyboard);
        self.stop_module_locked(ModuleKind::Macro);
    }

    pub fn stop_all(&self) {
        self.stop_all_workers_only();
        let _rl = self
            .record_lifecycle_lock
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        self.cancel_macro_countdown_locked();
        if self.counters.macro_recording.load(Ordering::Acquire) {
            let _ = self.stop_macro_recording_locked();
        }
        self.set_guard(GuardStatus::Clear);
        self.emit_telemetry(true);
    }

    fn spawn_mouse_worker(self: &Arc<Self>) {
        let rt = Arc::clone(self);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let flag_clone = Arc::clone(&stop_flag);
        let stop_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let sig_clone = Arc::clone(&stop_signal);
        self.counters.mouse_running.store(true, Ordering::Release);

        let handle = thread::Builder::new()
            .name("cadence-mouse-worker".to_string())
            .spawn(move || {
                #[cfg(windows)]
                let _timer_guard = Win32TimerGuard::acquire();
                #[cfg(windows)]
                let injector = Win32InputInjector;
                #[cfg(windows)]
                let full_inspector = Win32WindowInspector::new(std::process::id());
                #[cfg(windows)]
                let light_inspector = Win32WindowInspector::new_light(std::process::id());

                let mut rng = XorShift64Rng::new(rt.now_ms().wrapping_add(0x1337_CAFE));
                let start_ms = rt.now_ms();
                let initial_stop = {
                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                    s.active_profile().mouse.stop_condition
                };
                let mut limits = LimitTracker::new(initial_stop, start_ms);
                #[cfg(windows)]
                let mut held_mouse: Option<HeldMouse> = None;

                while !flag_clone.load(Ordering::Acquire) {
                    let (cfg, target, own) = {
                        let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                        let p = s.active_profile();
                        let o = rt.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                        (p.mouse.clone(), p.target_window.clone(), o)
                    };

                    if limits.is_reached(rt.now_ms()) {
                        break;
                    }

                    #[cfg(windows)]
                    let inspector = if target.enabled {
                        &full_inspector
                    } else {
                        &light_inspector
                    };

                    #[cfg(windows)]
                    let outcome = {
                        let use_bg_hold = matches!(cfg.position_mode, PositionMode::Fixed { .. })
                            && cfg.fixed_click_mode == FixedClickMode::Background;
                        if cfg.click_kind == crate::models::ClickKind::Hold {
                            let same_held = match &held_mouse {
                                Some(HeldMouse::Background(h)) => {
                                    use_bg_hold && h.button == cfg.button
                                }
                                Some(HeldMouse::SendInput(b)) => !use_bg_hold && *b == cfg.button,
                                None => false,
                            };
                            if !same_held {
                                if let Some(prev_btn) =
                                    release_held_mouse(&injector, held_mouse.take())
                                {
                                    rt.emit_hold_state(
                                        "mouse",
                                        mouse_button_to_code(prev_btn),
                                        None,
                                        false,
                                    );
                                }
                                if use_bg_hold {
                                    if let PositionMode::Fixed { x, y } = cfg.position_mode {
                                        let target_root =
                                            if target.enabled { target.hwnd } else { None };
                                        let dest = target_root
                                            .and_then(|h| inspector.window_info(h))
                                            .or_else(|| inspector.window_at_point(x, y));
                                        match SafetyPolicy::check_background_mouse_action(
                                            dest.as_ref(),
                                            &target,
                                            &own,
                                        ) {
                                            Ok(()) => {
                                                match injector.post_background_mouse_down(
                                                    target_root,
                                                    x,
                                                    y,
                                                    cfg.button,
                                                ) {
                                                    Ok(handle) => {
                                                        held_mouse =
                                                            Some(HeldMouse::Background(handle));
                                                        rt.emit_hold_state(
                                                            "mouse",
                                                            mouse_button_to_code(cfg.button),
                                                            None,
                                                            true,
                                                        );
                                                        TickOutcome::Executed
                                                    }
                                                    Err(
                                                        crate::core::traits::InputError::TargetNotFound,
                                                    ) => TickOutcome::GuardBlocked(
                                                        GuardStatus::TargetWindowLost,
                                                    ),
                                                    Err(_) => TickOutcome::GuardBlocked(
                                                        GuardStatus::BlockedUipi,
                                                    ),
                                                }
                                            }
                                            Err(g) => TickOutcome::GuardBlocked(g),
                                        }
                                    } else {
                                        TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost)
                                    }
                                } else {
                                    let out = execute_mouse_tick(
                                        &cfg,
                                        &target,
                                        &own,
                                        &injector,
                                        inspector,
                                        |_| {},
                                    );
                                    if out == TickOutcome::Executed {
                                        held_mouse = Some(HeldMouse::SendInput(cfg.button));
                                        rt.emit_hold_state(
                                            "mouse",
                                            mouse_button_to_code(cfg.button),
                                            None,
                                            true,
                                        );
                                    }
                                    out
                                }
                            } else if use_bg_hold {
                                if let PositionMode::Fixed { x, y } = cfg.position_mode {
                                    let target_root =
                                        if target.enabled { target.hwnd } else { None };
                                    let dest = target_root
                                        .and_then(|h| inspector.window_info(h))
                                        .or_else(|| inspector.window_at_point(x, y));
                                    match SafetyPolicy::check_background_mouse_action(
                                        dest.as_ref(),
                                        &target,
                                        &own,
                                    ) {
                                        Ok(()) => TickOutcome::Executed,
                                        Err(g) => {
                                            if let Some(prev_btn) =
                                                release_held_mouse(&injector, held_mouse.take())
                                            {
                                                rt.emit_hold_state(
                                                    "mouse",
                                                    mouse_button_to_code(prev_btn),
                                                    None,
                                                    false,
                                                );
                                            }
                                            TickOutcome::GuardBlocked(g)
                                        }
                                    }
                                } else {
                                    if let Some(prev_btn) =
                                        release_held_mouse(&injector, held_mouse.take())
                                    {
                                        rt.emit_hold_state(
                                            "mouse",
                                            mouse_button_to_code(prev_btn),
                                            None,
                                            false,
                                        );
                                    }
                                    TickOutcome::GuardBlocked(GuardStatus::TargetWindowLost)
                                }
                            } else {
                                let fg = inspector.foreground_window();
                                let cw = match cfg.position_mode {
                                    PositionMode::FollowCursor => inspector
                                        .cursor_position()
                                        .and_then(|(x, y)| inspector.window_at_point(x, y)),
                                    PositionMode::Fixed { x, y } => inspector.window_at_point(x, y),
                                };
                                match SafetyPolicy::check_mouse_action(
                                    fg.as_ref(),
                                    cw.as_ref(),
                                    None,
                                    &target,
                                    &own,
                                ) {
                                    Ok(()) => TickOutcome::Executed,
                                    Err(g) => {
                                        if let Some(prev_btn) =
                                            release_held_mouse(&injector, held_mouse.take())
                                        {
                                            rt.emit_hold_state(
                                                "mouse",
                                                mouse_button_to_code(prev_btn),
                                                None,
                                                false,
                                            );
                                        }
                                        TickOutcome::GuardBlocked(g)
                                    }
                                }
                            }
                        } else {
                            if let Some(prev_btn) =
                                release_held_mouse(&injector, held_mouse.take())
                            {
                                rt.emit_hold_state(
                                    "mouse",
                                    mouse_button_to_code(prev_btn),
                                    None,
                                    false,
                                );
                            }
                            let sig_sleep = Arc::clone(&sig_clone);
                            let flag_sleep = Arc::clone(&flag_clone);
                            execute_mouse_tick(
                                &cfg,
                                &target,
                                &own,
                                &injector,
                                inspector,
                                |ms| {
                                    let _ = sleep_hybrid_interruptible(
                                        Duration::from_millis(ms),
                                        &sig_sleep,
                                        &flag_sleep,
                                    );
                                },
                            )
                        }
                    };
                    #[cfg(not(windows))]
                    let outcome = TickOutcome::Executed;

                    if flag_clone.load(Ordering::Acquire) {
                        break;
                    }

                    match outcome {
                        TickOutcome::Executed => {
                            rt.set_guard(GuardStatus::Clear);
                            if cfg.click_kind != crate::models::ClickKind::Hold {
                                rt.counters.mouse_clicks.fetch_add(1, Ordering::Relaxed);
                                limits.record_op();
                                let code = match cfg.button {
                                    MouseButtonKind::Left => "left",
                                    MouseButtonKind::Right => "right",
                                    MouseButtonKind::Middle => "middle",
                                };
                                rt.emit_pulse("mouse", code, None);
                            }
                            rt.emit_telemetry(false);
                        }
                        TickOutcome::GuardBlocked(reason) => {
                            rt.set_guard(reason);
                            if !sleep_hybrid_interruptible(
                                Duration::from_millis(80),
                                &sig_clone,
                                &flag_clone,
                            ) {
                                break;
                            }
                            continue;
                        }
                    }

                    let base_ms = effective_interval_ms(cfg.rate_mode, cfg.cps, cfg.interval_ms);
                    let wait_ms = if cfg.click_kind == crate::models::ClickKind::Hold {
                        40
                    } else {
                        compute_jittered_interval_ms(
                            base_ms,
                            cfg.jitter_enabled,
                            cfg.jitter_ms,
                            &mut rng,
                        )
                    };

                    if !sleep_hybrid_interruptible(
                        Duration::from_millis(wait_ms),
                        &sig_clone,
                        &flag_clone,
                    ) {
                        break;
                    }
                }

                #[cfg(windows)]
                if let Some(prev_btn) = release_held_mouse(&injector, held_mouse.take()) {
                    rt.emit_hold_state("mouse", mouse_button_to_code(prev_btn), None, false);
                }

                rt.counters.mouse_running.store(false, Ordering::Release);
                rt.emit_telemetry(true);
            })
            .ok();

        *self.mouse_worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(WorkerHandle {
            stop_flag,
            stop_signal,
            handle,
        });
    }

    fn spawn_keyboard_worker(self: &Arc<Self>) {
        let rt = Arc::clone(self);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let flag_clone = Arc::clone(&stop_flag);
        let stop_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let sig_clone = Arc::clone(&stop_signal);
        self.counters.keyboard_running.store(true, Ordering::Release);

        let handle = thread::Builder::new()
            .name("cadence-keyboard-worker".to_string())
            .spawn(move || {
                #[cfg(windows)]
                let _timer_guard = Win32TimerGuard::acquire();
                #[cfg(windows)]
                let injector = Win32InputInjector;
                #[cfg(windows)]
                let full_inspector = Win32WindowInspector::new(std::process::id());
                #[cfg(windows)]
                let light_inspector = Win32WindowInspector::new_light(std::process::id());

                let mut rng = XorShift64Rng::new(rt.now_ms().wrapping_add(0xBEEF_1234));
                let start_ms = rt.now_ms();
                let initial_stop = {
                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                    s.active_profile().keyboard.stop_condition
                };
                let mut limits = LimitTracker::new(initial_stop, start_ms);
                let mut held_vk: Option<u16> = None;

                while !flag_clone.load(Ordering::Acquire) {
                    let (cfg, target, own) = {
                        let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                        let p = s.active_profile();
                        let o = rt.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                        (p.keyboard.clone(), p.target_window.clone(), o)
                    };

                    if limits.is_reached(rt.now_ms()) {
                        break;
                    }

                    #[cfg(windows)]
                    let inspector = if target.enabled {
                        &full_inspector
                    } else {
                        &light_inspector
                    };

                    #[cfg(windows)]
                    let outcome = {
                        if cfg.press_mode == KeyPressMode::Hold {
                            if held_vk != Some(cfg.target_vk) {
                                if let Some(prev) = held_vk.take() {
                                    let _ = injector.send_key_up(
                                        prev,
                                        crate::core::timing::is_extended_vk(prev),
                                    );
                                    rt.emit_hold_state("key", &vk_to_label(prev), Some(prev), false);
                                }
                                let out = execute_keyboard_tick(
                                    &cfg,
                                    &target,
                                    &own,
                                    &injector,
                                    inspector,
                                    |_| {},
                                );
                                if out == TickOutcome::Executed {
                                    held_vk = Some(cfg.target_vk);
                                    rt.emit_hold_state(
                                        "key",
                                        &vk_to_label(cfg.target_vk),
                                        Some(cfg.target_vk),
                                        true,
                                    );
                                }
                                out
                            } else {
                                match SafetyPolicy::check_keyboard_action(
                                    inspector.foreground_window().as_ref(),
                                    &target,
                                    &own,
                                ) {
                                    Ok(()) => TickOutcome::Executed,
                                    Err(g) => {
                                        if let Some(prev) = held_vk.take() {
                                            let _ = injector.send_key_up(
                                                prev,
                                                crate::core::timing::is_extended_vk(prev),
                                            );
                                            rt.emit_hold_state(
                                                "key",
                                                &vk_to_label(prev),
                                                Some(prev),
                                                false,
                                            );
                                        }
                                        TickOutcome::GuardBlocked(g)
                                    }
                                }
                            }
                        } else {
                            if let Some(prev) = held_vk.take() {
                                let _ = injector.send_key_up(
                                    prev,
                                    crate::core::timing::is_extended_vk(prev),
                                );
                                rt.emit_hold_state("key", &vk_to_label(prev), Some(prev), false);
                            }
                            let sig_sleep = Arc::clone(&sig_clone);
                            let flag_sleep = Arc::clone(&flag_clone);
                            execute_keyboard_tick(
                                &cfg,
                                &target,
                                &own,
                                &injector,
                                inspector,
                                |ms| {
                                    let _ = sleep_hybrid_interruptible(
                                        Duration::from_millis(ms),
                                        &sig_sleep,
                                        &flag_sleep,
                                    );
                                },
                            )
                        }
                    };
                    #[cfg(not(windows))]
                    let outcome = TickOutcome::Executed;

                    if flag_clone.load(Ordering::Acquire) {
                        break;
                    }

                    match outcome {
                        TickOutcome::Executed => {
                            rt.set_guard(GuardStatus::Clear);
                            if cfg.press_mode != KeyPressMode::Hold {
                                rt.counters.keyboard_presses.fetch_add(1, Ordering::Relaxed);
                                limits.record_op();
                                rt.emit_pulse("key", &cfg.target_label, Some(cfg.target_vk));
                            }
                            rt.emit_telemetry(false);
                        }
                        TickOutcome::GuardBlocked(reason) => {
                            rt.set_guard(reason);
                            if !sleep_hybrid_interruptible(
                                Duration::from_millis(80),
                                &sig_clone,
                                &flag_clone,
                            ) {
                                break;
                            }
                            continue;
                        }
                    }

                    let base_ms = effective_interval_ms(cfg.rate_mode, cfg.kps, cfg.interval_ms);
                    let wait_ms = if cfg.press_mode == KeyPressMode::Hold {
                        40
                    } else {
                        compute_jittered_interval_ms(
                            base_ms,
                            cfg.jitter_enabled,
                            cfg.jitter_ms,
                            &mut rng,
                        )
                    };

                    if !sleep_hybrid_interruptible(
                        Duration::from_millis(wait_ms),
                        &sig_clone,
                        &flag_clone,
                    ) {
                        break;
                    }
                }

                #[cfg(windows)]
                if let Some(prev) = held_vk {
                    let _ = injector.send_key_up(
                        prev,
                        crate::core::timing::is_extended_vk(prev),
                    );
                    rt.emit_hold_state("key", &vk_to_label(prev), Some(prev), false);
                }

                rt.counters.keyboard_running.store(false, Ordering::Release);
                rt.emit_telemetry(true);
            })
            .ok();

        *self.keyboard_worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(WorkerHandle {
            stop_flag,
            stop_signal,
            handle,
        });
    }

    fn spawn_macro_worker(self: &Arc<Self>) {
        let rt = Arc::clone(self);
        let stop_flag = Arc::new(AtomicBool::new(false));
        let flag_clone = Arc::clone(&stop_flag);
        let stop_signal = Arc::new((Mutex::new(false), Condvar::new()));
        let sig_clone = Arc::clone(&stop_signal);
        self.counters.macro_running.store(true, Ordering::Release);

        let handle = thread::Builder::new()
            .name("cadence-macro-worker".to_string())
            .spawn(move || {
                #[cfg(windows)]
                let _timer_guard = Win32TimerGuard::acquire();
                #[cfg(windows)]
                let injector = Win32InputInjector;

                let (script, target) = {
                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                    let p = s.active_profile();
                    (
                        p.macro_config.active_macro().clone(),
                        p.target_window.clone(),
                    )
                };

                #[cfg(windows)]
                let inspector = if target.enabled {
                    Win32WindowInspector::new(std::process::id())
                } else {
                    Win32WindowInspector::new_light(std::process::id())
                };

                // If Direct playback starts from GUI Play with a locked target window,
                // bring that target window to the foreground so playback begins immediately.
                #[cfg(windows)]
                if script.replay_target == MacroReplayTarget::Direct && target.enabled {
                    if let Some(h) = target.hwnd {
                        if Win32WindowInspector::is_valid_window(h) {
                            let own = rt.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                            let is_own = inspector
                                .window_info(h)
                                .is_some_and(|info| SafetyPolicy::is_own_window(&info, &own));
                            if !is_own {
                                focus_window(h);
                                thread::sleep(Duration::from_millis(35));
                            }
                        }
                    }
                }

                if script.steps.is_empty() {
                    rt.counters.macro_running.store(false, Ordering::Release);
                    rt.emit_telemetry(true);
                    return;
                }

                let mut cycle: u32 = 0;
                let mut macro_rng = XorShift64Rng::new(rt.now_ms().wrapping_add(0xCAFE_BABE));
                #[cfg(windows)]
                let tracking = TrackingInjector::new(&injector);
                'outer: loop {
                    if flag_clone.load(Ordering::Acquire) {
                        break;
                    }
                    let own = rt.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    let mut did_work_or_sleep = false;

                    for (idx, step) in script.steps.iter().enumerate() {
                        if flag_clone.load(Ordering::Acquire) {
                            break 'outer;
                        }
                        if !step.is_enabled() {
                            continue;
                        }
                        *rt.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()) = Some(idx);
                        // Throttle step-highlight IPC to max 30 Hz so 0ms Loop macros cannot flood WebView2.
                        if rt.should_emit_to_webview() {
                            let now_step = rt.now_ms();
                            let prev_step = rt
                                .counters
                                .last_macro_step_emit_ms
                                .load(Ordering::Relaxed);
                            if now_step.saturating_sub(prev_step) >= 33 {
                                rt.counters
                                    .last_macro_step_emit_ms
                                    .store(now_step, Ordering::Relaxed);
                                let _ = rt.app.emit("cadence:macro-step", Some(idx));
                            }
                        }

                        loop {
                            if flag_clone.load(Ordering::Acquire) {
                                break 'outer;
                            }
                            let mut slept_in_step = false;
                            let mut pulsed_in_step = false;
                            #[cfg(windows)]
                            let out = {
                                let sig_sleep = Arc::clone(&sig_clone);
                                let flag_sleep = Arc::clone(&flag_clone);
                                let flag_stop = Arc::clone(&flag_clone);
                                let jitter_on = script.jitter_enabled;
                                let jitter_ms = script.jitter_ms;
                                let exec_ctx = MacroExecContext {
                                    replay_target: script.replay_target,
                                    captured_hwnd: script.captured_window_hwnd,
                                };
                                execute_macro_step_with_pulse(
                                    step,
                                    script.speed_multiplier,
                                    exec_ctx,
                                    &target,
                                    &own,
                                    &tracking,
                                    &inspector,
                                    |ms| {
                                        slept_in_step = true;
                                        let capped_jitter = jitter_ms.min(ms / 2);
                                        let wait = compute_jittered_interval_ms(
                                            ms,
                                            jitter_on,
                                            capped_jitter,
                                            &mut macro_rng,
                                        );
                                        let _ = sleep_hybrid_interruptible(
                                            Duration::from_millis(wait),
                                            &sig_sleep,
                                            &flag_sleep,
                                        );
                                    },
                                    || flag_stop.load(Ordering::Acquire),
                                    |leaf| {
                                        pulsed_in_step = true;
                                        match leaf {
                                            MacroStep::MouseClick { button, .. } => {
                                                let code = match button {
                                                    MouseButtonKind::Left => "left",
                                                    MouseButtonKind::Right => "right",
                                                    MouseButtonKind::Middle => "middle",
                                                };
                                                rt.emit_pulse("mouse", code, None);
                                            }
                                            MacroStep::KeyTap { vk, label, .. }
                                            | MacroStep::KeyDown { vk, label, .. } => {
                                                rt.emit_pulse("key", label, Some(*vk));
                                            }
                                            _ => {}
                                        }
                                    },
                                )
                            };
                            #[cfg(not(windows))]
                            let out = TickOutcome::Executed;

                            if slept_in_step || pulsed_in_step {
                                did_work_or_sleep = true;
                            }

                            if flag_clone.load(Ordering::Acquire) {
                                break 'outer;
                            }

                            match out {
                                TickOutcome::Executed => {
                                    rt.set_guard(GuardStatus::Clear);
                                    rt.emit_telemetry(false);
                                    break;
                                }
                                TickOutcome::GuardBlocked(reason) => {
                                    // Never keep keys or mouse buttons held down while blocked on a guard.
                                    #[cfg(windows)]
                                    tracking.release_all_held();
                                    rt.set_guard(reason);
                                    if rt.should_emit_to_webview() {
                                        let _ = rt.app.emit("cadence:macro-step", Some(idx));
                                    }
                                    if !sleep_hybrid_interruptible(
                                        Duration::from_millis(100),
                                        &sig_clone,
                                        &flag_clone,
                                    ) {
                                        break 'outer;
                                    }
                                }
                            }
                        }
                    }

                    cycle = cycle.saturating_add(1);
                    rt.counters.macro_cycles.fetch_add(1, Ordering::Relaxed);
                    match script.repeat_mode {
                        MacroRepeatMode::Once => break,
                        MacroRepeatMode::Count(n) if cycle >= n.max(1) => break,
                        _ => {
                            // Prevent 100% CPU spin on all-muted / empty-group Loop macros.
                            if !did_work_or_sleep
                                && !sleep_hybrid_interruptible(
                                    Duration::from_millis(50),
                                    &sig_clone,
                                    &flag_clone,
                                )
                            {
                                break 'outer;
                            }
                        }
                    }
                }

                // Release ALL keys and mouse buttons still held (including inside Group blocks, chords, or stopped delays).
                #[cfg(windows)]
                tracking.release_all_held();

                *rt.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()) = None;
                if rt.should_emit_to_webview() {
                    let _ = rt.app.emit("cadence:macro-step", Option::<usize>::None);
                }
                rt.counters.macro_running.store(false, Ordering::Release);
                rt.emit_telemetry(true);
            })
            .ok();

        *self.macro_worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(WorkerHandle {
            stop_flag,
            stop_signal,
            handle,
        });
    }

    pub fn apply_window_settings(self: &Arc<Self>) {
        let ui = self
            .store
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ui
            .clone();
        let app = self.app.clone();
        let aot = ui.always_on_top;
        let _ = self.app.run_on_main_thread(move || {
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.set_always_on_top(aot);
            }
        });
        self.apply_hud(&ui.hud);
        self.sync_reticle();
    }

    #[cfg(windows)]
    fn build_hud_view_state(&self, hud: &HudConfig, snap: &TelemetrySnapshot) -> HudViewState {
        let (target_locked, hotkey_label) = {
            let s = self.store.lock().unwrap_or_else(|p| p.into_inner());
            let p = s.active_profile();
            (
                p.target_window.enabled,
                p.mouse
                    .hotkey
                    .as_ref()
                    .map(|h| h.label.clone())
                    .unwrap_or_else(|| "--".to_string()),
            )
        };
        let rate_text = if snap.mouse_running {
            format!("{:.1} CPS", snap.effective_mouse_cps)
        } else if snap.keyboard_running {
            format!("{:.1} KPS", snap.effective_keyboard_kps)
        } else {
            "0.0 CPS".to_string()
        };
        let target_label = if target_locked && !snap.target_window_label.is_empty() {
            snap.target_window_label.clone()
        } else {
            "All windows".to_string()
        };
        HudViewState {
            visible: hud.visible,
            click_through: hud.click_through,
            corner: hud.corner,
            custom_x: hud.custom_x,
            custom_y: hud.custom_y,
            show_rate: hud.show_rate,
            show_count: hud.show_count,
            show_target: hud.show_target,
            profile_name: snap.active_profile_name.clone(),
            mouse_running: snap.mouse_running,
            keyboard_running: snap.keyboard_running,
            macro_running: snap.macro_running,
            guard: snap.guard,
            rate_text,
            ops_count: snap.mouse_clicks + snap.keyboard_presses,
            target_label,
            target_locked,
            hotkey_label,
        }
    }

    #[cfg(windows)]
    pub fn sync_native_hud(&self, snap: Option<&TelemetrySnapshot>) {
        if self.shutting_down.load(Ordering::Acquire) {
            return;
        }
        let has_hud = self
            .native_hud
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_some();
        if !has_hud {
            return;
        }
        let hud_cfg = self
            .store
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ui
            .hud
            .clone();
        let owned_snap;
        let snap_ref = match snap {
            Some(s) => s,
            None => {
                owned_snap = self.snapshot();
                &owned_snap
            }
        };
        let view = self.build_hud_view_state(&hud_cfg, snap_ref);
        if let Some(ref hud) = *self.native_hud.lock().unwrap_or_else(|p| p.into_inner()) {
            hud.update(view);
        }
    }

    /// On Windows, uses a pure-Win32 layered HUD window (~0.5 MB, 0% idle CPU, no second WebView2).
    /// Non-Windows targets keep the lazy WebView2 HUD window fallback.
    pub fn apply_hud(self: &Arc<Self>, hud: &HudConfig) {
        #[cfg(windows)]
        {
            if self.shutting_down.load(Ordering::Acquire) || !hud.visible {
                self.remove_own_hwnd("hud");
                let old = self
                    .native_hud
                    .lock()
                    .unwrap_or_else(|p| p.into_inner())
                    .take();
                if let Some(mut h) = old {
                    h.shutdown();
                }
                return;
            }
            let snap = self.snapshot();
            let view = self.build_hud_view_state(hud, &snap);
            let mut guard = self.native_hud.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(ref existing) = *guard {
                existing.update(view);
            } else {
                let rt_hwnd = Arc::clone(self);
                let on_hwnd: Arc<dyn Fn(Option<isize>) + Send + Sync> = Arc::new(move |h| {
                    if let Some(raw) = h {
                        rt_hwnd.set_own_hwnd("hud", raw);
                    } else {
                        rt_hwnd.remove_own_hwnd("hud");
                    }
                });
                let rt_moved = Arc::clone(self);
                let move_seq = Arc::new(AtomicU64::new(0));
                let on_moved: Arc<dyn Fn(i32, i32) + Send + Sync> = Arc::new(move |x, y| {
                    let seq = move_seq.fetch_add(1, Ordering::SeqCst) + 1;
                    let seq_check = Arc::clone(&move_seq);
                    let rt_save = Arc::clone(&rt_moved);
                    std::thread::spawn(move || {
                        let _save_guard =
                            rt_save.save_lock.lock().unwrap_or_else(|p| p.into_inner());
                        if seq != seq_check.load(Ordering::SeqCst) {
                            return;
                        }
                        let updated = {
                            let mut s = rt_save.store.lock().unwrap_or_else(|p| p.into_inner());
                            s.ui.hud.corner = crate::models::HudCorner::Custom;
                            s.ui.hud.custom_x = Some(x);
                            s.ui.hud.custom_y = Some(y);
                            s.sanitize();
                            s.clone()
                        };
                        let _ =
                            ProfileStorage::save_atomic_sanitized(&rt_save.config_path, &updated);
                        if seq == seq_check.load(Ordering::SeqCst) && rt_save.should_emit_to_webview()
                        {
                            let _ = rt_save.app.emit("cadence:store-updated", &updated);
                        }
                    });
                });
                *guard = Some(NativeHudOverlay::start(view, on_hwnd, on_moved));
            }
        }
        #[cfg(not(windows))]
        {
            let hud_cfg = hud.clone();
            let app = self.app.clone();

            let _ = self.app.run_on_main_thread(move || {
                if !hud_cfg.visible {
                    if let Some(existing) = app.get_webview_window("hud") {
                        let _ = existing.destroy();
                    }
                    return;
                }

                let hud_win = match app.get_webview_window("hud") {
                    Some(w) => w,
                    None => match WebviewWindowBuilder::new(
                        &app,
                        "hud",
                        WebviewUrl::App("index.html#hud".into()),
                    )
                    .title("Cadence HUD")
                    .inner_size(244.0, 92.0)
                    .decorations(false)
                    .transparent(true)
                    .always_on_top(true)
                    .skip_taskbar(true)
                    .resizable(false)
                    .maximizable(false)
                    .focused(false)
                    .focusable(false)
                    .shadow(false)
                    .visible(false)
                    .build()
                    {
                        Ok(w) => w,
                        Err(_) => return,
                    },
                };

                let _ = hud_win.set_ignore_cursor_events(hud_cfg.click_through);
                let _ = hud_win.show();
            });
        }
    }

    pub fn shutdown(&self) {
        if self.shutting_down.swap(true, Ordering::AcqRel) {
            return;
        }
        self.dispatcher_stop.store(true, Ordering::Release);
        #[cfg(windows)]
        {
            let hook = self
                .hook_thread
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
            if let Some(mut ht) = hook {
                ht.stop();
            }
        }
        // Join dispatcher BEFORE stopping workers so it can never spawn a new worker mid-shutdown.
        let disp = self
            .dispatcher_handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(h) = disp {
            let _ = h.join();
        }
        self.cancel_macro_countdown();
        self.request_stop_all_nonblocking();
        {
            let _lc = self
                .worker_lifecycle_lock
                .lock()
                .unwrap_or_else(|p| p.into_inner());
            self.stop_module_locked(ModuleKind::Mouse);
            self.stop_module_locked(ModuleKind::Keyboard);
            self.stop_module_locked(ModuleKind::Macro);
        }
        #[cfg(windows)]
        {
            let ret = self
                .reticle
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
            if let Some(mut r) = ret {
                r.shutdown();
            }
            let border = self
                .rec_border
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
            if let Some(mut b) = border {
                b.shutdown();
            }
            let hud = self
                .native_hud
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .take();
            if let Some(mut h) = hud {
                h.shutdown();
            }
        }
    }

    pub fn validate_binding_conflict(&self, slot: &str, binding: &HotkeyBinding) -> Option<String> {
        let s = self.store.lock().unwrap_or_else(|p| p.into_inner());
        let p = s.active_profile();
        let pairs: [(&str, Option<&HotkeyBinding>); 5] = [
            ("mouse", p.mouse.hotkey.as_ref()),
            ("keyboard", p.keyboard.hotkey.as_ref()),
            ("macro_play", p.macro_config.play_hotkey.as_ref()),
            ("macro_record", p.macro_config.record_hotkey.as_ref()),
            ("panic", s.ui.panic_hotkey.as_ref()),
        ];
        for (name, existing) in pairs {
            if name != slot {
                if let Some(ex) = existing {
                    if ex.matches_event(
                        binding.vk,
                        binding.ctrl,
                        binding.alt,
                        binding.shift,
                        binding.is_mouse,
                    ) {
                        return Some(name.to_string());
                    }
                }
            }
        }
        None
    }
}

fn mouse_button_to_code(button: MouseButtonKind) -> &'static str {
    match button {
        MouseButtonKind::Left => "left",
        MouseButtonKind::Right => "right",
        MouseButtonKind::Middle => "middle",
    }
}

#[cfg(windows)]
enum HeldMouse {
    SendInput(MouseButtonKind),
    Background(BackgroundHoldHandle),
}

#[cfg(windows)]
fn release_held_mouse(
    injector: &Win32InputInjector,
    held: Option<HeldMouse>,
) -> Option<MouseButtonKind> {
    match held {
        Some(HeldMouse::SendInput(btn)) => {
            let _ = injector.send_mouse_up(btn);
            Some(btn)
        }
        Some(HeldMouse::Background(handle)) => {
            let btn = handle.button;
            let _ = injector.post_background_mouse_up(handle);
            Some(btn)
        }
        None => None,
    }
}

#[cfg(windows)]
struct TrackingInjector<'a> {
    inner: &'a Win32InputInjector,
    held_fg: Mutex<Vec<(u16, bool)>>,
    held_bg: Mutex<Vec<(isize, u16, bool)>>,
    held_mouse_fg: Mutex<Vec<MouseButtonKind>>,
    held_mouse_bg: Mutex<Vec<BackgroundHoldHandle>>,
}

#[cfg(windows)]
impl<'a> TrackingInjector<'a> {
    fn new(inner: &'a Win32InputInjector) -> Self {
        Self {
            inner,
            held_fg: Mutex::new(Vec::new()),
            held_bg: Mutex::new(Vec::new()),
            held_mouse_fg: Mutex::new(Vec::new()),
            held_mouse_bg: Mutex::new(Vec::new()),
        }
    }

    fn release_all_held(&self) {
        let m_bg: Vec<BackgroundHoldHandle> = std::mem::take(
            &mut *self.held_mouse_bg.lock().unwrap_or_else(|p| p.into_inner()),
        );
        for handle in m_bg.into_iter().rev() {
            let _ = self.inner.post_background_mouse_up(handle);
        }
        let m_fg: Vec<MouseButtonKind> = std::mem::take(
            &mut *self.held_mouse_fg.lock().unwrap_or_else(|p| p.into_inner()),
        );
        for btn in m_fg.into_iter().rev() {
            let _ = self.inner.send_mouse_up(btn);
        }
        let bg: Vec<(isize, u16, bool)> = std::mem::take(
            &mut *self.held_bg.lock().unwrap_or_else(|p| p.into_inner()),
        );
        for (hwnd, vk, ext) in bg.into_iter().rev() {
            let _ = self.inner.post_background_key_up(hwnd, vk, ext);
        }
        let fg: Vec<(u16, bool)> = std::mem::take(
            &mut *self.held_fg.lock().unwrap_or_else(|p| p.into_inner()),
        );
        for (vk, ext) in fg.into_iter().rev() {
            let _ = self.inner.send_key_up(vk, ext);
        }
    }
}

#[cfg(windows)]
impl<'a> Drop for TrackingInjector<'a> {
    fn drop(&mut self) {
        self.release_all_held();
    }
}

#[cfg(windows)]
impl<'a> InputInjector for TrackingInjector<'a> {
    fn send_mouse_click(&self, button: MouseButtonKind) -> Result<(), InputError> {
        self.inner.send_mouse_click(button)
    }
    fn send_mouse_down(&self, button: MouseButtonKind) -> Result<(), InputError> {
        let res = self.inner.send_mouse_down(button);
        if res.is_ok() {
            let mut g = self.held_mouse_fg.lock().unwrap_or_else(|p| p.into_inner());
            if !g.contains(&button) {
                g.push(button);
            }
        }
        res
    }
    fn send_mouse_up(&self, button: MouseButtonKind) -> Result<(), InputError> {
        let res = self.inner.send_mouse_up(button);
        if res.is_ok() || matches!(res, Err(InputError::TargetNotFound)) {
            let mut g = self.held_mouse_fg.lock().unwrap_or_else(|p| p.into_inner());
            g.retain(|b| *b != button);
        }
        res
    }
    fn send_mouse_move(&self, x: i32, y: i32) -> Result<(), InputError> {
        self.inner.send_mouse_move(x, y)
    }
    fn send_key_down(&self, vk: u16, extended: bool) -> Result<(), InputError> {
        let res = self.inner.send_key_down(vk, extended);
        if res.is_ok() {
            let mut g = self.held_fg.lock().unwrap_or_else(|p| p.into_inner());
            if !g.iter().any(|(h, _)| *h == vk) {
                g.push((vk, extended));
            }
        }
        res
    }
    fn send_key_up(&self, vk: u16, extended: bool) -> Result<(), InputError> {
        let res = self.inner.send_key_up(vk, extended);
        if res.is_ok() || matches!(res, Err(InputError::TargetNotFound)) {
            let mut g = self.held_fg.lock().unwrap_or_else(|p| p.into_inner());
            g.retain(|(h, _)| *h != vk);
        }
        res
    }
    fn send_mouse_click_and_restore(
        &self,
        x: i32,
        y: i32,
        button: MouseButtonKind,
        double: bool,
    ) -> Result<(), InputError> {
        self.inner
            .send_mouse_click_and_restore(x, y, button, double)
    }
    fn post_background_mouse_click(
        &self,
        target_root_hwnd: Option<isize>,
        screen_x: i32,
        screen_y: i32,
        button: MouseButtonKind,
        double: bool,
    ) -> Result<(), InputError> {
        self.inner
            .post_background_mouse_click(target_root_hwnd, screen_x, screen_y, button, double)
    }
    fn post_background_mouse_down(
        &self,
        target_root_hwnd: Option<isize>,
        screen_x: i32,
        screen_y: i32,
        button: MouseButtonKind,
    ) -> Result<BackgroundHoldHandle, InputError> {
        let res = self
            .inner
            .post_background_mouse_down(target_root_hwnd, screen_x, screen_y, button);
        if let Ok(ref handle) = res {
            let mut g = self.held_mouse_bg.lock().unwrap_or_else(|p| p.into_inner());
            // Deduplicate by (hwnd, button), keeping the newest client coordinates.
            if let Some(existing) = g
                .iter_mut()
                .find(|h| h.hwnd == handle.hwnd && h.button == handle.button)
            {
                *existing = *handle;
            } else {
                g.push(*handle);
            }
        }
        res
    }
    fn post_background_mouse_up(&self, handle: BackgroundHoldHandle) -> Result<(), InputError> {
        let res = self.inner.post_background_mouse_up(handle);
        if res.is_ok() || matches!(res, Err(InputError::TargetNotFound)) {
            let mut g = self.held_mouse_bg.lock().unwrap_or_else(|p| p.into_inner());
            g.retain(|h| !(h.hwnd == handle.hwnd && h.button == handle.button));
        }
        res
    }
    fn post_background_key_down(
        &self,
        target_root_hwnd: isize,
        vk: u16,
        extended: bool,
    ) -> Result<(), InputError> {
        let res = self
            .inner
            .post_background_key_down(target_root_hwnd, vk, extended);
        if res.is_ok() {
            let mut g = self.held_bg.lock().unwrap_or_else(|p| p.into_inner());
            if !g.iter().any(|(h, k, _)| *h == target_root_hwnd && *k == vk) {
                g.push((target_root_hwnd, vk, extended));
            }
        }
        res
    }
    fn post_background_key_up(
        &self,
        target_root_hwnd: isize,
        vk: u16,
        extended: bool,
    ) -> Result<(), InputError> {
        let res = self
            .inner
            .post_background_key_up(target_root_hwnd, vk, extended);
        if res.is_ok() || matches!(res, Err(InputError::TargetNotFound)) {
            let mut g = self.held_bg.lock().unwrap_or_else(|p| p.into_inner());
            g.retain(|(h, k, _)| !(*h == target_root_hwnd && *k == vk));
        }
        res
    }
}

fn retag_step_id(step: &MacroStep, new_id: String) -> MacroStep {
    let mut s = step.clone();
    match &mut s {
        MacroStep::MouseClick { id, .. }
        | MacroStep::MouseMove { id, .. }
        | MacroStep::MousePath { id, .. }
        | MacroStep::KeyTap { id, .. }
        | MacroStep::KeyDown { id, .. }
        | MacroStep::KeyUp { id, .. }
        | MacroStep::Delay { id, .. } => *id = new_id,
        MacroStep::Group { id, steps, .. } => {
            *id = new_id.clone();
            for (idx, child) in steps.iter_mut().enumerate() {
                *child = retag_step_id(child, format!("{}-{}", new_id, idx + 1));
            }
        }
    }
    s
}
