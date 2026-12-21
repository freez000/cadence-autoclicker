pub mod commands;
pub mod core;
pub mod models;
pub mod platform;
pub mod runtime;

use std::sync::Arc;

use tauri::menu::{MenuBuilder, MenuItemBuilder};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Emitter, Manager, RunEvent, WindowEvent};

use crate::core::storage::ProfileStorage;
use crate::models::ModuleKind;
use crate::runtime::CadenceRuntime;

#[cfg(windows)]
struct SingleInstanceGuard(windows::Win32::Foundation::HANDLE);

#[cfg(windows)]
impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() && !self.0.0.is_null() {
            unsafe {
                let _ = windows::Win32::Foundation::CloseHandle(self.0);
            }
        }
    }
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    unsafe {
        let Ok(handle) = CreateMutexW(None, false, w!("Local\\CadenceSingleInstanceMutex"))
        else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            if let Ok(hwnd) = FindWindowW(None, w!("Cadence")) {
                if !hwnd.0.is_null() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                }
            }
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    #[cfg(windows)]
    let _instance_guard = match acquire_single_instance() {
        Some(g) => g,
        None => return,
    };

    let app = tauri::Builder::default()
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            let config_path = config_dir.join("profiles.json");

            let rt = CadenceRuntime::new(app.handle().clone(), config_path);

            // Register main root HWND for WebView2-safe anti-self-click protection.
            // The lazy HUD window registers/unregisters itself on create/destroy.
            #[cfg(windows)]
            if let Some(main_win) = app.get_webview_window("main") {
                if let Some(h) = crate::platform::hud_win32::extract_hwnd(&main_win) {
                    rt.set_own_hwnd("main", h);
                }
            }

            let toggle_item =
                MenuItemBuilder::with_id("toggle_mouse", "Start / Stop Mouse").build(app)?;
            let stop_all_item = MenuItemBuilder::with_id("stop_all", "Panic Stop All").build(app)?;
            let show_item = MenuItemBuilder::with_id("show_main", "Open Cadence").build(app)?;
            let hud_item = MenuItemBuilder::with_id("toggle_hud", "Toggle Floating HUD").build(app)?;
            let quit_item = MenuItemBuilder::with_id("quit", "Quit").build(app)?;

            let menu = MenuBuilder::new(app)
                .item(&toggle_item)
                .item(&stop_all_item)
                .separator()
                .item(&show_item)
                .item(&hud_item)
                .separator()
                .item(&quit_item)
                .build()?;

            let icon = app
                .default_window_icon()
                .cloned()
                .ok_or("missing default window icon")?;

            let _tray = TrayIconBuilder::with_id("main-tray")
                .icon(icon)
                .tooltip("Cadence - Idle")
                .menu(&menu)
                .show_menu_on_left_click(false)
                .on_menu_event(|app, event| {
                    let rt_arc = Arc::clone(app.state::<Arc<CadenceRuntime>>().inner());
                    match event.id().as_ref() {
                        "quit" => {
                            let app_handle = app.clone();
                            rt_arc.request_stop_all_nonblocking();
                            std::thread::spawn(move || {
                                rt_arc.shutdown();
                                app_handle.exit(0);
                            });
                        }
                        "show_main" => {
                            if let Some(w) = app.get_webview_window("main") {
                                let _ = w.unminimize();
                                let _ = w.show();
                                let _ = w.set_focus();
                            }
                        }
                        "toggle_mouse" => {
                            tauri::async_runtime::spawn_blocking(move || {
                                let _ = rt_arc.toggle_module(ModuleKind::Mouse);
                            });
                        }
                        "stop_all" => {
                            rt_arc.request_stop_all_nonblocking();
                            tauri::async_runtime::spawn_blocking(move || {
                                rt_arc.stop_all();
                            });
                        }
                        "toggle_hud" => {
                            let app_handle = app.clone();
                            tauri::async_runtime::spawn_blocking(move || {
                                let updated = {
                                    let mut s = rt_arc.store.lock().unwrap_or_else(|p| p.into_inner());
                                    s.ui.hud.visible = !s.ui.hud.visible;
                                    s.clone()
                                };
                                let _ = ProfileStorage::save_atomic(&rt_arc.config_path, &updated);
                                rt_arc.apply_hud(&updated.ui.hud);
                                let _ = app_handle.emit("cadence:store-updated", &updated);
                            });
                        }
                        _ => {}
                    }
                })
                .on_tray_icon_event(|tray, event| {
                    if let TrayIconEvent::Click {
                        button: MouseButton::Left,
                        button_state: MouseButtonState::Up,
                        ..
                    } = event
                    {
                        if let Some(w) = tray.app_handle().get_webview_window("main") {
                            let _ = w.unminimize();
                            let _ = w.show();
                            let _ = w.set_focus();
                        }
                    }
                })
                .build(app)?;

            rt.apply_window_settings();
            app.manage(rt);
            Ok(())
        })
        .on_window_event(|window, event| {
            if window.label() == "main" {
                match event {
                    WindowEvent::CloseRequested { api, .. } => {
                        let minimize_to_tray = window
                            .app_handle()
                            .try_state::<Arc<CadenceRuntime>>()
                            .map(|rt| {
                                rt.store
                                    .lock()
                                    .unwrap_or_else(|p| p.into_inner())
                                    .ui
                                    .minimize_to_tray
                            })
                            .unwrap_or(false);
                        if minimize_to_tray {
                            api.prevent_close();
                            let _ = window.hide();
                        }
                    }
                    WindowEvent::Resized(_) => {
                        // Belt-and-suspenders guard: main window must never stay maximized/fullscreen.
                        if window.is_maximized().unwrap_or(false) {
                            let _ = window.unmaximize();
                        }
                        if window.is_fullscreen().unwrap_or(false) {
                            let _ = window.set_fullscreen(false);
                        }
                    }
                    _ => {}
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_state,
            commands::save_store,
            commands::toggle_module,
            commands::stop_all,
            commands::test_pulse,
            commands::start_capture,
            commands::cancel_capture,
            commands::start_macro_recording_session,
            commands::cancel_macro_countdown,
            commands::stop_macro_recording,
            commands::list_open_windows,
            commands::apply_hud_settings,
            commands::save_hud_position,
            commands::set_always_on_top,
            commands::export_profile,
            commands::import_profile,
            commands::export_sequence_file,
            commands::import_sequence_file,
            commands::export_profile_file,
            commands::import_profile_file,
            commands::get_app_version,
        ])
        .build(tauri::generate_context!())
        .expect("error while building cadence application");

    app.run(|app_handle, event| {
        if let RunEvent::Exit = event {
            if let Some(rt) = app_handle.try_state::<Arc<CadenceRuntime>>() {
                rt.request_stop_all_nonblocking();
                rt.shutdown();
            }
        }
    });
}
