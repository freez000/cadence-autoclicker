use std::sync::Arc;

use tauri::{Emitter, Manager, State};

use crate::core::storage::ProfileStorage;
use crate::core::traits::WindowInspector;
use crate::models::{
    AppConfigStore, CaptureRequest, FullAppState, HudConfig, HudCorner, MacroStep, ModuleKind,
    TelemetrySnapshot, WindowEntry,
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
pub fn save_store(
    mut store: AppConfigStore,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<AppConfigStore, String> {
    store.sanitize();
    ProfileStorage::save_atomic(&rt.config_path, &store)?;
    {
        let mut cur = rt.store.lock().unwrap_or_else(|p| p.into_inner());
        *cur = store.clone();
    }
    rt.apply_window_settings();
    let _ = rt.app.emit("cadence:store-updated", &store);
    rt.emit_telemetry(true);
    Ok(store)
}

#[tauri::command]
pub fn toggle_module(module: ModuleKind, rt: State<'_, Arc<CadenceRuntime>>) -> TelemetrySnapshot {
    rt.inner().toggle_module(module)
}

#[tauri::command]
pub fn stop_all(rt: State<'_, Arc<CadenceRuntime>>) -> TelemetrySnapshot {
    rt.stop_all();
    rt.snapshot()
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
    rt.start_macro_recording();
}

#[tauri::command]
pub fn stop_macro_recording(rt: State<'_, Arc<CadenceRuntime>>) -> Vec<MacroStep> {
    rt.stop_macro_recording()
}

#[tauri::command]
pub fn list_open_windows() -> Vec<WindowEntry> {
    #[cfg(windows)]
    {
        crate::platform::windows::Win32WindowInspector::new(std::process::id()).list_windows()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[tauri::command]
pub fn apply_hud_settings(
    hud: HudConfig,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<(), String> {
    let updated = {
        let mut s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
        s.ui.hud = hud.clone();
        s.sanitize();
        s.clone()
    };
    ProfileStorage::save_atomic(&rt.config_path, &updated)?;
    rt.apply_hud(&updated.ui.hud);
    let _ = rt.app.emit("cadence:store-updated", &updated);
    Ok(())
}

#[tauri::command]
pub fn save_hud_position(x: i32, y: i32, rt: State<'_, Arc<CadenceRuntime>>) -> Result<(), String> {
    let updated = {
        let mut s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
        s.ui.hud.corner = HudCorner::Custom;
        s.ui.hud.custom_x = Some(x);
        s.ui.hud.custom_y = Some(y);
        s.sanitize();
        s.clone()
    };
    ProfileStorage::save_atomic(&rt.config_path, &updated)?;
    let _ = rt.app.emit("cadence:store-updated", &updated);
    Ok(())
}

#[tauri::command]
pub fn set_always_on_top(enabled: bool, rt: State<'_, Arc<CadenceRuntime>>) -> Result<(), String> {
    let updated = {
        let mut s = rt.store.lock().unwrap_or_else(|p| p.into_inner());
        s.ui.always_on_top = enabled;
        s.clone()
    };
    ProfileStorage::save_atomic(&rt.config_path, &updated)?;
    if let Some(main_win) = rt.app.get_webview_window("main") {
        let _ = main_win.set_always_on_top(enabled);
    }
    let _ = rt.app.emit("cadence:store-updated", &updated);
    Ok(())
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
pub fn import_profile(
    json: String,
    rt: State<'_, Arc<CadenceRuntime>>,
) -> Result<AppConfigStore, String> {
    let updated = {
        let mut store = rt.store.lock().unwrap_or_else(|p| p.into_inner());
        let new_id = format!("profile-{}", rt.now_ms());
        ProfileStorage::import_profile_json(&mut store, &json, new_id)?;
        store.clone()
    };
    ProfileStorage::save_atomic(&rt.config_path, &updated)?;
    let _ = rt.app.emit("cadence:store-updated", &updated);
    rt.emit_telemetry(true);
    Ok(updated)
}

#[tauri::command]
pub fn get_app_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}
