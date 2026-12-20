use crate::models::{GuardStatus, TargetWindowConfig};

use super::traits::WindowInfo;

#[derive(Debug, Clone, Default)]
pub struct OwnAppContext {
    pub own_pid: u32,
    pub own_hwnds: Vec<isize>,
    pub own_window_map: std::collections::HashMap<String, isize>,
}

impl OwnAppContext {
    pub fn set_hwnd(&mut self, label: impl Into<String>, hwnd: isize) {
        if hwnd == 0 {
            return;
        }
        self.own_window_map.insert(label.into(), hwnd);
        self.rebuild_list();
    }

    pub fn remove_hwnd(&mut self, label: &str) {
        if self.own_window_map.remove(label).is_some() {
            self.rebuild_list();
        }
    }

    fn rebuild_list(&mut self) {
        self.own_hwnds = self.own_window_map.values().copied().collect();
    }
}

pub struct SafetyPolicy;

impl SafetyPolicy {
    /// Checks both root PID and registered root HWNDs so WebView2 child windows
    /// (which belong to `msedgewebview2.exe`, a different PID) are always caught.
    pub fn is_own_window(win: &WindowInfo, own: &OwnAppContext) -> bool {
        (own.own_pid != 0 && win.root_pid == own.own_pid)
            || (win.root_hwnd != 0 && own.own_hwnds.contains(&win.root_hwnd))
    }

    /// Hotkey start is strictly forbidden while our own GUI has focus.
    pub fn can_start_via_hotkey(
        fg: Option<&WindowInfo>,
        own: &OwnAppContext,
    ) -> Result<(), GuardStatus> {
        if let Some(w) = fg {
            if Self::is_own_window(w, own) {
                return Err(GuardStatus::OwnAppFocused);
            }
        }
        Ok(())
    }

    pub fn matches_target(win: &WindowInfo, target: &TargetWindowConfig) -> bool {
        if !target.enabled {
            return true;
        }
        if let Some(target_hwnd) = target.hwnd {
            if win.root_hwnd == target_hwnd {
                return true;
            }
        }
        if let Some(ref proc_name) = target.process_name {
            if !proc_name.is_empty()
                && win.process_name.eq_ignore_ascii_case(proc_name)
            {
                if let Some(ref title_sub) = target.title_contains {
                    if !title_sub.is_empty() {
                        return win
                            .title
                            .to_lowercase()
                            .contains(&title_sub.to_lowercase());
                    }
                }
                return true;
            }
        }
        if target.hwnd.is_none() && target.process_name.is_none() {
            if let Some(ref title_sub) = target.title_contains {
                if !title_sub.is_empty() {
                    return win
                        .title
                        .to_lowercase()
                        .contains(&title_sub.to_lowercase());
                }
            }
            return true;
        }
        false
    }

    pub fn check_target_focus(
        fg: Option<&WindowInfo>,
        target: &TargetWindowConfig,
    ) -> Result<(), GuardStatus> {
        if !target.enabled || !target.pause_on_focus_loss {
            return Ok(());
        }
        match fg {
            None => Err(GuardStatus::TargetWindowLost),
            Some(w) => {
                if !Self::matches_target(w, target) {
                    Err(GuardStatus::TargetWindowLost)
                } else if w.is_minimized {
                    Err(GuardStatus::TargetWindowMinimized)
                } else {
                    Ok(())
                }
            }
        }
    }

    pub fn check_mouse_action(
        fg: Option<&WindowInfo>,
        cursor_win: Option<&WindowInfo>,
        fixed_point_win: Option<&WindowInfo>,
        target: &TargetWindowConfig,
        own: &OwnAppContext,
    ) -> Result<(), GuardStatus> {
        if let Some(w) = fg {
            if Self::is_own_window(w, own) {
                return Err(GuardStatus::OwnAppFocused);
            }
        }
        if let Some(fw) = fixed_point_win {
            if Self::is_own_window(fw, own) {
                return Err(GuardStatus::FixedPointOverGui);
            }
        } else if let Some(cw) = cursor_win {
            if Self::is_own_window(cw, own) {
                return Err(GuardStatus::CursorOverGui);
            }
        }
        Self::check_target_focus(fg, target)
    }

    pub fn check_keyboard_action(
        fg: Option<&WindowInfo>,
        target: &TargetWindowConfig,
        own: &OwnAppContext,
    ) -> Result<(), GuardStatus> {
        if let Some(w) = fg {
            if Self::is_own_window(w, own) {
                return Err(GuardStatus::OwnAppFocused);
            }
        }
        Self::check_target_focus(fg, target)
    }

    /// Background fixed-point clicking does NOT move the physical cursor or steal focus.
    /// It may fire even while Cadence or another app is focused, as long as the destination
    /// window itself is not Cadence (catching WebView2 subprocesses via GA_ROOT) and any
    /// locked target window still exists and is not minimized.
    pub fn check_background_mouse_action(
        dest_win: Option<&WindowInfo>,
        target: &TargetWindowConfig,
        own: &OwnAppContext,
    ) -> Result<(), GuardStatus> {
        let Some(dw) = dest_win else {
            return Err(GuardStatus::TargetWindowLost);
        };
        if Self::is_own_window(dw, own) {
            return Err(GuardStatus::FixedPointOverGui);
        }
        if target.enabled {
            if !Self::matches_target(dw, target) {
                return Err(GuardStatus::TargetWindowLost);
            }
            if dw.is_minimized {
                return Err(GuardStatus::TargetWindowMinimized);
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn own_ctx() -> OwnAppContext {
        let mut ctx = OwnAppContext {
            own_pid: 4242,
            own_hwnds: Vec::new(),
            own_window_map: std::collections::HashMap::new(),
        };
        ctx.set_hwnd("main", 1001);
        ctx.set_hwnd("hud", 1002);
        ctx
    }

    fn win(hwnd: isize, pid: u32, proc_name: &str, title: &str) -> WindowInfo {
        WindowInfo {
            root_hwnd: hwnd,
            root_pid: pid,
            title: title.to_string(),
            process_name: proc_name.to_string(),
            is_minimized: false,
        }
    }

    #[test]
    fn blocks_when_own_pid_is_foreground() {
        let own = own_ctx();
        let fg = win(9999, 4242, "cadence.exe", "Cadence");
        assert_eq!(
            SafetyPolicy::can_start_via_hotkey(Some(&fg), &own),
            Err(GuardStatus::OwnAppFocused)
        );
        assert_eq!(
            SafetyPolicy::check_keyboard_action(Some(&fg), &TargetWindowConfig::default(), &own),
            Err(GuardStatus::OwnAppFocused)
        );
    }

    #[test]
    fn catches_webview2_child_pid_via_root_hwnd() {
        let own = own_ctx();
        let game = win(2000, 7777, "game.exe", "Game");
        // Simulated WebView2 subprocess PID (9999 != 4242) whose GA_ROOT HWND is our window (1001)
        let webview_hit = win(1001, 9999, "msedgewebview2.exe", "Cadence");
        assert_eq!(
            SafetyPolicy::check_mouse_action(
                Some(&game),
                Some(&webview_hit),
                None,
                &TargetWindowConfig::default(),
                &own
            ),
            Err(GuardStatus::CursorOverGui)
        );
    }

    #[test]
    fn blocks_fixed_point_landing_on_own_gui() {
        let own = own_ctx();
        let game = win(2000, 7777, "game.exe", "Game");
        let gui_hit = win(1002, 8888, "msedgewebview2.exe", "Cadence HUD");
        assert_eq!(
            SafetyPolicy::check_mouse_action(
                Some(&game),
                Some(&game),
                Some(&gui_hit),
                &TargetWindowConfig::default(),
                &own
            ),
            Err(GuardStatus::FixedPointOverGui)
        );
    }

    #[test]
    fn enforces_target_window_lock_and_minimized_check() {
        let own = own_ctx();
        let target = TargetWindowConfig {
            enabled: true,
            hwnd: Some(5000),
            process_name: Some("notepad.exe".to_string()),
            title_contains: None,
            pause_on_focus_loss: true,
        };
        let other = win(2000, 7777, "browser.exe", "Docs");
        let mut notepad = win(5000, 3333, "notepad.exe", "Notes");

        assert_eq!(
            SafetyPolicy::check_mouse_action(Some(&other), Some(&other), None, &target, &own),
            Err(GuardStatus::TargetWindowLost)
        );
        assert_eq!(
            SafetyPolicy::check_mouse_action(Some(&notepad), Some(&notepad), None, &target, &own),
            Ok(())
        );
        notepad.is_minimized = true;
        assert_eq!(
            SafetyPolicy::check_mouse_action(Some(&notepad), Some(&notepad), None, &target, &own),
            Err(GuardStatus::TargetWindowMinimized)
        );
    }

    #[test]
    fn matches_target_by_title_substring_case_insensitive() {
        let target = TargetWindowConfig {
            enabled: true,
            hwnd: None,
            process_name: None,
            title_contains: Some("notepad".to_string()),
            pause_on_focus_loss: true,
        };
        let matching = win(7000, 1234, "editor.exe", "Untitled - Notepad");
        let non_matching = win(7001, 1234, "editor.exe", "Calculator");
        assert!(SafetyPolicy::matches_target(&matching, &target));
        assert!(!SafetyPolicy::matches_target(&non_matching, &target));
    }

    #[test]
    fn own_app_context_adds_and_removes_lazy_hud_hwnd() {
        let mut own = own_ctx();
        assert!(own.own_hwnds.contains(&1002));
        own.remove_hwnd("hud");
        assert!(!own.own_hwnds.contains(&1002));
        assert!(own.own_hwnds.contains(&1001));
    }

    #[test]
    fn background_mouse_allows_non_own_dest_even_when_own_focused() {
        let own = own_ctx();
        let game = win(2000, 7777, "game.exe", "Game");
        let gui_hit = win(1001, 9999, "msedgewebview2.exe", "Cadence");

        assert_eq!(
            SafetyPolicy::check_background_mouse_action(
                Some(&game),
                &TargetWindowConfig::default(),
                &own
            ),
            Ok(())
        );
        assert_eq!(
            SafetyPolicy::check_background_mouse_action(
                Some(&gui_hit),
                &TargetWindowConfig::default(),
                &own
            ),
            Err(GuardStatus::FixedPointOverGui)
        );
        assert_eq!(
            SafetyPolicy::check_background_mouse_action(
                None,
                &TargetWindowConfig::default(),
                &own
            ),
            Err(GuardStatus::TargetWindowLost)
        );

        let target = TargetWindowConfig {
            enabled: true,
            hwnd: Some(2000),
            process_name: Some("game.exe".to_string()),
            title_contains: None,
            pause_on_focus_loss: true,
        };
        let mut min_game = game.clone();
        min_game.is_minimized = true;
        assert_eq!(
            SafetyPolicy::check_background_mouse_action(Some(&min_game), &target, &own),
            Err(GuardStatus::TargetWindowMinimized)
        );
    }
}
