use tauri::WebviewWindow;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    ICoreWebView2_19, ICoreWebView2_3, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW,
};
use webview2_com::TrySuspendCompletedHandler;
use windows_core::Interface;

/// Hints WebView2 to keep V8 heap and renderer caches in low-memory mode.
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

/// Hides the WebView2 controller, drops memory target to low, and asks Chromium to suspend
/// the hidden renderer while Cadence sits in the system tray.
pub fn suspend_webview_for_tray(window: &WebviewWindow) {
    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        let _ = controller.SetIsVisible(false);
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv19) = core.cast::<ICoreWebView2_19>() {
                let _ = wv19.SetMemoryUsageTargetLevel(COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW);
            }
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let handler = TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())));
                let _ = wv3.TrySuspend(&handler);
            }
        }
    });
}

/// Resumes a previously suspended WebView2 controller and makes it visible again.
pub fn resume_webview_from_tray(window: &WebviewWindow) {
    let _ = window.with_webview(|wv| unsafe {
        let controller = wv.controller();
        if let Ok(core) = controller.CoreWebView2() {
            if let Ok(wv3) = core.cast::<ICoreWebView2_3>() {
                let _ = wv3.Resume();
            }
        }
        let _ = controller.SetIsVisible(true);
    });
}
