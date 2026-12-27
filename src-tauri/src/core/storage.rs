use std::collections::HashSet;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

static TMP_FILE_SEQ: AtomicU64 = AtomicU64::new(1);

use serde::{Deserialize, Serialize};

use crate::models::{AppConfigStore, MacroScript, MacroStep, Profile};

pub const CADENCE_SEQ_FORMAT: &str = "cadence-sequence";
pub const CADENCE_PROF_FORMAT: &str = "cadence-profile";
pub const EXPORT_SCHEMA_VERSION: u32 = 1;
pub const MAX_IMPORT_FILE_BYTES: usize = 4 * 1024 * 1024; // 4 MiB

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SequenceFileEnvelope {
    pub format: String,
    pub schema_version: u32,
    pub app_version: String,
    #[serde(default)]
    pub exported_at_ms: u64,
    pub sequence: MacroScript,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileFileEnvelope {
    pub format: String,
    pub schema_version: u32,
    pub app_version: String,
    #[serde(default)]
    pub exported_at_ms: u64,
    pub profile: Profile,
}

fn unix_ms_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn strip_ephemeral_hwnds_macro(m: &mut MacroScript) {
    m.captured_window_hwnd = None;
}

fn strip_ephemeral_hwnds_profile(p: &mut Profile) {
    p.target_window.hwnd = None;
    for m in &mut p.macro_config.macros {
        strip_ephemeral_hwnds_macro(m);
    }
}

fn ensure_unique_step_ids(steps: &mut [MacroStep], seen: &mut HashSet<String>, counter: &mut u64) {
    for step in steps.iter_mut() {
        let needs_new = step.id().trim().is_empty() || !seen.insert(step.id().to_string());
        if needs_new {
            *counter += 1;
            let new_id = format!("imp-{}", counter);
            seen.insert(new_id.clone());
            match step {
                MacroStep::MouseClick { id, .. }
                | MacroStep::MouseMove { id, .. }
                | MacroStep::MousePath { id, .. }
                | MacroStep::KeyTap { id, .. }
                | MacroStep::KeyDown { id, .. }
                | MacroStep::KeyUp { id, .. }
                | MacroStep::Delay { id, .. }
                | MacroStep::Group { id, .. } => *id = new_id,
            }
        }
        if let MacroStep::Group { steps: inner, .. } = step {
            ensure_unique_step_ids(inner, seen, counter);
        }
    }
}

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
        Self::save_atomic_sanitized(path, &clean)
    }

    /// Writes an already-sanitized config store atomically without cloning or re-sanitizing.
    pub fn save_atomic_sanitized(path: &Path, clean: &AppConfigStore) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create config dir: {}", e))?;
        }
        let json = serde_json::to_string_pretty(clean)
            .map_err(|e| format!("failed to serialize config: {}", e))?;
        Self::write_atomic_bytes(path, json.as_bytes())
    }

    pub fn write_atomic_bytes(path: &Path, bytes: &[u8]) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("failed to create directory: {}", e))?;
            }
        }
        let fname = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("cadence.tmp");
        let seq = TMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp_path = path.with_file_name(format!(".{}.{}.{}.tmp", fname, std::process::id(), seq));
        fs::write(&tmp_path, bytes)
            .map_err(|e| format!("failed to write temp file: {}", e))?;

        // Attempt atomic replace first; fallback to backup-swap if platform forbids direct overwrite.
        if fs::rename(&tmp_path, path).is_err() {
            let bak_path =
                path.with_file_name(format!(".{}.{}.{}.bak", fname, std::process::id(), seq));
            if path.exists() {
                let _ = fs::remove_file(&bak_path);
                let _ = fs::rename(path, &bak_path);
            }
            if let Err(e) = fs::rename(&tmp_path, path) {
                if bak_path.exists() {
                    let _ = fs::rename(&bak_path, path);
                }
                let _ = fs::remove_file(&tmp_path);
                return Err(format!("failed to finalize file save: {}", e));
            }
            let _ = fs::remove_file(&bak_path);
        }
        Ok(())
    }

    pub fn read_bounded_utf8(path: &Path) -> Result<String, String> {
        let file = File::open(path).map_err(|e| format!("failed to open file: {}", e))?;
        let meta = file
            .metadata()
            .map_err(|e| format!("failed to inspect file: {}", e))?;
        if !meta.is_file() {
            return Err("selected path is not a regular file".to_string());
        }
        if meta.len() > MAX_IMPORT_FILE_BYTES as u64 {
            return Err("file exceeds 4 MB limit".to_string());
        }
        let mut buf = Vec::with_capacity((meta.len() as usize).min(MAX_IMPORT_FILE_BYTES));
        file.take((MAX_IMPORT_FILE_BYTES + 1) as u64)
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read file: {}", e))?;
        if buf.len() > MAX_IMPORT_FILE_BYTES {
            return Err("file exceeds 4 MB limit".to_string());
        }
        String::from_utf8(buf).map_err(|_| "file must be valid UTF-8 text".to_string())
    }

    pub fn serialize_sequence_file(script: &MacroScript) -> Result<String, String> {
        let mut clean = script.clone();
        strip_ephemeral_hwnds_macro(&mut clean);
        clean.sanitize();
        let env = SequenceFileEnvelope {
            format: CADENCE_SEQ_FORMAT.to_string(),
            schema_version: EXPORT_SCHEMA_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            exported_at_ms: unix_ms_now(),
            sequence: clean,
        };
        serde_json::to_string(&env).map_err(|e| format!("failed to serialize sequence: {}", e))
    }

    pub fn deserialize_sequence_file(raw: &str, new_id: String) -> Result<MacroScript, String> {
        if raw.len() > MAX_IMPORT_FILE_BYTES {
            return Err("sequence file exceeds 4 MB limit".to_string());
        }
        let val: serde_json::Value =
            serde_json::from_str(raw).map_err(|e| format!("invalid sequence JSON: {}", e))?;
        let mut script: MacroScript = if val.get("format").is_some() {
            let env: SequenceFileEnvelope = serde_json::from_value(val)
                .map_err(|e| format!("invalid .cadseq envelope: {}", e))?;
            if env.format != CADENCE_SEQ_FORMAT {
                return Err(format!(
                    "expected '{}' file format, got '{}'",
                    CADENCE_SEQ_FORMAT, env.format
                ));
            }
            if env.schema_version == 0 || env.schema_version > EXPORT_SCHEMA_VERSION {
                return Err(format!(
                    "unsupported sequence schema version: {}",
                    env.schema_version
                ));
            }
            env.sequence
        } else {
            serde_json::from_value(val)
                .map_err(|e| format!("invalid legacy sequence JSON: {}", e))?
        };
        script.id = new_id;
        strip_ephemeral_hwnds_macro(&mut script);
        script.sanitize();
        let mut seen = HashSet::new();
        let mut counter = 0u64;
        ensure_unique_step_ids(&mut script.steps, &mut seen, &mut counter);
        Ok(script)
    }

    pub fn serialize_profile_file(
        store: &AppConfigStore,
        profile_id: &str,
    ) -> Result<String, String> {
        let mut profile = store
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "profile not found".to_string())?;
        strip_ephemeral_hwnds_profile(&mut profile);
        profile.sanitize();
        let env = ProfileFileEnvelope {
            format: CADENCE_PROF_FORMAT.to_string(),
            schema_version: EXPORT_SCHEMA_VERSION,
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            exported_at_ms: unix_ms_now(),
            profile,
        };
        serde_json::to_string(&env).map_err(|e| format!("failed to serialize profile: {}", e))
    }

    pub fn export_profile_json(store: &AppConfigStore, profile_id: &str) -> Result<String, String> {
        let mut profile = store
            .profiles
            .iter()
            .find(|p| p.id == profile_id)
            .cloned()
            .ok_or_else(|| "profile not found".to_string())?;
        strip_ephemeral_hwnds_profile(&mut profile);
        profile.sanitize();
        serde_json::to_string_pretty(&profile)
            .map_err(|e| format!("failed to export profile: {}", e))
    }

    pub fn import_profile_json(
        store: &mut AppConfigStore,
        json: &str,
        new_id: String,
    ) -> Result<(), String> {
        if json.len() > MAX_IMPORT_FILE_BYTES {
            return Err("profile JSON exceeds 4 MB limit".to_string());
        }
        let val: serde_json::Value =
            serde_json::from_str(json).map_err(|e| format!("invalid profile JSON: {}", e))?;
        let mut profile: Profile = if val.get("format").is_some() {
            let env: ProfileFileEnvelope = serde_json::from_value(val)
                .map_err(|e| format!("invalid .cadprof envelope: {}", e))?;
            if env.format != CADENCE_PROF_FORMAT {
                return Err(format!(
                    "expected '{}' file format, got '{}'",
                    CADENCE_PROF_FORMAT, env.format
                ));
            }
            if env.schema_version == 0 || env.schema_version > EXPORT_SCHEMA_VERSION {
                return Err(format!(
                    "unsupported profile schema version: {}",
                    env.schema_version
                ));
            }
            env.profile
        } else {
            serde_json::from_value(val)
                .map_err(|e| format!("invalid profile JSON: {}", e))?
        };
        if store.profiles.len() >= 100 {
            return Err("maximum profile limit reached".to_string());
        }
        if profile.macro_config.macros.len() > 200 {
            return Err("too many macros in profile".to_string());
        }
        profile.id = new_id;
        strip_ephemeral_hwnds_profile(&mut profile);
        profile.sanitize();
        let mut seen = HashSet::new();
        let mut counter = 0u64;
        for m in &mut profile.macro_config.macros {
            ensure_unique_step_ids(&mut m.steps, &mut seen, &mut counter);
        }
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
        assert!(loaded.profiles[0].macro_config.record_as_block);
    }

    #[test]
    fn cadseq_and_cadprof_envelopes_roundtrip_strip_hwnd_and_reject_wrong_format() {
        use crate::models::{MacroStep, MousePathPoint};

        let mut store = AppConfigStore::default();
        store.profiles[0].target_window.hwnd = Some(12345);
        store.profiles[0].target_window.process_name = Some("game.exe".to_string());

        let mut seq = store.profiles[0].macro_config.macros[0].clone();
        seq.name = "Boss Combo".to_string();
        seq.captured_window_hwnd = Some(67890);
        seq.captured_window_label = Some("game.exe".to_string());
        seq.steps = vec![MacroStep::Group {
            id: "grp-1".to_string(),
            name: "Capture".to_string(),
            steps: vec![
                MacroStep::KeyTap {
                    id: "dup".to_string(),
                    vk: 69,
                    label: "E".to_string(),
                    dwell_ms: 25,
                    extended: false,
                    ctrl: false,
                    alt: false,
                    shift: false,
                    repeat: 2,
                    delay_after_ms: 40,
                    enabled: true,
                },
                MacroStep::MousePath {
                    id: "dup".to_string(),
                    points: vec![
                        MousePathPoint { x: 10, y: 20, dt_ms: 0 },
                        MousePathPoint { x: 30, y: 40, dt_ms: 16 },
                    ],
                    delay_after_ms: 30,
                    enabled: true,
                },
            ],
            repeat: 1,
            delay_after_ms: 0,
            enabled: true,
        }];

        let raw_seq = ProfileStorage::serialize_sequence_file(&seq).expect("serialize .cadseq");
        let parsed = ProfileStorage::deserialize_sequence_file(&raw_seq, "macro-imp".to_string())
            .expect("deserialize .cadseq");
        assert_eq!(parsed.id, "macro-imp");
        assert_eq!(parsed.name, "Boss Combo");
        assert_eq!(parsed.captured_window_hwnd, None);
        assert_eq!(parsed.captured_window_label.as_deref(), Some("game.exe"));
        if let MacroStep::Group { steps, .. } = &parsed.steps[0] {
            assert_eq!(steps.len(), 2);
            assert_ne!(steps[0].id(), steps[1].id(), "duplicate step IDs regenerated");
        } else {
            panic!("expected Group step");
        }

        // Wrong format rejected cleanly
        let raw_prof =
            ProfileStorage::serialize_profile_file(&store, "default").expect("serialize .cadprof");
        assert!(ProfileStorage::deserialize_sequence_file(&raw_prof, "x".to_string()).is_err());

        // .cadprof roundtrip strips HWND and activates imported profile
        ProfileStorage::import_profile_json(&mut store, &raw_prof, "prof-imp".to_string())
            .expect("import .cadprof");
        assert_eq!(store.active_profile_id, "prof-imp");
        assert_eq!(store.active_profile().target_window.hwnd, None);
        assert_eq!(
            store.active_profile().target_window.process_name.as_deref(),
            Some("game.exe")
        );

        // Legacy bare Profile JSON still imports cleanly
        let legacy =
            ProfileStorage::export_profile_json(&store, "default").expect("export bare json");
        ProfileStorage::import_profile_json(&mut store, &legacy, "prof-legacy".to_string())
            .expect("import bare legacy json");
        assert_eq!(store.active_profile_id, "prof-legacy");

        // 4 MiB bound rejected
        let huge = "a".repeat(MAX_IMPORT_FILE_BYTES + 1);
        assert!(ProfileStorage::deserialize_sequence_file(&huge, "h".to_string()).is_err());
        assert!(ProfileStorage::import_profile_json(&mut store, &huge, "h".to_string()).is_err());
    }

    #[test]
    fn default_minimize_to_tray_is_false_and_sanitize_caps_collections() {
        let mut store = AppConfigStore::default();
        assert!(
            !store.ui.minimize_to_tray,
            "closing the main window must exit by default instead of hiding in tray"
        );
        for i in 0..150 {
            store
                .profiles
                .push(Profile::new_default(format!("p-{}", i), format!("P{}", i)));
        }
        for i in 0..250 {
            store.profiles[0]
                .macro_config
                .macros
                .push(MacroScript::new_empty(format!("m-{}", i), format!("M{}", i)));
        }
        store.sanitize();
        assert_eq!(store.profiles.len(), 100);
        assert_eq!(store.profiles[0].macro_config.macros.len(), 200);
    }

    #[test]
    fn write_atomic_bytes_handles_concurrent_writes_without_colliding() {
        use std::sync::Arc;
        use std::thread;

        let path = Arc::new(temp_config_path("concurrent"));
        let mut handles = Vec::new();
        for t in 0..8 {
            let p = Arc::clone(&path);
            handles.push(thread::spawn(move || {
                for i in 0..10 {
                    let payload = format!("{{\"t\":{},\"i\":{}}}", t, i);
                    let _ = ProfileStorage::write_atomic_bytes(&p, payload.as_bytes());
                }
            }));
        }
        for h in handles {
            h.join().expect("thread completes");
        }
        let final_content = fs::read_to_string(&*path).expect("final file exists");
        let parsed: serde_json::Value =
            serde_json::from_str(&final_content).expect("final file is valid complete JSON");
        assert!(parsed.get("t").is_some() && parsed.get("i").is_some());
        let _ = fs::remove_file(&*path);
    }
}
