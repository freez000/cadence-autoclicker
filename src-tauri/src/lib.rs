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
fn restore_cadence_instance_window() {
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetWindowTextW, GetWindowThreadProcessId, SetForegroundWindow, ShowWindow,
        SW_RESTORE,
    };

    unsafe extern "system" fn cb(hwnd: HWND, _lparam: LPARAM) -> BOOL {
        let mut title_buf = [0u16; 32];
        let title_len = GetWindowTextW(hwnd, &mut title_buf);
        if title_len <= 0 {
            return BOOL(1);
        }
        let title = String::from_utf16_lossy(&title_buf[..title_len as usize]);
        if title != "Cadence" {
            return BOOL(1);
        }
        let mut pid: u32 = 0;
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == 0 {
            return BOOL(1);
        }
        if let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut path_buf = vec![0u16; 512];
            let mut path_len = path_buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                proc_h,
                PROCESS_NAME_WIN32,
                PWSTR(path_buf.as_mut_ptr()),
                &mut path_len,
            )
            .is_ok();
            let _ = CloseHandle(proc_h);
            if ok && path_len > 0 {
                let path = String::from_utf16_lossy(&path_buf[..path_len as usize]);
                let exe = path.rsplit(['\\', '/']).next().unwrap_or("");
                if exe.eq_ignore_ascii_case("cadence.exe") {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                    let _ = SetForegroundWindow(hwnd);
                    return BOOL(0);
                }
            }
        }
        BOOL(1)
    }

    unsafe {
        let _ = EnumWindows(Some(cb), LPARAM(0));
    }
}

#[cfg(windows)]
fn acquire_single_instance() -> Option<SingleInstanceGuard> {
    use windows::core::w;
    use windows::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS};
    use windows::Win32::System::Threading::CreateMutexW;

    unsafe {
        let Ok(handle) = CreateMutexW(None, false, w!("Local\\CadenceSingleInstanceMutex"))
        else {
            return None;
        };
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = windows::Win32::Foundation::CloseHandle(handle);
            restore_cadence_instance_window();
            return None;
        }
        Some(SingleInstanceGuard(handle))
    }
}

fn restore_main_window(app: &tauri::AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        #[cfg(windows)]
        crate::platform::webview_mem_win32::resume_webview_from_tray(&w);
        if let Some(rt) = app.try_state::<Arc<CadenceRuntime>>() {
            rt.main_suspended
                .store(false, std::sync::atomic::Ordering::Release);
            rt.main_visible
                .store(true, std::sync::atomic::Ordering::Release);
            rt.emit_telemetry(true);
        }
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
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
            // Native Win32 HUD registers/unregisters itself automatically on start/shutdown.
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
                            if rt_arc.is_shutting_down() {
                                return;
                            }
                            if let Some(hud) = app.get_webview_window("hud") {
                                rt_arc.remove_own_hwnd("hud");
                                let _ = hud.destroy();
                            }
                            let app_handle = app.clone();
                            rt_arc.request_stop_all_nonblocking();
                            std::thread::spawn(move || {
                                rt_arc.shutdown();
                                app_handle.exit(0);
                            });
                        }
                        "show_main" => {
                            restore_main_window(app);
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
                                let _save_guard =
                                    rt_arc.save_lock.lock().unwrap_or_else(|p| p.into_inner());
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
                        restore_main_window(tray.app_handle());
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
                        let app_handle = window.app_handle();
                        let minimize_to_tray = app_handle
                            .try_state::<Arc<CadenceRuntime>>()
                            .map(|rt| {
                                rt.minimize_to_tray
                                    .load(std::sync::atomic::Ordering::Acquire)
                            })
                            .unwrap_or(false);
                        if minimize_to_tray {
                            api.prevent_close();
                            if let Some(rt) = app_handle.try_state::<Arc<CadenceRuntime>>() {
                                rt.main_visible
                                    .store(false, std::sync::atomic::Ordering::Release);
                                rt.main_suspended
                                    .store(true, std::sync::atomic::Ordering::Release);
                                if rt.has_active_capture() {
                                    rt.cancel_capture();
                                }
                            }
                            let _ = window.hide();
                            #[cfg(windows)]
                            if let Some(main_win) = app_handle.get_webview_window("main") {
                                crate::platform::webview_mem_win32::suspend_webview_for_tray(
                                    &main_win,
                                );
                            }
                        } else {
                            if let Some(rt) = app_handle.try_state::<Arc<CadenceRuntime>>() {
                                if rt.has_active_capture() {
                                    rt.cancel_capture();
                                }
                                rt.remove_own_hwnd("hud");
                                rt.request_stop_all_nonblocking();
                            }
                            if let Some(hud) = app_handle.get_webview_window("hud") {
                                let _ = hud.destroy();
                            }
                        }
                    }
                    WindowEvent::Focused(focused) => {
                        #[cfg(windows)]
                        {
                            let app_handle = window.app_handle();
                            if let (Some(rt), Some(main_win)) = (
                                app_handle.try_state::<Arc<CadenceRuntime>>(),
                                app_handle.get_webview_window("main"),
                            ) {
                                if *focused {
                                    if rt
                                        .main_suspended
                                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                                    {
                                        rt.main_visible
                                            .store(true, std::sync::atomic::Ordering::Release);
                                        crate::platform::webview_mem_win32::resume_webview_from_tray(
                                            &main_win,
                                        );
                                        rt.emit_telemetry(true);
                                    } else {
                                        crate::platform::webview_mem_win32::set_webview_normal_memory(
                                            &main_win,
                                        );
                                    }
                                } else if rt
                                    .main_visible
                                    .load(std::sync::atomic::Ordering::Acquire)
                                    && !rt
                                        .main_suspended
                                        .load(std::sync::atomic::Ordering::Acquire)
                                {
                                    crate::platform::webview_mem_win32::set_webview_low_memory(
                                        &main_win,
                                    );
                                }
                            }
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
                        #[cfg(windows)]
                        {
                            let app_handle = window.app_handle();
                            if let (Some(rt), Some(main_win)) = (
                                app_handle.try_state::<Arc<CadenceRuntime>>(),
                                app_handle.get_webview_window("main"),
                            ) {
                                if window.is_minimized().unwrap_or(false) {
                                    if !rt
                                        .main_suspended
                                        .swap(true, std::sync::atomic::Ordering::AcqRel)
                                    {
                                        rt.main_visible
                                            .store(false, std::sync::atomic::Ordering::Release);
                                        crate::platform::webview_mem_win32::suspend_webview_for_tray(
                                            &main_win,
                                        );
                                    }
                                } else if window.is_visible().unwrap_or(false)
                                    && rt
                                        .main_suspended
                                        .swap(false, std::sync::atomic::Ordering::AcqRel)
                                {
                                    rt.main_visible
                                        .store(true, std::sync::atomic::Ordering::Release);
                                    crate::platform::webview_mem_win32::resume_webview_from_tray(
                                        &main_win,
                                    );
                                    rt.emit_telemetry(true);
                                }
                            }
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
