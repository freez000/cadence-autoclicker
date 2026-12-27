use std::sync::atomic::Ordering;
use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::core::storage::ProfileStorage;
use crate::core::traits::WindowInspector;
use crate::models::{
    AppConfigStore, CaptureRequest, FullAppState, HudConfig, HudCorner, MacroRecordSessionOptions,
    MacroStep, ModuleKind, TelemetrySnapshot, WindowEntry,
};
use crate::runtime::CadenceRuntime;

struct DialogOpenGuard(Arc<CadenceRuntime>);
impl DialogOpenGuard {
    fn acquire(rt: &Arc<CadenceRuntime>) -> Result<Self, String> {
        rt.dialog_open
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| "a file dialog is already open".to_string())?;
        Ok(Self(Arc::clone(rt)))
    }
}
impl Drop for DialogOpenGuard {
    fn drop(&mut self) {
        self.0.dialog_open.store(false, Ordering::Release);
    }
}

/// Temporarily clears always-on-top while a native Windows Explorer modal dialog is open
/// so the dialog cannot get trapped behind the main window.
struct TempUnpinGuard {
    rt: Arc<CadenceRuntime>,
    restore: bool,
}

impl TempUnpinGuard {
    fn acquire(rt: &Arc<CadenceRuntime>) -> Self {
        let was_pinned = rt
            .store
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .ui
            .always_on_top;
        if was_pinned {
            let app = rt.app.clone();
            let _ = rt.app.run_on_main_thread(move || {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.set_always_on_top(false);
                }
            });
        }
        Self {
            rt: Arc::clone(rt),
            restore: was_pinned,
        }
    }
}

impl Drop for TempUnpinGuard {
    fn drop(&mut self) {
        if self.restore {
            let app = self.rt.app.clone();
            let _ = self.rt.app.run_on_main_thread(move || {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.set_always_on_top(true);
                }
            });
        }
    }
}

fn main_owner_hwnd(rt: &CadenceRuntime) -> Option<isize> {
    #[cfg(windows)]
    {
        rt.app
            .get_webview_window("main")
            .and_then(|w| crate::platform::hud_win32::extract_hwnd(&w))
    }
    #[cfg(not(windows))]
    {
        let _ = rt;
        None
    }
}

#[tauri::command]
pub fn get_state(rt: State<'_, Arc<CadenceRuntime>>) -> FullAppState {
    let store = rt.store.lock().unwrap_or_else(|p| p.into_inner()).clone();
    FullAppState {
        store,
        telemetry: rt.snapshot(),
        version: env!("CARGO_PKG_VERSION").to_string(),
    }
}

#[tauri::command]
pub async fn save_store(
    mut store: AppConfigStore,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<(), String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        store.sanitize();
        let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
        ProfileStorage::save_atomic_sanitized(&rt_arc.config_path, &store)?;
        let (aot_changed, hud_changed, reticle_changed, telemetry_changed, new_aot, new_hud) = {
            let mut cur = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            let prev_aot = cur.ui.always_on_top;
            let prev_hud = cur.ui.hud.clone();
            let prev_prof = cur.active_profile();
            let prev_reticle = (
                prev_prof.mouse.position_mode.clone(),
                prev_prof.mouse.show_fixed_reticle,
            );
            let prev_tel_sig = (
                cur.active_profile_id.clone(),
                prev_prof.name.clone(),
                prev_prof.target_window.enabled,
                prev_prof.target_window.process_name.clone(),
                prev_prof.target_window.title_contains.clone(),
                prev_prof.mouse.hotkey.as_ref().map(|h| h.label.clone()),
            );

            let next_prof = store.active_profile();
            let next_reticle = (
                next_prof.mouse.position_mode.clone(),
                next_prof.mouse.show_fixed_reticle,
            );
            let next_tel_sig = (
                store.active_profile_id.clone(),
                next_prof.name.clone(),
                next_prof.target_window.enabled,
                next_prof.target_window.process_name.clone(),
                next_prof.target_window.title_contains.clone(),
                next_prof.mouse.hotkey.as_ref().map(|h| h.label.clone()),
            );
            let next_aot = store.ui.always_on_top;
            let next_hud = store.ui.hud.clone();
            let tel_changed = prev_tel_sig != next_tel_sig;

            *cur = store;
            rt_arc
                .minimize_to_tray
                .store(cur.ui.minimize_to_tray, Ordering::Release);
            (
                prev_aot != next_aot,
                prev_hud != next_hud,
                prev_reticle != next_reticle,
                tel_changed,
                next_aot,
                next_hud,
            )
        };
        if aot_changed {
            let app = rt_arc.app.clone();
            let _ = rt_arc.app.run_on_main_thread(move || {
                if let Some(main_win) = app.get_webview_window("main") {
                    let _ = main_win.set_always_on_top(new_aot);
                }
            });
        }
        if hud_changed {
            rt_arc.apply_hud(&new_hud);
        } else {
            #[cfg(windows)]
            rt_arc.sync_native_hud(None);
        }
        if reticle_changed {
            rt_arc.sync_reticle();
        }
        if telemetry_changed {
            rt_arc.emit_telemetry(true);
        }
        #[cfg(not(windows))]
        if let Some(hud_win) = rt_arc.app.get_webview_window("hud") {
            let cur = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner()).clone();
            let _ = hud_win.emit("cadence:store-updated", &cur);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("save_store task failed: {}", e))?
}

#[tauri::command]
pub async fn toggle_module(
    module: ModuleKind,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<TelemetrySnapshot, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || rt_arc.toggle_module(module))
        .await
        .map_err(|e| format!("toggle_module failed: {}", e))
}

#[tauri::command]
pub async fn stop_all(rt: State<'_, Arc<CadenceRuntime>>) -> Result<TelemetrySnapshot, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        rt_arc.stop_all();
        rt_arc.snapshot()
    })
    .await
    .map_err(|e| format!("stop_all failed: {}", e))
}

#[tauri::command]
pub fn test_pulse(kind: String, code: String, vk: Option<u16>, rt: State<'_, Arc<CadenceRuntime>>) {
    let _ = rt.app.emit(
        "cadence:pulse",
        crate::models::InputPulse {
            kind,
            code,
            vk,
            pressed: None,
        },
    );
}

#[tauri::command]
pub fn start_capture(request: CaptureRequest, rt: State<'_, Arc<CadenceRuntime>>) {
    rt.start_capture(request);
}

#[tauri::command]
pub fn cancel_capture(rt: State<'_, Arc<CadenceRuntime>>) {
    rt.cancel_capture();
}

fn unique_epoch_id(prefix: &str, existing: impl Fn(&str) -> bool) -> String {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let mut candidate = format!("{}-{}", prefix, ms);
    let mut n: u32 = 1;
    while existing(&candidate) {
        candidate = format!("{}-{}-{}", prefix, ms, n);
        n += 1;
    }
    candidate
}

#[tauri::command]
pub async fn start_macro_recording_session(
    options: MacroRecordSessionOptions,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<TelemetrySnapshot, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || rt_arc.start_macro_recording_session(options))
        .await
        .map_err(|e| format!("start_macro_recording_session failed: {}", e))?
}

#[tauri::command]
pub fn cancel_macro_countdown(rt: State<'_, Arc<CadenceRuntime>>) {
    rt.cancel_macro_countdown();
}

#[tauri::command]
pub async fn stop_macro_recording(
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<Vec<MacroStep>, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || rt_arc.stop_macro_recording())
        .await
        .map_err(|e| format!("stop_macro_recording failed: {}", e))
}

#[tauri::command]
pub async fn list_open_windows() -> Result<Vec<WindowEntry>, String> {
    tauri::async_runtime::spawn_blocking(|| {
        #[cfg(windows)]
        {
            crate::platform::windows::Win32WindowInspector::new(std::process::id()).list_windows()
        }
        #[cfg(not(windows))]
        {
            Vec::new()
        }
    })
    .await
    .map_err(|e| format!("list_open_windows failed: {}", e))
}

#[tauri::command]
pub async fn apply_hud_settings(
    hud: HudConfig,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<(), String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
        let updated = {
            let mut s = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            s.ui.hud = hud;
            s.sanitize();
            s.clone()
        };
        ProfileStorage::save_atomic(&rt_arc.config_path, &updated)?;
        rt_arc.apply_hud(&updated.ui.hud);
        let _ = rt_arc.app.emit("cadence:store-updated", &updated);
        Ok(())
    })
    .await
    .map_err(|e| format!("apply_hud_settings failed: {}", e))?
}

#[tauri::command]
pub async fn save_hud_position(
    x: i32,
    y: i32,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<(), String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
        let updated = {
            let mut s = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            s.ui.hud.corner = HudCorner::Custom;
            s.ui.hud.custom_x = Some(x);
            s.ui.hud.custom_y = Some(y);
            s.sanitize();
            s.clone()
        };
        ProfileStorage::save_atomic(&rt_arc.config_path, &updated)?;
        let _ = rt_arc.app.emit("cadence:store-updated", &updated);
        Ok(())
    })
    .await
    .map_err(|e| format!("save_hud_position failed: {}", e))?
}

#[tauri::command]
pub async fn set_always_on_top(
    enabled: bool,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<(), String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
        let updated = {
            let mut s = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            s.ui.always_on_top = enabled;
            s.clone()
        };
        ProfileStorage::save_atomic(&rt_arc.config_path, &updated)?;
        let app = rt_arc.app.clone();
        let _ = rt_arc.app.run_on_main_thread(move || {
            if let Some(main_win) = app.get_webview_window("main") {
                let _ = main_win.set_always_on_top(enabled);
            }
        });
        let _ = rt_arc.app.emit("cadence:store-updated", &updated);
        Ok(())
    })
    .await
    .map_err(|e| format!("set_always_on_top failed: {}", e))?
}

#[tauri::command]
pub fn export_profile(
    profile_id: String,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<String, String> {
    let store = rt.store.lock().unwrap_or_else(|p| p.into_inner());
    ProfileStorage::export_profile_json(&store, &profile_id)
}

#[tauri::command]
pub async fn import_profile(
    json: String,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<AppConfigStore, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        // Parse and sanitize outside store mutex so large JSON never stalls UI or workers.
        let mut parsed_store = AppConfigStore::default();
        ProfileStorage::import_profile_json(&mut parsed_store, &json, "tmp-import".to_string())?;
        let mut profile = parsed_store
            .profiles
            .into_iter()
            .find(|p| p.id == "tmp-import")
            .ok_or_else(|| "failed to parse profile".to_string())?;

        let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
        let updated = {
            let mut store = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            if store.profiles.len() >= 100 {
                return Err("maximum profile limit reached".to_string());
            }
            let new_id = unique_epoch_id("profile", |id| {
                store.profiles.iter().any(|p| p.id == id)
            });
            profile.id = new_id.clone();
            store.profiles.push(profile);
            store.active_profile_id = new_id;
            store.sanitize();
            store.clone()
        };
        ProfileStorage::save_atomic(&rt_arc.config_path, &updated)?;
        let _ = rt_arc.app.emit("cadence:store-updated", &updated);
        rt_arc.emit_telemetry(true);
        Ok(updated)
    })
    .await
    .map_err(|e| format!("import_profile failed: {}", e))?
}

#[tauri::command]
pub async fn export_sequence_file(
    macro_id: String,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<Option<String>, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = DialogOpenGuard::acquire(&rt_arc)?;
        let _unpin = TempUnpinGuard::acquire(&rt_arc);
        let (default_name, payload) = {
            let store = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            let script = store
                .active_profile()
                .macro_config
                .macros
                .iter()
                .find(|m| m.id == macro_id)
                .ok_or_else(|| "sequence not found".to_string())?;
            let data = ProfileStorage::serialize_sequence_file(script)?;
            (script.name.clone(), data)
        };
        #[cfg(windows)]
        {
            use crate::platform::file_dialog_win32::{pick_save_file, GUID_SEQ_DIALOG};
            let Some(path) = pick_save_file(
                main_owner_hwnd(&rt_arc),
                "Export Cadence Sequence",
                &default_name,
                "cadseq",
                &[
                    ("Cadence Sequence (*.cadseq)", "*.cadseq"),
                    ("JSON (*.json)", "*.json"),
                ],
                GUID_SEQ_DIALOG,
            )?
            else {
                return Ok(None);
            };
            ProfileStorage::write_atomic_bytes(&path, payload.as_bytes())?;
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("sequence.cadseq")
                .to_string();
            Ok(Some(name))
        }
        #[cfg(not(windows))]
        {
            let _ = (default_name, payload);
            Err("native file dialog is only supported on Windows".to_string())
        }
    })
    .await
    .map_err(|e| format!("export_sequence_file failed: {}", e))?
}

#[tauri::command]
pub async fn import_sequence_file(
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<Option<AppConfigStore>, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = DialogOpenGuard::acquire(&rt_arc)?;
        let _unpin = TempUnpinGuard::acquire(&rt_arc);
        #[cfg(windows)]
        {
            use crate::platform::file_dialog_win32::{pick_open_file, GUID_SEQ_DIALOG};
            let Some(path) = pick_open_file(
                main_owner_hwnd(&rt_arc),
                "Import Cadence Sequence",
                &[
                    ("Cadence Sequences (*.cadseq;*.json)", "*.cadseq;*.json"),
                    ("Cadence Sequence (*.cadseq)", "*.cadseq"),
                    ("JSON (*.json)", "*.json"),
                ],
                GUID_SEQ_DIALOG,
            )?
            else {
                return Ok(None);
            };
            let raw = ProfileStorage::read_bounded_utf8(&path)?;
            let mut script = ProfileStorage::deserialize_sequence_file(&raw, "tmp-seq".to_string())?;
            let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
            let updated = {
                let mut store = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
                let new_id = {
                    let mc = &store.active_profile().macro_config;
                    if mc.macros.len() >= 200 {
                        return Err("maximum sequence limit reached".to_string());
                    }
                    unique_epoch_id("macro", |id| mc.macros.iter().any(|m| m.id == id))
                };
                script.id = new_id.clone();
                let mc = &mut store.active_profile_mut().macro_config;
                mc.macros.push(script);
                mc.active_macro_id = new_id;
                store.sanitize();
                store.clone()
            };
            ProfileStorage::save_atomic(&rt_arc.config_path, &updated)?;
            let _ = rt_arc.app.emit("cadence:store-updated", &updated);
            rt_arc.emit_telemetry(true);
            Ok(Some(updated))
        }
        #[cfg(not(windows))]
        {
            Err("native file dialog is only supported on Windows".to_string())
        }
    })
    .await
    .map_err(|e| format!("import_sequence_file failed: {}", e))?
}

#[tauri::command]
pub async fn export_profile_file(
    profile_id: String,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<Option<String>, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = DialogOpenGuard::acquire(&rt_arc)?;
        let _unpin = TempUnpinGuard::acquire(&rt_arc);
        let (default_name, payload) = {
            let store = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            let name = store
                .profiles
                .iter()
                .find(|p| p.id == profile_id)
                .map(|p| p.name.clone())
                .ok_or_else(|| "profile not found".to_string())?;
            let data = ProfileStorage::serialize_profile_file(&store, &profile_id)?;
            (name, data)
        };
        #[cfg(windows)]
        {
            use crate::platform::file_dialog_win32::{pick_save_file, GUID_PROF_DIALOG};
            let Some(path) = pick_save_file(
                main_owner_hwnd(&rt_arc),
                "Export Cadence Profile",
                &default_name,
                "cadprof",
                &[
                    ("Cadence Profile (*.cadprof)", "*.cadprof"),
                    ("JSON (*.json)", "*.json"),
                ],
                GUID_PROF_DIALOG,
            )?
            else {
                return Ok(None);
            };
            ProfileStorage::write_atomic_bytes(&path, payload.as_bytes())?;
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("profile.cadprof")
                .to_string();
            Ok(Some(name))
        }
        #[cfg(not(windows))]
        {
            let _ = (default_name, payload);
            Err("native file dialog is only supported on Windows".to_string())
        }
    })
    .await
    .map_err(|e| format!("export_profile_file failed: {}", e))?
}

#[tauri::command]
pub async fn import_profile_file(
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<Option<AppConfigStore>, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        let _guard = DialogOpenGuard::acquire(&rt_arc)?;
        let _unpin = TempUnpinGuard::acquire(&rt_arc);
        #[cfg(windows)]
        {
            use crate::platform::file_dialog_win32::{pick_open_file, GUID_PROF_DIALOG};
            let Some(path) = pick_open_file(
                main_owner_hwnd(&rt_arc),
                "Import Cadence Profile",
                &[
                    ("Cadence Profiles (*.cadprof;*.json)", "*.cadprof;*.json"),
                    ("Cadence Profile (*.cadprof)", "*.cadprof"),
                    ("JSON (*.json)", "*.json"),
                ],
                GUID_PROF_DIALOG,
            )?
            else {
                return Ok(None);
            };
            let raw = ProfileStorage::read_bounded_utf8(&path)?;
            let mut parsed_store = AppConfigStore::default();
            ProfileStorage::import_profile_json(&mut parsed_store, &raw, "tmp-import".to_string())?;
            let mut profile = parsed_store
                .profiles
                .into_iter()
                .find(|p| p.id == "tmp-import")
                .ok_or_else(|| "failed to parse profile".to_string())?;

            let _save_guard = rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
            let updated = {
                let mut store = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
                if store.profiles.len() >= 100 {
                    return Err("maximum profile limit reached".to_string());
                }
                let new_id = unique_epoch_id("profile", |id| {
                    store.profiles.iter().any(|p| p.id == id)
                });
                profile.id = new_id.clone();
                store.profiles.push(profile);
                store.active_profile_id = new_id;
                store.sanitize();
                store.clone()
            };
            ProfileStorage::save_atomic(&rt_arc.config_path, &updated)?;
            let _ = rt_arc.app.emit("cadence:store-updated", &updated);
            rt_arc.emit_telemetry(true);
            Ok(Some(updated))
        }
        #[cfg(not(windows))]
        {
            Err("native file dialog is only supported on Windows".to_string())
        }
    })
    .await
    .map_err(|e| format!("import_profile_file failed: {}", e))?
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
