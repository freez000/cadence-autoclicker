use std::fs;
use std::path::Path;

use crate::models::{AppConfigStore, Profile};

pub struct ProfileStorage;

impl ProfileStorage {
    pub fn load_or_default(path: &Path) -> AppConfigStore {
        let Ok(raw) = fs::read_to_string(path) else {
            return AppConfigStore::default();
        };
        match serde_json::from_str::<AppConfigStore>(&raw) {
            Ok(mut store) => {
                store.sanitize();
                store
            }
            Err(_) => AppConfigStore::default(),
        }
    }

    pub fn save_atomic(path: &Path, store: &AppConfigStore) -> Result<(), String> {
        let mut clean = store.clone();
        clean.sanitize();

        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create config dir: {}", e))?;
        }
        let json = serde_json::to_string_pretty(&clean)
            .map_err(|e| format!("failed to serialize config: {}", e))?;
        let tmp_path = path.with_extension(format!("json.{}.tmp", std::process::id()));
        fs::write(&tmp_path, json.as_bytes())
            .map_err(|e| format!("failed to write temp config: {}", e))?;

        // Attempt atomic replace first; fallback to backup-swap if platform forbids direct overwrite.
        if fs::rename(&tmp_path, path).is_err() {
            let bak_path = path.with_extension("json.bak");
            if path.exists() {
                let _ = fs::remove_file(&bak_path);
                let _ = fs::rename(path, &bak_path);
            }
            if let Err(e) = fs::rename(&tmp_path, path) {
                if bak_path.exists() {
                    let _ = fs::rename(&bak_path, path);
                }
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("failed to finalize config save: {}", e));
            }
            let _ = fs::remove_file(&bak_path);
        }
        Ok(())
    }

    pub fn export_profile_json(store: &AppConfigStore, profile_id: &str) -> Result<String, String> {
        let profile = store
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .ok_or_else(|| "profile not found".to_string())?;
        serde_json::to_string_pretty(profile)
            .map_err(|e| format!("failed to export profile: {}", e))
    }

    pub fn import_profile_json(
        store: &mut AppConfigStore,
        json: &str,
        new_id: String,
    ) -> Result<(), String> {
        const MAX_IMPORT_BYTES: usize = 2 * 1024 * 1024;
        if json.len() > MAX_IMPORT_BYTES {
            return Err("profile JSON exceeds 2 MB limit".to_string());
        }
        let mut profile: Profile = serde_json::from_str(json)
            .map_err(|e| format!("invalid profile JSON: {}", e))?;
        if store.profiles.len() >= 100 {
            return Err("maximum profile limit reached".to_string());
        }
        if profile.macro_config.macros.len() > 200 {
            return Err("too many macros in profile".to_string());
        }
        profile.id = new_id;
        profile.sanitize();
        let active_id = profile.id.clone();
        store.profiles.push(profile);
        store.active_profile_id = active_id;
        store.sanitize();
        Ok(())
    }

    pub fn delete_profile(store: &mut AppConfigStore, profile_id: &str) -> Result<(), String> {
        if store.profiles.len() <= 1 {
            return Err("cannot delete the last profile".to_string());
        }
        let before = store.profiles.len();
        store.profiles.retain(|p| p.id != profile_id);
        if store.profiles.len() == before {
            return Err("profile not found".to_string());
        }
        store.sanitize();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::time::{SystemTime, UNIX_EPOCH};

    use super::*;

    fn temp_config_path(tag: &str) -> std::path::PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir().join(format!("cadence_test_{}_{}.json", tag, nanos))
    }

    #[test]
    fn atomic_save_and_load_roundtrip_sanitizes_values() {
        let path = temp_config_path("roundtrip");
        let mut store = AppConfigStore::default();
        store.profiles[0].name = "  Gaming  ".to_string();
        store.profiles[0].mouse.cps = 999.0; // Should clamp to 250
        store.profiles[0].mouse.interval_ms = 0; // Should clamp to 1
        store.ui.anim_intensity = 5.0; // Should clamp to 1.5

        ProfileStorage::save_atomic(&path, &store).expect("save succeeds");
        let loaded = ProfileStorage::load_or_default(&path);

        assert_eq!(loaded.profiles[0].name, "Gaming");
        assert_eq!(loaded.profiles[0].mouse.cps, 250.0);
        assert_eq!(loaded.profiles[0].mouse.interval_ms, 1);
        assert_eq!(loaded.ui.anim_intensity, 1.5);

        let _ = fs::remove_file(&path);
    }

    #[test]
    fn export_import_and_delete_guard_work() {
        let mut store = AppConfigStore::default();
        let exported =
            ProfileStorage::export_profile_json(&store, "default").expect("export succeeds");
        ProfileStorage::import_profile_json(&mut store, &exported, "imported-1".to_string())
            .expect("import succeeds");
        assert_eq!(store.profiles.len(), 2);
        assert_eq!(store.active_profile_id, "imported-1");

        ProfileStorage::delete_profile(&mut store, "imported-1").expect("delete succeeds");
        assert_eq!(store.profiles.len(), 1);
        assert!(ProfileStorage::delete_profile(&mut store, "default").is_err());
    }

    #[test]
    fn corrupted_file_falls_back_to_default() {
        let path = temp_config_path("corrupt");
        fs::write(&path, "{not-json").unwrap();
        let loaded = ProfileStorage::load_or_default(&path);
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.active_profile_id, "default");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn sanitizes_nan_and_invalid_language_and_macro_speed() {
        let mut store = AppConfigStore::default();
        store.profiles[0].mouse.cps = f64::NAN;
        store.profiles[0].keyboard.kps = f64::INFINITY;
        store.profiles[0].macro_config.macros[0].speed_multiplier = 0.0;
        store.ui.language = "zz".to_string();
        store.ui.anim_speed = f64::NAN;
        store.sanitize();

        assert_eq!(store.profiles[0].mouse.cps, 12.0);
        assert_eq!(store.profiles[0].keyboard.kps, 8.0);
        assert_eq!(store.profiles[0].macro_config.macros[0].speed_multiplier, 0.1);
        assert_eq!(store.ui.language, "en");
        assert_eq!(store.ui.anim_speed, 1.0);
    }

    #[test]
    fn v03_defaults_and_backward_compat_deserialize() {
        let d = AppConfigStore::default();
        assert!(d.ui.show_3d_mouse, "3D mouse must default ON in v0.3.0");
        assert!(d.ui.show_3d_keyboard, "3D keyboard must default ON");
        assert!(d.ui.live_gui_preview, "live GUI preview must default ON");
        assert_eq!(d.ui.language, "en", "default language must be English in v0.3.0");
        assert!(d.profiles[0].mouse.show_fixed_reticle, "fixed reticle must default ON");
        assert_eq!(
            d.profiles[0].mouse.fixed_click_mode,
            crate::models::FixedClickMode::Background
        );

        // Ensure v0.1/v0.2 profiles.json without the new fields deserializes cleanly.
        let v01_json = serde_json::json!({
            "version": 1,
            "active_profile_id": "default",
            "profiles": [{
                "id": "default",
                "name": "Default",
                "mouse": {
                    "button": "left", "click_kind": "single", "rate_mode": "cps",
                    "cps": 12.0, "interval_ms": 83, "jitter_enabled": false, "jitter_ms": 8,
                    "position_mode": { "mode": "follow_cursor" }, "trigger_mode": "toggle",
                    "stop_condition": { "kind": "unlimited" }, "hotkey": null
                },
                "keyboard": d.profiles[0].keyboard,
                "macro_config": {
                    "active_macro_id": "macro-1",
                    "macros": [{
                        "id": "macro-1",
                        "name": "Seq",
                        "steps": [
                            { "type": "key_tap", "id": "s1", "vk": 69, "label": "E", "dwell_ms": 25 }
                        ],
                        "repeat_mode": { "mode": "once" },
                        "speed_multiplier": 1.0
                    }],
                    "record_delays": true,
                    "record_mouse_moves": false,
                    "play_hotkey": null,
                    "record_hotkey": null,
                    "trigger_mode": "toggle"
                },
                "target_window": d.profiles[0].target_window
            }],
            "ui": {
                "anim_preset": "mechanical", "anim_intensity": 1.0, "anim_speed": 1.0,
                "always_on_top": false, "minimize_to_tray": true, "language": "fr",
                "hud": d.ui.hud, "panic_hotkey": null
            }
        });
        let loaded: AppConfigStore = serde_json::from_value(v01_json).expect("v0.1 compat");
        assert!(loaded.ui.show_3d_keyboard);
        assert!(loaded.ui.show_3d_mouse);
        assert!(loaded.ui.live_gui_preview);
        assert!(loaded.profiles[0].mouse.show_fixed_reticle);
        assert_eq!(
            loaded.profiles[0].mouse.fixed_click_mode,
            crate::models::FixedClickMode::Background
        );
        let s0 = &loaded.profiles[0].macro_config.macros[0].steps[0];
        assert!(s0.is_enabled());
        assert_eq!(s0.repeat_count(), 1);
        assert_eq!(s0.delay_after(), 0);
        assert_eq!(loaded.profiles[0].macro_config.record_countdown_secs, 0);
        assert!(!loaded.profiles[0].macro_config.record_append);
    }
}
