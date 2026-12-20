# Changelog

All notable changes to Cadence are documented in this file.

The format follows Keep a Changelog, and this project adheres to Semantic Versioning.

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
