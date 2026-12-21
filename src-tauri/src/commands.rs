use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::core::storage::ProfileStorage;
use crate::core::traits::WindowInspector;
use crate::models::{
    AppConfigStore, CaptureRequest, FullAppState, HudConfig, HudCorner, MacroRecordSessionOptions,
    MacroStep, ModuleKind, TelemetrySnapshot, WindowEntry,
};
use crate::runtime::CadenceRuntime;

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
) -> Result<AppConfigStore, String> {
    let rt_arc = Arc::clone(rt.inner());
    tauri::async_runtime::spawn_blocking(move || {
        store.sanitize();
        ProfileStorage::save_atomic(&rt_arc.config_path, &store)?;
        {
            let mut cur = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            *cur = store.clone();
        }
        rt_arc.apply_window_settings();
        let _ = rt_arc.app.emit("cadence:store-updated", &store);
        rt_arc.emit_telemetry(true);
        Ok(store)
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
        crate::models::InputPulse { kind, code, vk },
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

#[tauri::command]
pub fn start_macro_recording(rt: State<'_, Arc<CadenceRuntime>>) {
    let rt_arc = Arc::clone(rt.inner());
    rt_arc.start_macro_recording();
}

#[tauri::command]
pub fn start_macro_recording_session(
    options: MacroRecordSessionOptions,
    rt: State<'_, Arc<CadenceRuntime>>,
) {
    let rt_arc = Arc::clone(rt.inner());
    rt_arc.start_macro_recording_session(options);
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
        let updated = {
            let mut store = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
            let new_id = format!("profile-{}", rt_arc.now_ms());
            ProfileStorage::import_profile_json(&mut store, &json, new_id)?;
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
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
