use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
    COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
};
use webview2_com::TrySuspendCompletedHandler;
use windows_core::Interface;

/// Hints WebView2 to shed idle caches and compact V8/Blink memory when unfocused.
pub fn set_webview_low_memory(window: &WebviewWindow) {
    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
        }
    });
}

/// Restores normal WebView2 caching/responsiveness while the window is actively focused.
pub fn set_webview_normal_memory(window: &WebviewWindow) {
    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ =
                    wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
            }
        }
    });
}

/// Hides the WebView2 controller and asks Chromium to suspend the hidden renderer while
/// Cadence is minimized to taskbar or hidden in the system tray.
pub fn suspend_webview_for_tray(window: &WebviewWindow) {
    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        let _ = controller.SetIsVisible(false);
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = wv3.TrySuspend(&handler);
            }
        }
    });
}

/// Resumes a previously suspended WebView2 controller, restores visibility, and returns
/// memory target level to normal for active interaction.
pub fn resume_webview_from_tray(window: &WebviewWindow) {
    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ =
                    wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL);
            }
        }
        let _ = controller.SetIsVisible(true);
    });
}
