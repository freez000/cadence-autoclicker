# Changelog

All notable changes to Cadence are documented in this file.

The format follows Keep a Changelog, and this project adheres to Semantic Versioning.

## [0.4.3] - 2026-12-20

### Fixed
- **Live Capture recording outside Cadence & desktop clicks** (`src-tauri/src/runtime.rs`, `src-tauri/src/platform/windows.rs`):
  - Removed the `!own_focused` gate that dropped mouse moves, keys, and the very first click outside Cadence (Windows fires `WH_MOUSE_LL` before updating `GetForegroundWindow`).
  - Added lock-free, `SendMessage`-free `root_hwnd_pid_at_point` and `foreground_root_hwnd_pid` helpers so Live Capture rejects only events physically landing on Cadence's own HWND/PID at 60+ Hz without stalling on hung windows.
  - Released keyboard focus from popover controls when starting capture so Space/Enter cannot re-click **Start capture**.
- **`F9` stop hotkey reliability** (`src-tauri/src/core/trigger.rs`, `src-tauri/src/runtime.rs`, `src/App.tsx`):
  - Added `macro_countdown` to `ModuleRunningFlags` so pressing `F9` during countdown stops cleanly instead of restarting a fresh countdown.
  - Fixed backup `GetAsyncKeyState` polling to run on a fixed `40ms` cadence outside `RecvTimeoutError::Timeout` (never starved by 62 Hz `MouseMove`), armed only after the stop key is seen released once (`rec_stop_armed`) so holding `F9` on start never instantly aborts.
  - Added fallback `VK_F9` (`0x78`) + `panic_hotkey` exit when `record_hotkey` is cleared (`None`), OS auto-repeat deduplication in `TriggerStateMachine`, DOM `keydown` fallback in `App.tsx`, and unified `handleStopMacroRecord` to always invoke `stopMacroRecording()`.
- **Single-Instance Guard** (`src-tauri/src/lib.rs`): added session-scoped `Local\CadenceSingleInstanceMutex` (`CloseHandle` on drop, `Win32_Security` feature) preventing competing `cadence.exe` processes in System Tray from colliding on hooks and `F9`.
- **Resolved Old/New Record UI & Mode Conflicts** (`src-tauri/src/models/macro_model.rs`, `src-tauri/src/commands.rs`, `src/components/MacroTab.tsx`, `src/lib/tauriBridge.ts`, `src/lib/i18n.ts`):
  - Persisted `record_mode` (`live` | `window`) in `MacroProfileConfig` so the `F9` hotkey and Record popover share one unified session configuration; removed unused legacy `start_macro_recording` command.
  - Renamed right sidebar section from **Playback & recording** to **Playback**, validated `captured_window_hwnd` strictly against live open windows (disabling **Start capture** on stale/dead HWNDs), and added a live window picker + refresh inside `BackgroundWindow` replay.
- **Full-Stack Macro Debugger Fixes**:
  - Added `TrackingInjector` in `runtime.rs` releasing all still-held keys (including inside `MacroStep::Group` blocks, chords, or stopped delays) in reverse order on worker exit, plus `MacroRecorder.stop()` auto-closing unpaired `KeyDown` steps.
  - Added `should_stop()` checks inside all `MouseClick` / `KeyTap` repeat loops, waited/retried on `GuardBlocked` instead of skipping `Direct` + `Once` macro steps, hid the Pick Point reticle in `CapturedPoint`, made `BackgroundWindow` `MouseMove`/`MousePath` preserve `delay_after()`, and checked `is_minimized` in background macro replay.
  - Added `mouse_move` Inspector (X/Y steppers, Pick button, Delay after), `key_down`/`key_up` Delay after stepper, local draft commit for `Group` name, recursive `Apply all` inside `Group` blocks, AZERTY-aware `domEventToLayoutVk` + `isExtendedVk`, `.macro-row-wrap` drag refs, auto-removal of empty `Group`/`MousePath` after deleting last item, `unique_epoch_id` collision-free import IDs, and `async start_macro_recording_session`.

### Changed
- **Removed floating `REC | STOP: F9` / countdown pill** (`src-tauri/src/platform/rec_border_win32.rs`, `src-tauri/Cargo.toml`): kept strictly the 4 clean click-through blue border strips (`#3b82f6`, `4px`, DWM extended bounds + monitor clamp) and removed the unused `Win32_UI_HiDpi` feature flag.
- **Active profile card styling** (`src/styles/app.css`): changed `.profile-card[data-active="true"]` to neutral `var(--bg-surface)` background so only the green border and green **Active** pill badge highlight the active profile.

### Verification
- Clippy: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` -> 0 warnings, 0 errors.
- Rust unit tests: 54 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Frontend tests: 3 files, 20 passed, 0 failed (`npm test`).
- Vite production build: built cleanly in `1.44s` (standalone) / `1.28s` (Tauri pre-build).
- Release binary: `src-tauri/target/release/cadence.exe` (`4.32 MB` / `4,527,616` bytes), built cleanly in `1m 08s` with 0 warnings.
- Live smoke test: `PID 33088`, `HasExited: False`, `Responding: True`, Working Set `29.6 MB`, Private Memory `8.6 MB`, `Stopped cleanly: True`.
- Production npm audit: 0 vulnerabilities (`npm audit --omit=dev`).
- Audits: Backend Security **PASS** (`rec_stop_armed` + `TrackingInjector` fixes applied), Frontend Security **PASS**, QA Auditor v0.4.3 **7/7 PASS**, Final Security/Privacy/Leak/Dependency Audit **PASS** (`windows 0.101.0` direct, `+Win32_Security` / `-Win32_UI_HiDpi`, zero new crates/npm deps, 0 secrets/paths/emails/emojis/network/exec/XSS, `Capture/` untouched).

## [0.4.2] - 2026-12-20

### Added
- **Proprietary `.cadseq` / `.cadprof` File Format & Native Windows Explorer Dialogs** (`src-tauri/src/platform/file_dialog_win32.rs`, `src-tauri/src/core/storage.rs`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/Cargo.toml`):
  - Added versioned compact UTF-8 JSON envelopes (`cadence-sequence` / `cadence-profile`, `schema_version: 1`) with legacy bare `.json` import fallback, 4 MiB TOCTOU-safe bounded reads (`file.metadata()` after open + `File::take`), atomic writes, strict format/version checks, duplicate/empty step ID regeneration, and ephemeral Win32 `HWND` stripping on both export and import.
  - Added native Vista+/Win10/Win11 Explorer dialogs via `IFileOpenDialog` / `IFileSaveDialog` on a dedicated short-lived STA COM thread (`ComStaGuard` + `CoTaskMemPwstr` RAII drop order, `SetClientGuid` per category, filename sanitization against illegal chars & reserved device names, `DialogOpenGuard` concurrency lock, and basename-only return).
  - Zero new Cargo crates: added only 4 `windows 0.101.0` feature flags (`Win32_System_Com`, `Win32_UI_Shell`, `Win32_UI_Shell_Common`, `Win32_UI_HiDpi`).
- **Expandable & Decomposable Macro Blocks** (`src-tauri/src/models/macro_model.rs`, `src-tauri/src/core/engine.rs`, `src-tauri/src/runtime.rs`, `src/components/MacroTab.tsx`):
  - Added `MacroStep::Group` with bounded sanitization (flattened nesting depth, `MAX_MACRO_STEPS = 2_000`, `MAX_GROUP_STEPS = 500`, global `MAX_TOTAL_PATH_POINTS = 25_000`), repeat & `delay_after_ms` support, and `should_stop()` checks between children/repeats.
  - Added **Capture as expandable block** toggle (`record_as_block`, default `true`) in the Record popover and **Wrap as block** button in the quick-sequence bar.
  - Added chevron expand/collapse drawers for `Group` (including nested `MousePath`) and `MousePath` blocks (inline point rendering capped at `60` with **Show all** toggle), plus inline and inspector **Decompose block** (`Ungroup`) flattening in place.
- **Macro Toolbar Sequence Import & Export** (`src/components/MacroTab.tsx`): placed **Import (`.cadseq`)** and **Export (`.cadseq`)** buttons in the left toolbar cluster immediately after the Trash button (separated by a hairline divider) with inline status/error toast feedback.
- **Settings -> Profiles File Explorer Import & Export** (`src/components/SettingsTab.tsx`, `src/App.tsx`): added **Import file** / **Export file** (`.cadprof` / `.json`) buttons alongside JSON editor import and a **Reset** button when dirty.

### Changed
- **Redesigned Win32 Floating Recording & Countdown Pill** (`src-tauri/src/platform/rec_border_win32.rs`): replaced the flat rectangle with a 32-bit premultiplied BGRA DIB (`CreateDIBSection`) + `UpdateLayeredWindow(ULW_ALPHA)` true capsule featuring SDF anti-aliased corners, soft drop shadow, subtle top sheen, radial glowing crimson (`REC`) / amber (`STARTING IN`) status dot, 1px vertical divider, rounded keycap/countdown badge (`[ F9 ]` / `[ 3 ]`), ClearType text, and Per-Monitor DPI scaling (`GetDpiForMonitor`). Removed `SetLayeredWindowAttributes` from the pill HWND (kept only on the 4 blue border strips).
- **Auto-Show Profile JSON & Green Active Badge** (`src/components/SettingsTab.tsx`, `src/styles/app.css`): opening **Settings -> Profiles** immediately renders the active profile's syntax-highlighted JSON with dirty tracking; the active profile card displays a distinct emerald pill badge with glowing green dot (`.profile-active-badge` / `.profile-active-dot`).

### Fixed
- **Multi-profile card compression bug** (`src/styles/app.css`): added `flex: 0 0 auto; flex-shrink: 0;` to `.profile-card` and `.profiles-cards-scroll` so creating many profiles scrolls cleanly instead of squashing cards.
- Hardened backend based on security audit: `file.metadata()` after `File::open`, `script.sanitize()` before `ensure_unique_step_ids`, skipping trailing group sleep when `should_stop()` is active, and `pill_w` clamp + `checked_mul` for DIB buffer allocation.

### Verification
- Clippy: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` -> 0 warnings, 0 errors.
- Rust unit tests: 51 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Frontend tests: 3 files, 19 passed, 0 failed (`npm test`).
- Vite production build: built cleanly in `1.22s` (standalone) / `1.31s` (Tauri pre-build).
- Release binary: `src-tauri/target/release/cadence.exe` (`4.31 MB` / `4,523,520` bytes), built cleanly in `1m 07s` with 0 warnings.
- Live smoke test: `PID 32332`, `HasExited: False`, `Responding: True`, Working Set `30.0 MB`, Private Memory `7.7 MB`, `Stopped cleanly: True`.
- Production npm audit: 0 vulnerabilities (`npm audit --omit=dev`).
- Audits: Backend Security **PASS**, Frontend Security **PASS**, QA Auditor v0.4.2 **8/8 PASS**, Final Security/Privacy/Leak/Dependency Audit **PASS** (`windows 0.101.0` + 4 features only, zero new crates/npm deps, 0 secrets/paths/emails/emojis/network/exec/XSS, `Capture/` untouched).

## [0.4.1] - 2026-12-20

### Added
- **Grouped `MousePath` recording block** (`src-tauri/src/models/macro_model.rs`, `src-tauri/src/core/macro_recorder.rs`, `src-tauri/src/core/engine.rs`, `src/components/MacroTab.tsx`):
  - Pass 3 of `compact_recorded_steps` groups runs of 2+ consecutive enabled `MouseMove` steps into a single `MacroStep::MousePath` block preserving exact per-point `dt_ms` (clamped to `60_000 ms`, max `5_000` points enforced immediately on compaction and in `sanitize()`) and trailing `delay_after_ms`.
  - Added compact `Mouse path` timeline row (`N pts (x1,y1 -> x2,y2)`), duration calculation, and inspector summary.
  - `Direct` replay checks `SafetyPolicy::check_mouse_action` per point and aborts immediately on Panic Stop / Stop via `execute_macro_step_with_stop`; `BackgroundWindow` replay skips physical cursor movement.
- **Unthrottled live green step sweep** (`src-tauri/src/runtime.rs`, `src/lib/tauriBridge.ts`, `src/App.tsx`, `src/styles/app.css`):
  - Emits unthrottled `"cadence:macro-step"` (`Option<usize>`) right before every enabled macro step (cleared to `None` on explicit stop and worker exit) so even fast steps flash emerald green immediately.
  - Upgraded `.macro-row[data-executing="true"]` CSS to override hover and selected states with crisp emerald highlight and `3px` left accent bar.
- **Full-height VS Code-style JSON editor** (`src/components/ui/JsonCodeEditor.tsx`, `src/components/SettingsTab.tsx`, `src/styles/app.css`):
  - Profiles JSON panel now fills all remaining vertical space with `resize: none`, overlaid scroll-synced transparent `<textarea>` over pure React-tokenized `<pre>` highlighting keys (`#9cdcfe`), strings (`#ce9178`), numbers (`#b5cea8`), booleans/null (`#569cd6`), and punctuation (`#808080`) with zero `dangerouslySetInnerHTML`.

### Changed
- **Live-moving pointer drag-and-drop** (`src/components/MacroTab.tsx`, `src/styles/app.css`): dragged macro row physically follows the pointer (`translateY(dragOffsetY)`, elevated `z-index` and drop shadow, zero blue drop line) and swaps in real time with neighboring rows across midpoints (including multi-row fast drags).
- **Cleaner stop-key note in Macro Record popover** (`src/components/MacroTab.tsx`, `src/lib/i18n.ts`, `src/styles/app.css`): replaced the wordy 2-line blue note with a compact single-row pill (`Blue frame · Press [F9] to stop` / `Cadre bleu · Touche [F9] pour arrêter`).
- **Localized default creation names** (`src/App.tsx`, `src/components/MacroTab.tsx`, `src/lib/i18n.ts`): newly created profiles, sequences, and duplicates now follow the active UI language (`Profile`/`Profil`, `Sequence`/`Séquence`, `copy`/`copie`).

### Fixed
- **Window-targeted blue recording border** (`src-tauri/src/platform/rec_border_win32.rs`, `src-tauri/src/runtime.rs`): uses `DwmGetWindowAttribute(DWMWA_EXTENDED_FRAME_BOUNDS)` (stripping Win10/11 invisible shadow frame) with `GetWindowRect` fallback, skips minimized windows (`IsIconic`), clamps bounds to the window's monitor (`MonitorFromWindow` + `GetMonitorInfoW`), waits `40ms` after `focus_window`, and re-asserts `HWND_TOPMOST` every `100ms`.
- Fixed `pointerdown` anchor fallback using `Number.isFinite(e.clientY)` for cross-browser / JSDOM drag reliability.

### Verification
- Clippy: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` -> 0 warnings, 0 errors.
- Rust unit tests: 47 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Frontend tests: 3 files, 18 passed, 0 failed (`npm test`).
- Vite production build: built cleanly in `1.18s` (standalone) / `1.27s` (Tauri pre-build).
- Release binary: `src-tauri/target/release/cadence.exe` (`4.17 MB` / `4,369,920` bytes), built cleanly in `57.66s` with 0 warnings.
- Live smoke test: `PID 35264`, `HasExited: False`, `Responding: True`, Working Set `31.4 MB`, Private Memory `8.2 MB`, `Stopped cleanly: True`.
- Production npm audit: 0 vulnerabilities (`npm audit --omit=dev`).
- Audits: Backend Security **PASS** (resolved `MousePath` immediate truncation & stop-abort advisory notes), Frontend Security **PASS**, Final Security/Privacy/Leak/Dependency Audit **PASS** (`windows 0.101.0` direct, 0 secrets/paths/emails/emojis/network/XSS, `Capture/` untouched), QA Auditor **7/7 PASS**.

## [0.4.0] - 2026-12-20

### Added
- **Macro Record Sub-Menu & Blue Win32 Recording Overlay** (`src-tauri/src/platform/rec_border_win32.rs`, `src/components/MacroTab.tsx`):
  - Clicking **Record** opens a compact popover offering **Live capture** (full screen) or **Game window** capture (pick any open window + refresh).
  - Pure-Win32 layered click-through blue border (`#3b82f6`, 4px strips, `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW`) and top-center pill showing `STARTING IN 3/2/1` during countdown and `REC | STOP: <KEY>` during capture. Tracks moved/resized target windows automatically and cleans up via `shutdown()` + `Drop`.
  - **Exclusive Stop-Key Lock** (`src-tauri/src/core/trigger.rs`): while recording, ONLY the configured stop hotkey ends capture (all other hotkeys, module toggles, `Esc`, and backup `GetAsyncKeyState` panic polling are locked out).
  - **Window-Scoped Capture & Background Replay** (`src-tauri/src/runtime.rs`, `src-tauri/src/core/engine.rs`, `src-tauri/src/platform/input.rs`): focuses the selected game window (never Cadence itself) after the 3-2-1-0 countdown, records only events belonging to that target HWND (filtering out clicks/moves over Cadence even before foreground focus updates), persists `captured_window_hwnd`/`captured_window_label`, and supports **Direct | Window** replay using `PostMessageW` for both mouse clicks and keyboard chords/taps without moving the physical cursor or affecting other apps.
  - Added `SafetyPolicy::check_background_mouse_action` enforcement on `BackgroundWindow` `KeyUp` as well as `KeyDown`/`KeyTap`/`MouseClick`.
- **Reliable Pointer-Event Drag-and-Drop**: replaced broken HTML5 drag-and-drop with `pointerdown`/`pointermove`/`pointerup` hit-testing on row grip handles, added `dragDropEnabled: false` in `tauri.conf.json`, and ensured full listener cleanup on unmount via `dragCleanupRef`.
- **Titlebar Color Badges & Section Accent Bars**:
  - Active **Pin (Always on top)** highlights in amber/yellow; active **Floating HUD** highlights in blue.
  - Added a crisp 3px white vertical accent bar (`::before`) before every `.section-title`.

### Changed
- **Titlebar architectural alignment**: `CADENCE` brand + logo is centered inside an exact `192px` left column matching the Settings rail divider; navigation tabs (`Mouse`, `Keyboard`, `Macro`, `Settings`) sit cleanly to the right of the divider.
- **Reorganized Macro layout**: moved the **Quick sequence** bar (`+ L-Click`, `+ R-Click`, `+ Delay`) cleanly inside the left timeline pane (no cross-divider bleed), aligned all 7 table columns identically, and widened cramped steppers so 4-digit coordinates like `2300 X` display cleanly without clipping.
- **Typography & native control polish**: set `<html lang="en">`, enforced `font-family: inherit` across form controls/placeholders (`IBM Plex Sans` / `IBM Plex Mono`), centered labels across pills/buttons/segments, and eliminated all native HTML number spinners (`input[type="number"]` replaced by custom `type="text" inputMode="numeric"` plus global CSS spinner strip).

### Fixed
- Resolved all 6 `cargo clippy` warnings (`manual_range_patterns`, `manual_range_contains`, `unnecessary_sort_by`, and `unnecessary_lazy_evaluations`) — now `0` warnings under `-- -D warnings`.

### Verification
- Clippy: `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` -> 0 warnings, 0 errors.
- Rust unit tests: 45 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- Frontend tests: 17 passed, 0 failed including zero-emoji, zero-native-controls (`select`, `checkbox`, `range`, `number`), Record sub-menu, Replay target toggle, colored badges, and pointer drag-and-drop reorder (`npm test`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Release binary: `src-tauri/target/release/cadence.exe` (`4.15 MB` / `4,356,608` bytes), built cleanly in `56.67s` with 0 warnings.
- Live smoke test: `PID 24856`, `HasExited: False`, `Responding: True`, Rust process `31.6 MB` Working Set (`8.5 MB` Private Memory), stopped cleanly.
- Production npm audit: 0 vulnerabilities (`npm audit --omit=dev`).
- Audits: Backend Security (fixed `KeyUp` bg guard) & Frontend Security (fixed `dragCleanupRef` unmount cleanup), Final Security/Privacy/Leak/Dependency Audit **PASS** (`windows 0.101.0` direct verified, 0 secrets/paths/emails/emojis/network calls), QA & Screenshot-Fixes Audit **11/11 PASS**.

## [0.3.0] - 2026-12-20

### Added
- **User-Friendly Macro Builder overhaul**:
  - Quick Sequence live key-chaining bar (type `e`, `s`, `f` directly to build steps) plus `+ L-Click`, `+ R-Click`, and `+ Delay` buttons.
  - Inline per-step repeat pill (`- x1 +` -> `x3`) and inline `delay_after_ms` input on every action row, plus `Default gap` + `Apply all` batch button.
  - First-class `CTRL` / `ALT` / `SHIFT` modifier chords on `KeyTap` steps (released in reverse order even on error).
  - `Cursor` / `Fixed` toggle with X/Y steppers and Win32 `Pick` reticle directly on `MouseClick` steps.
  - Drag-and-drop row reordering and keyboard shortcuts (`Del`, `Ctrl+D`, `Alt+Up/Down`).
  - Per-step mute/enable toggle, inline macro rename & duplicate, `Toggle` / `Hold` trigger mode, macro jitter (`+/- ms`), pre-recording countdown (`0s` / `3s` / `5s`), and `Replace` / `Append` record mode.
  - Recorded step compaction (`compact_recorded_steps`): folds standalone `Delay` steps into `delay_after_ms` and collapses modifier chords while skipping input inside Cadence's focused GUI.
- **Non-Hijacking Fixed-Point Clicking (Mouse tab)**:
  - `Background` (default): posts `WM_*BUTTONDOWN/UP` (and `CS_DBLCLKS`-aware `WM_*BUTTONDBLCLK`) via `PostMessageW` to the target window/deepest child control (bounded 64-hop descent) without moving the physical cursor or stealing focus. Tracks `HeldMouse::Background` so Hold mode releases cleanly on the original HWND.
  - `Snap & Return`: single atomic `SendInput` batch (`move -> down -> up -> restore`, tagged with `SELF_INJECT_TAG`) for DirectInput/RawInput games.
  - `Move cursor`: classic `SendInput` cursor movement.
  - `SafetyPolicy::check_background_mouse_action` blocks `FixedPointOverGui` whenever the destination resolves to Cadence (catching WebView2 child PIDs via `GA_ROOT`), while allowing clicks on non-Cadence windows even while Cadence is focused.

### Changed
- **Default UI language** changed to **English (`"en"`)** and **3D mouse enabled by default (`show_3d_mouse: true`)** in both Rust and TypeScript defaults (backward-compatible serde deserialization preserved for v0.1/v0.2 configs).
- **Redesigned sleek ergonomic 3D Mouse**: matte-black SVG+CSS silhouette (`164x256`) with unbroken outer rim, sculpted LMB/RMB triggers, centered knurled scroll wheel, subtle thumb contour, and emerald palm LED bar glowing when active across all 4 animation presets (`Mechanical`, `Pulse`, `Flat`, `Off`).
- **Subtle semantic accents**: red hover on titlebar close (`X`), destructive trash/delete, and clear buttons; crimson active recording state; emerald active indicators.
- **Round glowing status dots**: replaced square footer/HUD beacons with `7x7` circular dots (green = active, amber = paused/guard/recording, dim red = idle).
- **Polished proprietary controls**: rounded pill `ToggleSwitch` (`34x18`, circular knob) and rounded `MonoSlider` (`5px` track, `14x14` circular thumb with hover halo).

### Fixed
- Rewrote `MonoTooltip` using `createPortal(..., document.body)` with `position: fixed`, viewport clamping, top/bottom auto-flip, 150ms hover-intent delay, and immediate dismissal on `mouseLeave`, `mouseDown`, `pointerDown`, `scroll`, `blur`, `resize`, `Escape`, and unmount (eliminates stuck or clipped tooltips).
- Fixed `Hide 3D mouse` / `Show 3D mouse` and `Hide 3D keyboard` / `Show 3D keyboard` labels to reflect the action matching current visibility.
- Added 25ms double-click gap in `engine.rs:send_click` for macro double-clicks and mapped `InputError::TargetNotFound` to `GuardStatus::TargetWindowLost`.

### Verification
- Rust unit tests: 42 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- Frontend tests: 16 passed, 0 failed including zero-emoji, zero-native-HTML-controls, portal tooltip, Macro builder, and Background click UI tests (`npm test`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Release binary: `src-tauri/target/release/cadence.exe` (`4.12 MB` / `4,318,720` bytes), built cleanly with 0 warnings.
- Live smoke test: `PID 16264`, `HasExited: False`, `Responding: True`, Rust process `31.5 MB` Working Set (`8.7 MB` Private Memory), stopped cleanly.
- Production npm audit: 0 vulnerabilities (`npm audit --omit=dev`).
- Audits: Backend Security (`524b298`) PASS, Frontend Security (`efd6843`) PASS, Final Security/Secret/Dependency Audit PASS (`windows 0.101.0` direct verified), QA & User-Feedback Audit 9/9 PASS.

## [0.2.0] - 2026-12-20

### Fixed
- Eliminated Main-Thread `AppHangB1` deadlocks caused by synchronous `tray.set_tooltip()` calls from worker threads and synchronous `GetWindowTextW` calls on Cadence's own HWND (`WM_GETTEXT` deadlock).
- Offloaded blocking stop/join, config persistence, and Win32 window enumeration to `async fn` Tauri commands (`spawn_blocking`) and non-blocking `run_on_main_thread` tray tooltip updates (sent only when text changes).
- Fixed interactive Key Capture and global hotkeys: `SetWindowsHookExW` now receives `GetModuleHandleW(None)`, message pump calls `TranslateMessage`/`DispatchMessageW`, hooks filter only `SELF_INJECT_TAG` instead of dropping all injected keys, left/right modifiers are tracked independently, `pressed_keys` clears on capture and never blocks Panic Stop (`F12`), plus added DOM `keydown` fallback in `KeyCaptureModal` and `GetAsyncKeyState` backup polling for Panic Stop.
- Fixed `tao 0.38` `GWL_EXSTYLE` overwrite race by applying `WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW` + `SWP_FRAMECHANGED` on the main thread after `set_ignore_cursor_events`.
- Fixed Win32 reticle message pump starvation (`PeekMessageW` runs every loop iteration) and non-blocking shutdown.
- Fixed all 4 animation presets (`Mechanical`, `Pulse`, `Flat`, `Off`) to be visually distinct, with `Off` strictly disabling all motion, transitions, animations, and press illumination.

### Added
- Upgraded `windows` crate to `0.101.0` (with `Win32_System_LibraryLoader` and `Win32_Graphics_Gdi`).
- Pure-Win32 layered click-through Fixed-Point Target Reticle overlay (`WS_EX_LAYERED | WS_EX_TRANSPARENT`, `45x45` odd-centered DIB) with toggle switch in Mouse tab and live cursor tracking during Pick Point.
- Sleek full-size 104-key matte-black low-profile keyboard (`Main` + `Nav/Arrows` + `Full Numpad`) with secondary shift legends.
- Show/hide toggles for both 3D Keyboard (default ON) and 3D Mouse (default OFF).
- Toggleable live GUI input preview (`live_gui_preview`, default ON) animating pressed keys and mouse buttons inside the app.
- 100% proprietary monochrome UI kit (`ToggleSwitch`, `MonoSelect`, `MonoSlider`, `MonoStepper`, `MonoTooltip`, `ContextMenu`) replacing every default HTML control and native WebView2 right-click menu.
- Interactive Status Footer: click `All windows` to pick/lock a target window directly; click `Panic stop` to rebind the emergency hotkey.
- Completely disabled maximize/fullscreen (`maximizable: false`, `fullscreen: false`, `browserAcceleratorKeys: false`, titlebar double-click guard, capture-phase `F11`/`Alt+Enter` block).

### Changed
- Redesigned Macro tab: removed clunky mini mouse/6-key panel, eliminated horizontal overflow, aligned columns, added proprietary step inspector controls.
- Optimized RAM and binary size: lazy-created HUD window destroyed on hide, pure-Win32 reticle, `latin`/`latin-ext` font subsetting, and code-split `HudOverlay` chunk (`2.87 kB`).

### Verification
- Rust unit tests: 35 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- Frontend tests: 14 passed, 0 failed including zero-emoji and zero-native-HTML-controls checks (`npm test`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Release binary: `src-tauri/target/release/cadence.exe` (`4.09 MB` / `4,292,608` bytes, down from `4.4 MB`).
- Live smoke test: `Responding: True`, Rust process `31.6 MB` Working Set (`8.6 MB` Private Memory).
- Production npm audit: 0 vulnerabilities (`npm audit --omit=dev`). Dev-only `vitest@3.2.7` has 3 advisories documented in audit report.
- Full Security & Secret Audit: PASS (0 secrets, 0 personal paths/emails, 0 emojis, 0 network calls/telemetry).

## [0.1.0] - 2026-12-20

### Added
- Initial Rust + Tauri v2 + React + TypeScript release with monochrome 4-tab UI, global Win32 hooks, macro recorder, profiles, System Tray, and floating HUD overlay.
