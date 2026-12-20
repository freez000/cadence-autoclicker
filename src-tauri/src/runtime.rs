use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crossbeam_channel::bounded;
use tauri::{AppHandle, Emitter, Manager};

use crate::core::engine::{
    execute_keyboard_tick, execute_macro_step, execute_mouse_tick, TickOutcome,
};
use crate::core::limits::LimitTracker;
use crate::core::macro_recorder::MacroRecorder;
use crate::core::safety::{OwnAppContext, SafetyPolicy};
use crate::core::storage::ProfileStorage;
use crate::core::timing::{compute_jittered_interval_ms, effective_interval_ms, XorShift64Rng};
use crate::core::traits::{InputInjector, WindowInspector};
use crate::core::trigger::{
    ModuleRunningFlags, RawInputEvent, TriggerAction, TriggerBindings, TriggerStateMachine,
};
use crate::models::{
    AppConfigStore, CaptureRequest, GuardStatus, HotkeyBinding, InputPulse, KeyPressMode,
    MacroRepeatMode, MacroStep, ModuleKind, MouseButtonKind, PositionMode, TelemetrySnapshot,
};

#[cfg(windows)]
use crate::platform::{
    hooks::{GlobalHookThread, HOOK_MODE_CAPTURE_KEY, HOOK_MODE_NORMAL, HOOK_MODE_PICK_POINT},
    hud_win32::{apply_hud_exstyles, compute_hud_position, hide_hud, show_hud_no_activate},
    input::Win32InputInjector,
    timer::Win32TimerGuard,
    windows::Win32WindowInspector,
};

struct WorkerHandle {
    stop_signal: Arc<(Mutex<bool>, Condvar)>,
    handle: Option<JoinHandle<()>>,
}

impl WorkerHandle {
    fn request_stop(&self) {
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

fn sleep_hybrid_interruptible(
    duration: Duration,
    stop_signal: &(Mutex<bool>, Condvar),
) -> bool {
    let deadline = Instant::now() + duration;
    let (lock, cvar) = stop_signal;
    loop {
        let now = Instant::now();
        if now >= deadline {
            return true;
        }
        let remaining = deadline - now;
        if remaining > Duration::from_millis(2) {
            let wait_for = remaining - Duration::from_millis(2);
            let guard = lock.lock().unwrap_or_else(|p| p.into_inner());
            if *guard {
                return false;
            }
            let (guard, _) = cvar
                .wait_timeout(guard, wait_for)
                .unwrap_or_else(|p| p.into_inner());
            if *guard {
                return false;
            }
        } else {
            if *lock.lock().unwrap_or_else(|p| p.into_inner()) {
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
        }
    }
}

pub struct CadenceRuntime {
    pub app: AppHandle,
    pub config_path: PathBuf,
    pub store: Arc<Mutex<AppConfigStore>>,
    pub own_ctx: Arc<Mutex<OwnAppContext>>,
    pub counters: Arc<RuntimeCounters>,
    pub guard: Arc<Mutex<GuardStatus>>,
    pub macro_step_index: Arc<Mutex<Option<usize>>>,
    pub uipi_warning: Arc<Mutex<Option<String>>>,
    pub trigger_sm: Arc<Mutex<TriggerStateMachine>>,
    pub recorder: Arc<Mutex<MacroRecorder>>,
    start_instant: Instant,
    mouse_worker: Mutex<Option<WorkerHandle>>,
    keyboard_worker: Mutex<Option<WorkerHandle>>,
    macro_worker: Mutex<Option<WorkerHandle>>,
    #[cfg(windows)]
    hook_thread: Mutex<Option<GlobalHookThread>>,
    dispatcher_stop: Arc<AtomicBool>,
    dispatcher_handle: Mutex<Option<JoinHandle<()>>>,
}

impl CadenceRuntime {
    pub fn new(app: AppHandle, config_path: PathBuf) -> Arc<Self> {
        let loaded = ProfileStorage::load_or_default(&config_path);
        let own_ctx = OwnAppContext {
            own_pid: std::process::id(),
            own_hwnds: Vec::new(),
        };

        let rt = Arc::new(Self {
            app,
            config_path,
            store: Arc::new(Mutex::new(loaded)),
            own_ctx: Arc::new(Mutex::new(own_ctx)),
            counters: Arc::new(RuntimeCounters::default()),
            guard: Arc::new(Mutex::new(GuardStatus::Clear)),
            macro_step_index: Arc::new(Mutex::new(None)),
            uipi_warning: Arc::new(Mutex::new(None)),
            trigger_sm: Arc::new(Mutex::new(TriggerStateMachine::default())),
            recorder: Arc::new(Mutex::new(MacroRecorder::default())),
            start_instant: Instant::now(),
            mouse_worker: Mutex::new(None),
            keyboard_worker: Mutex::new(None),
            macro_worker: Mutex::new(None),
            #[cfg(windows)]
            hook_thread: Mutex::new(None),
            dispatcher_stop: Arc::new(AtomicBool::new(false)),
            dispatcher_handle: Mutex::new(None),
        });

        rt.start_hooks_and_dispatcher();
        rt
    }

    pub fn now_ms(&self) -> u64 {
        self.start_instant.elapsed().as_millis() as u64
    }

    pub fn register_own_hwnd(&self, hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        let mut ctx = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner());
        if !ctx.own_hwnds.contains(&hwnd) {
            ctx.own_hwnds.push(hwnd);
        }
    }

    fn current_bindings(&self) -> TriggerBindings {
        let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
        let p = store.active_profile();
        TriggerBindings {
            mouse_hotkey: p.mouse.hotkey.clone(),
            mouse_mode: p.mouse.trigger_mode,
            keyboard_hotkey: p.keyboard.hotkey.clone(),
            keyboard_mode: p.keyboard.trigger_mode,
            macro_play_hotkey: p.macro_config.play_hotkey.clone(),
            macro_record_hotkey: p.macro_config.record_hotkey.clone(),
            macro_mode: p.macro_config.trigger_mode,
            panic_hotkey: store.ui.panic_hotkey.clone(),
        }
    }

    fn running_flags(&self) -> ModuleRunningFlags {
        ModuleRunningFlags {
            mouse: self.counters.mouse_running.load(Ordering::Acquire),
            keyboard: self.counters.keyboard_running.load(Ordering::Acquire),
            macro_run: self.counters.macro_running.load(Ordering::Acquire),
            macro_rec: self.counters.macro_recording.load(Ordering::Acquire),
        }
    }

    fn is_own_focused(&self) -> bool {
        #[cfg(windows)]
        {
            let own = self.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
            let insp = Win32WindowInspector::new(own.own_pid);
            SafetyPolicy::can_start_via_hotkey(insp.foreground_window().as_ref(), &own).is_err()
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

        TelemetrySnapshot {
            mouse_running,
            keyboard_running,
            macro_running,
            macro_recording,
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
        let now = self.now_ms();
        let last = self.counters.last_emit_ms.load(Ordering::Relaxed);
        if !force && now.saturating_sub(last) < 40 {
            return;
        }
        self.counters.last_emit_ms.store(now, Ordering::Relaxed);
        let snap = self.snapshot();
        let _ = self.app.emit("cadence:telemetry", &snap);

        if let Some(tray) = self.app.tray_by_id("main-tray") {
            let tip = if snap.mouse_running || snap.keyboard_running || snap.macro_running {
                format!("Cadence - Active ({})", snap.active_profile_name)
            } else if snap.macro_recording {
                "Cadence - Recording macro".to_string()
            } else {
                format!("Cadence - Idle ({})", snap.active_profile_name)
            };
            let _ = tray.set_tooltip(Some(tip));
        }
    }

    pub fn emit_pulse(&self, kind: &str, code: &str, vk: Option<u16>) {
        let now = self.now_ms();
        let last = self.counters.last_pulse_ms.load(Ordering::Relaxed);
        // Throttle UI visual pulses to ~25 Hz so high-CPS loops stay near 0% CPU.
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
                    while !stop_flag.load(Ordering::Acquire) {
                        match rx.recv_timeout(Duration::from_millis(120)) {
                            Ok(event) => rt.handle_raw_event(event),
                            Err(crossbeam_channel::RecvTimeoutError::Timeout) => {
                                // Refresh GUI Guard indicator smoothly even while idle.
                                let own_focused = rt.is_own_focused();
                                let any_running = rt.counters.mouse_running.load(Ordering::Relaxed)
                                    || rt.counters.keyboard_running.load(Ordering::Relaxed)
                                    || rt.counters.macro_running.load(Ordering::Relaxed);
                                if own_focused && any_running {
                                    rt.set_guard(GuardStatus::OwnAppFocused);
                                } else if !own_focused {
                                    let cur = *rt.guard.lock().unwrap_or_else(|p| p.into_inner());
                                    if cur == GuardStatus::OwnAppFocused {
                                        rt.set_guard(GuardStatus::Clear);
                                    }
                                }
                            }
                            Err(crossbeam_channel::RecvTimeoutError::Disconnected) => break,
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

        // Feed macro recorder first if recording (ignoring the record hotkey itself).
        if running.macro_rec {
            let ignore_vk = bindings.macro_record_hotkey.as_ref().map(|h| h.vk);
            let mut rec = self.recorder.lock().unwrap_or_else(|p| p.into_inner());
            rec.record(&event, self.now_ms(), ignore_vk);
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
                let steps = self.stop_macro_recording();
                let _ = self.app.emit("cadence:macro-recorded", &steps);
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
                let _ = self
                    .app
                    .emit("cadence:captured-point", serde_json::json!({ "x": x, "y": y }));
                self.emit_telemetry(true);
            }
            TriggerAction::CancelCapture => {
                self.sync_hook_capture_mode();
                let _ = self.app.emit("cadence:capture-cancelled", ());
                self.emit_telemetry(true);
            }
        }
    }

    fn sync_hook_capture_mode(&self) {
        #[cfg(windows)]
        {
            let mode = {
                let sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
                match sm.capture_mode() {
                    CaptureRequest::None => HOOK_MODE_NORMAL,
                    CaptureRequest::Hotkey { .. } | CaptureRequest::TargetKey => {
                        HOOK_MODE_CAPTURE_KEY
                    }
                    CaptureRequest::PickPoint => HOOK_MODE_PICK_POINT,
                }
            };
            if let Some(ref ht) = *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) {
                ht.set_capture_mode(mode);
            }
        }
    }

    pub fn start_capture(&self, req: CaptureRequest) {
        {
            let mut sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
            sm.set_capture(req);
        }
        self.sync_hook_capture_mode();
        self.emit_telemetry(true);
    }

    pub fn cancel_capture(&self) {
        {
            let mut sm = self.trigger_sm.lock().unwrap_or_else(|p| p.into_inner());
            sm.set_capture(CaptureRequest::None);
        }
        self.sync_hook_capture_mode();
        self.emit_telemetry(true);
    }

    pub fn start_macro_recording(&self) {
        let (record_delays, record_moves) = {
            let store = self.store.lock().unwrap_or_else(|p| p.into_inner());
            let mc = &store.active_profile().macro_config;
            (mc.record_delays, mc.record_mouse_moves)
        };
        {
            let mut rec = self.recorder.lock().unwrap_or_else(|p| p.into_inner());
            rec.start(record_delays, record_moves);
        }
        #[cfg(windows)]
        if let Some(ref ht) = *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) {
            ht.set_record_moves(record_moves);
        }
        self.counters.macro_recording.store(true, Ordering::Release);
        self.emit_telemetry(true);
    }

    pub fn stop_macro_recording(&self) -> Vec<MacroStep> {
        #[cfg(windows)]
        if let Some(ref ht) = *self.hook_thread.lock().unwrap_or_else(|p| p.into_inner()) {
            ht.set_record_moves(false);
        }
        self.counters.macro_recording.store(false, Ordering::Release);
        let steps = {
            let mut rec = self.recorder.lock().unwrap_or_else(|p| p.into_inner());
            rec.stop()
        };
        if !steps.is_empty() {
            let updated_store = {
                let mut store = self.store.lock().unwrap_or_else(|p| p.into_inner());
                let active_id = store.active_profile().macro_config.active_macro_id.clone();
                if let Some(script) = store
                    .active_profile_mut()
                    .macro_config
                    .macros
                    .iter_mut()
                    .find(|m| m.id == active_id)
                {
                    script.steps = steps.clone();
                }
                store.clone()
            };
            let _ = ProfileStorage::save_atomic(&self.config_path, &updated_store);
            let _ = self.app.emit("cadence:store-updated", &updated_store);
        }
        self.emit_telemetry(true);
        steps
    }

    pub fn toggle_module(self: &Arc<Self>, kind: ModuleKind) -> TelemetrySnapshot {
        let is_running = match kind {
            ModuleKind::Mouse => self.counters.mouse_running.load(Ordering::Acquire),
            ModuleKind::Keyboard => self.counters.keyboard_running.load(Ordering::Acquire),
            ModuleKind::Macro => self.counters.macro_running.load(Ordering::Acquire),
        };
        if is_running {
            self.stop_module(kind);
        } else {
            self.start_module(kind);
        }
        self.snapshot()
    }

    pub fn start_module(self: &Arc<Self>, kind: ModuleKind) {
        self.stop_module(kind);
        match kind {
            ModuleKind::Mouse => self.spawn_mouse_worker(),
            ModuleKind::Keyboard => self.spawn_keyboard_worker(),
            ModuleKind::Macro => self.spawn_macro_worker(),
        }
        self.emit_telemetry(true);
    }

    pub fn stop_module(&self, kind: ModuleKind) {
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
                *self.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()) = None;
                let worker = self.macro_worker.lock().unwrap_or_else(|p| p.into_inner()).take();
                if let Some(w) = worker {
                    w.join();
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

    pub fn stop_all(&self) {
        self.stop_module(ModuleKind::Mouse);
        self.stop_module(ModuleKind::Keyboard);
        self.stop_module(ModuleKind::Macro);
        if self.counters.macro_recording.load(Ordering::Acquire) {
            let _ = self.stop_macro_recording();
        }
        self.set_guard(GuardStatus::Clear);
        self.emit_telemetry(true);
    }

    fn spawn_mouse_worker(self: &Arc<Self>) {
        let rt = Arc::clone(self);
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
                let inspector = Win32WindowInspector::new(std::process::id());

                let mut rng = XorShift64Rng::new(rt.now_ms().wrapping_add(0x1337_CAFE));
                let start_ms = rt.now_ms();
                let initial_stop = {
                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                    s.active_profile().mouse.stop_condition
                };
                let mut limits = LimitTracker::new(initial_stop, start_ms);
                let mut held_button: Option<MouseButtonKind> = None;

                while !*sig_clone.0.lock().unwrap_or_else(|p| p.into_inner()) {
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
                    let outcome = {
                        if cfg.click_kind == crate::models::ClickKind::Hold {
                            if held_button != Some(cfg.button) {
                                if let Some(prev) = held_button.take() {
                                    let _ = injector.send_mouse_up(prev);
                                }
                                let out = execute_mouse_tick(
                                    &cfg,
                                    &target,
                                    &own,
                                    &injector,
                                    &inspector,
                                    |_| {},
                                );
                                if out == TickOutcome::Executed {
                                    held_button = Some(cfg.button);
                                }
                                out
                            } else {
                                // Still validate focus/guard while holding.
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
                                        if let Some(prev) = held_button.take() {
                                            let _ = injector.send_mouse_up(prev);
                                        }
                                        TickOutcome::GuardBlocked(g)
                                    }
                                }
                            }
                        } else {
                            if let Some(prev) = held_button.take() {
                                let _ = injector.send_mouse_up(prev);
                            }
                            let sig_sleep = Arc::clone(&sig_clone);
                            execute_mouse_tick(
                                &cfg,
                                &target,
                                &own,
                                &injector,
                                &inspector,
                                |ms| {
                                    let _ = sleep_hybrid_interruptible(
                                        Duration::from_millis(ms),
                                        &sig_sleep,
                                    );
                                },
                            )
                        }
                    };
                    #[cfg(not(windows))]
                    let outcome = TickOutcome::Executed;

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
                            if !sleep_hybrid_interruptible(Duration::from_millis(80), &sig_clone) {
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

                    if !sleep_hybrid_interruptible(Duration::from_millis(wait_ms), &sig_clone) {
                        break;
                    }
                }

                #[cfg(windows)]
                if let Some(prev) = held_button {
                    let _ = injector.send_mouse_up(prev);
                }

                rt.counters.mouse_running.store(false, Ordering::Release);
                rt.emit_telemetry(true);
            })
            .ok();

        *self.mouse_worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(WorkerHandle {
            stop_signal,
            handle,
        });
    }

    fn spawn_keyboard_worker(self: &Arc<Self>) {
        let rt = Arc::clone(self);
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
                let inspector = Win32WindowInspector::new(std::process::id());

                let mut rng = XorShift64Rng::new(rt.now_ms().wrapping_add(0xBEEF_1234));
                let start_ms = rt.now_ms();
                let initial_stop = {
                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                    s.active_profile().keyboard.stop_condition
                };
                let mut limits = LimitTracker::new(initial_stop, start_ms);
                let mut held_vk: Option<u16> = None;

                while !*sig_clone.0.lock().unwrap_or_else(|p| p.into_inner()) {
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
                    let outcome = {
                        if cfg.press_mode == KeyPressMode::Hold {
                            if held_vk != Some(cfg.target_vk) {
                                if let Some(prev) = held_vk.take() {
                                    let _ = injector.send_key_up(
                                        prev,
                                        crate::core::timing::is_extended_vk(prev),
                                    );
                                }
                                let out = execute_keyboard_tick(
                                    &cfg,
                                    &target,
                                    &own,
                                    &injector,
                                    &inspector,
                                    |_| {},
                                );
                                if out == TickOutcome::Executed {
                                    held_vk = Some(cfg.target_vk);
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
                            }
                            let sig_sleep = Arc::clone(&sig_clone);
                            execute_keyboard_tick(
                                &cfg,
                                &target,
                                &own,
                                &injector,
                                &inspector,
                                |ms| {
                                    let _ = sleep_hybrid_interruptible(
                                        Duration::from_millis(ms),
                                        &sig_sleep,
                                    );
                                },
                            )
                        }
                    };
                    #[cfg(not(windows))]
                    let outcome = TickOutcome::Executed;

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
                            if !sleep_hybrid_interruptible(Duration::from_millis(80), &sig_clone) {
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

                    if !sleep_hybrid_interruptible(Duration::from_millis(wait_ms), &sig_clone) {
                        break;
                    }
                }

                #[cfg(windows)]
                if let Some(prev) = held_vk {
                    let _ = injector.send_key_up(
                        prev,
                        crate::core::timing::is_extended_vk(prev),
                    );
                }

                rt.counters.keyboard_running.store(false, Ordering::Release);
                rt.emit_telemetry(true);
            })
            .ok();

        *self.keyboard_worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(WorkerHandle {
            stop_signal,
            handle,
        });
    }

    fn spawn_macro_worker(self: &Arc<Self>) {
        let rt = Arc::clone(self);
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
                #[cfg(windows)]
                let inspector = Win32WindowInspector::new(std::process::id());

                let (script, target, own) = {
                    let s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
                    let p = s.active_profile();
                    let o = rt.own_ctx.lock().unwrap_or_else(|p| p.into_inner()).clone();
                    (
                        p.macro_config.active_macro().clone(),
                        p.target_window.clone(),
                        o,
                    )
                };

                if script.steps.is_empty() {
                    rt.counters.macro_running.store(false, Ordering::Release);
                    rt.emit_telemetry(true);
                    return;
                }

                let mut cycle: u32 = 0;
                'outer: loop {
                    if *sig_clone.0.lock().unwrap_or_else(|p| p.into_inner()) {
                        break;
                    }
                    for (idx, step) in script.steps.iter().enumerate() {
                        if *sig_clone.0.lock().unwrap_or_else(|p| p.into_inner()) {
                            break 'outer;
                        }
                        *rt.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()) = Some(idx);

                        #[cfg(windows)]
                        let out = {
                            let sig_sleep = Arc::clone(&sig_clone);
                            execute_macro_step(
                                step,
                                script.speed_multiplier,
                                &target,
                                &own,
                                &injector,
                                &inspector,
                                |ms| {
                                    let _ = sleep_hybrid_interruptible(
                                        Duration::from_millis(ms),
                                        &sig_sleep,
                                    );
                                },
                            )
                        };
                        #[cfg(not(windows))]
                        let out = TickOutcome::Executed;

                        match out {
                            TickOutcome::Executed => {
                                rt.set_guard(GuardStatus::Clear);
                                match step {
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
                            }
                            TickOutcome::GuardBlocked(reason) => {
                                rt.set_guard(reason);
                                if !sleep_hybrid_interruptible(
                                    Duration::from_millis(100),
                                    &sig_clone,
                                ) {
                                    break 'outer;
                                }
                            }
                        }
                        rt.emit_telemetry(false);
                    }

                    cycle = cycle.saturating_add(1);
                    rt.counters.macro_cycles.fetch_add(1, Ordering::Relaxed);
                    match script.repeat_mode {
                        MacroRepeatMode::Once => break,
                        MacroRepeatMode::Count(n) if cycle >= n.max(1) => break,
                        _ => {}
                    }
                }

                *rt.macro_step_index.lock().unwrap_or_else(|p| p.into_inner()) = None;
                rt.counters.macro_running.store(false, Ordering::Release);
                rt.emit_telemetry(true);
            })
            .ok();

        *self.macro_worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(WorkerHandle {
            stop_signal,
            handle,
        });
    }

    pub fn apply_window_settings(&self) {
        let ui = self
            .store
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ui
            .clone();
        if let Some(main_win) = self.app.get_webview_window("main") {
            let _ = main_win.set_always_on_top(ui.always_on_top);
        }
        self.apply_hud(&ui.hud);
    }

    pub fn apply_hud(&self, hud: &crate::models::HudConfig) {
        let Some(hud_win) = self.app.get_webview_window("hud") else {
            return;
        };
        let _ = hud_win.set_ignore_cursor_events(hud.click_through);
        #[cfg(windows)]
        {
            apply_hud_exstyles(&hud_win);
            if hud.visible {
                if let Some((x, y)) =
                    compute_hud_position(&hud_win, hud.corner, hud.custom_x, hud.custom_y)
                {
                    show_hud_no_activate(&hud_win, x, y);
                } else {
                    show_hud_no_activate(&hud_win, 40, 40);
                }
            } else {
                hide_hud(&hud_win);
            }
        }
        #[cfg(not(windows))]
        {
            if hud.visible {
                let _ = hud_win.show();
            } else {
                let _ = hud_win.hide();
            }
        }
    }

    pub fn shutdown(&self) {
        self.stop_all();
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
        let handle = self
            .dispatcher_handle
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(h) = handle {
            let _ = h.join();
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
