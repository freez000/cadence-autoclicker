# Changelog

All notable changes to Cadence are documented in this file.

This project follows [Keep a Changelog](https://keepachangelog.com/) and [Semantic Versioning](https://semver.org/).

## [0.5.1] - 2026-12-27

### Fixed
- Restored the single unified `Record` button in the Macro toolbar (removing the cramped split chevron button whose SVG was squeezed to 2.4px): clicking `Record` opens the capture options popover (and stops recording/countdown when active).
- Widened the Macro `Order` column (`114px` -> `132px`) and tightened `+ms` (`62px` -> `58px`) and `Repeat` (`74px` -> `72px`) so the 6 action buttons on group/block rows no longer overlap the `+ms` input.
- Allowed the `#` drag-handle column to expand smoothly (`minmax(44px, auto)`) with `white-space: nowrap` and `flex-shrink: 0` on the grip icon, and reduced per-level block indentation (`20px` -> `14px`) so deeply nested rows (`01.1.1.1`) keep their 6-dot grip visible.
- Allowed the Macro `Quick sequence` bar to wrap cleanly on narrow/scaled viewports (`820x512`) so `Expand all` / `Collapse all` stays reachable.
- Fixed singular/plural block counts (`1 step` / `1 étape`), capitalized the Step Inspector `Steps` / `Étapes` label, shortened the French jitter label so it stays on one line, and localized macro action/trigger labels (`Clic G`, `Clic D`, `Clic M`, `Déplacer`, `Délai`, `Basculer`, `Maintenir`).

## [0.5.0] - 2026-12-27

### Added
- Tree-aware nested Macro blocks (up to depth 4) with recursive drag-and-drop: reorder steps and blocks at any depth, drag steps or blocks into blocks (with auto-expand on hover and cycle/depth guards), drag children out of blocks, inline block rename (double-click), `+ Block`, inline `+` inside blocks, and `Expand all` / `Collapse all`.
- Split Record button: click `Record` to start/stop immediately with saved settings, or click the chevron for the options popover. Recording now always appends a numbered block (`Recording 1`, `Recording 2` / `Enregistrement 1`, `Enregistrement 2`) inside the active sequence without overwriting or creating a new sequence.
- Amber `Paused (Focus)` indicator on the Play button when Direct playback is waiting for target window focus due to the anti-self-click guard.
- Full localization of remaining macro UI labels (EN/FR) and recursive key/point capture for steps inside blocks.

### Fixed
- Macro capture: deduplicated OS auto-repeat `KeyDown`, merged `KeyTap` across rollover typing and interleaved mouse jitter, upgraded chord compaction for multi-modifier combos (`Ctrl+Shift+S`), folded live `MouseMove` events into `MousePath` with a 4px distance filter, allowed mouse-bound record hotkeys to start recording, fixed stop-key / panic-key filtering, fell back cleanly to Live capture when a saved Window target is invalid, returned explicit errors if the global hook is unavailable, and fixed the countdown cancellation race.
- Macro playback: preserved nested `Group` blocks in `sanitize()` / `.cadseq` / `.cadprof` (stopping silent flattening and metadata loss), fell back cleanly to Direct dispatch when `BackgroundWindow` mode has no target window, auto-derived `KEYEVENTF_EXTENDEDKEY` for Arrow/Delete/Home/End/Page keys, kept a 12ms dwell floor at high speeds, added `is_minimized` checks for background keys, handled `ClickKind::Hold` in background mode, added `Drop` + mouse-button tracking to `TrackingInjector`, released held inputs on guard pauses, eliminated 100% CPU spinning on empty/all-muted `Loop` macros, emitted 3D preview pulses inside `Group` blocks, used the lightweight window inspector when unlocked, and cleared `macro_step_index` after joining the worker.
- Macro UI: preserved empty blocks on child deletion, regenerated step IDs on `duplicateMacro`, respected `repeat > 1` on `Decompose block`, updated `delay_after_ms` on group headers during `Apply all`, refreshed the window list when switching replay target to `Window`, added `Escape` cancel on block name input, and flushed pending store saves before starting recording.

## [0.4.6] - 2026-12-26

### Changed
- Replaced the Windows Floating HUD WebView2 window with a pure-Win32 layered window (`NativeHudOverlay`) using blocking `GetMessageW`, DPI scaling, rounded corners, double-buffered GDI rendering, click-through toggling, and drag persistence, eliminating the second `msedgewebview2.exe` renderer process whenever the HUD is enabled.
- Added safe WebView2 `additionalBrowserArgs` on the sole Windows `main` window (preserving Tauri defaults, disabling unused Edge background services, and enabling `--js-flags=--optimize-for-size`) and lifecycle-driven memory target transitions (`NORMAL` when focused, `LOW` when unfocused, `TrySuspend` / `Resume` on taskbar minimize and system tray hide/restore).
- Removed the infinite 60 fps `beacon-pulse` CSS animation and switched stationary `ReticleOverlay` waits to blocking 200 ms timeouts with immediate shutdown wakeups and `UnregisterClassW` cleanup.

### Fixed
- Eliminated `MacroTab` expand/collapse and edit RAM churn: extracted memoized `MacroRow` components with stable callbacks and `contain: layout style`, replaced per-row live `<input>` delay cells with click-to-edit pills, paginated expanded `Group` children and `MousePath` points, replaced per-move React drag state with `requestAnimationFrame` direct transforms, removed double JSON cloning, and debounced numeric edits.
- Eliminated the `save_store` echo loop (`save_atomic_sanitized`, no self-echo `cadence:store-updated` to `main`, `Result<(), String>` return) and isolated `Titlebar` save-flash state via `useSaveFlash()`.
- Fixed defeated `React.memo` on `Keyboard3DStage`, `Mouse3DStage`, and `Titlebar`, pushed key/button press subscriptions into individual memoized buttons, removed redundant `.key-crown` spans and dead `cadence:live-input` / redundant `testPulse` IPC round-trips.
- Added a lightweight `Win32WindowInspector::new_light` fast-path so workers skip `OpenProcess` / `QueryFullProcessImageNameW` / `WM_GETTEXT` on every tick when target window locking is disabled.

## [0.4.5] - 2026-12-25

### Changed
- Changed default `minimize_to_tray` to `false` so clicking `X` or pressing `Alt+F4` exits Cadence cleanly by default (still toggleable in **Settings -> System**).
- Enabled WebView2 low-memory target level on startup/HUD creation and `TrySuspend()` / `Resume()` when hiding or restoring from the system tray.
- Lazy-initialized the Win32 target reticle and recording border overlays on first use instead of spawning them eagerly at startup.

### Fixed
- Eliminated the `cadence:live-input` IPC flood on every click and OS-wide key/mouse release, reducing WebView2 `TreePriv` growth across 100 rapid clicks by ~66% and keeping the Rust core flat at ~5.3 MB.
- Isolated live 3D mouse/keyboard press state into `inputVisualStore` (no full-tree `MainWindow` re-renders on clicks), memoized `Mouse3DStage` SVG/triggers and `Keyboard3DStage`, removed permanent `will-change: transform` GPU layers from all 104 keycaps, and switched trigger press transitions to compositor-only `transform`.
- Scoped live GUI preview to the active tab and ignored Titlebar clicks so clicking `X` or `Minimize` never animates the 3D mouse.
- Fixed unclosable UI states: positioned `.modal-scrim` below the 44px Titlebar, destroyed the Floating HUD window when closing `main` or quitting, prevented `HOOK_MODE_CAPTURE_KEY` from swallowing `Alt+F4`, stopped hooks from swallowing input on full channels, prevented `macro_step:` captures from getting stuck on mouse buttons, read `minimize_to_tray` lock-free in `CloseRequested`, and temporarily dropped `always_on_top` while native Explorer dialogs are open.
- Hardened concurrency and storage: added `Drop` + `stop_flag` + lifecycle mutex to worker handles, made `shutdown()` idempotent and joined hook/dispatcher/countdown threads before workers, throttled `cadence:macro-step` IPC to 30 Hz, debounced slider `save_store` writes, parsed JSON outside the store lock, added unique temp-file sequencing for concurrent atomic saves, capped raw recorded steps and profile/macro counts, and fixed `HudOverlay` early-unmount listener cleanup.
- Fixed `acquire_single_instance` to verify the matched window belongs to `cadence.exe`, fixed inverted `MacroTab` step-enable `aria-label`, cleared stray characters in Quick Sequence input, pruned stale `expandedIds`/`showAllPointsIds`, and stopped browser-mode `importProfile` from silently resetting on invalid JSON.
- Virtualized the **Settings -> Profiles** JSON editor to tokenize only the visible line window and mount the `<textarea>` lazily on click, eliminating `+17-40 MB` WebView2 renderer spikes and `-24 MB` GC drops when opening or switching away from **Profiles** (cutting peak renderer memory by ~19-26 MB in live benchmarks on a 24 KB profile).

## [0.4.4] - 2026-12-21

### Fixed
- Kept 3D mouse buttons (left, right, middle wheel) and 3D keyboard keys visually pressed for the entire duration they are held down instead of resetting after 115 ms, supporting simultaneous multi-button/key holds and clearing cleanly on release, blur, visibility change, or when switching presets to `Off`.
- Added unthrottled sustained hold/release state events (`InputPulse.pressed`) in the Rust backend for live GUI input preview (ignoring side `XBUTTON` clicks on `LMB` and always emitting releases even after focus leaves Cadence) as well as `ClickKind::Hold` and `KeyPressMode::Hold` worker loops.
- Added pressed visual styles for the middle mouse wheel drum under the `Pulse` and `Flat` animation presets, and preserved the knurled wheel drum under `Off`.

## [0.4.3] - 2026-12-20

### Changed
- Removed the floating `REC | STOP` and countdown pill overlay, keeping only the clean click-through blue recording border.
- Updated the active profile card to use a green border and green **Active** pill badge on a neutral surface.
- Renamed the Macro right sidebar section from **Playback & recording** to **Playback** and unified Live Capture and Game Window recording into a single flow.

### Fixed
- Fixed Live Capture so clicks, keystrokes, and mouse movement record reliably outside Cadence, including on the desktop and the very first external click.
- Fixed `F9` stop hotkey reliability during both countdown and active recording, with backup key-state polling, auto-repeat deduplication, and fallback stop handling.
- Added a single-instance guard so multiple Cadence processes in the System Tray cannot conflict over global hooks or hotkeys.
- Improved macro playback safety and editing: automatic release of held keys on stop (including inside `Group` blocks), stop checks inside repeat loops, live window picker for background replay, AZERTY-aware Quick Sequence entry, and recursive **Apply all** inside `Group` blocks.

## [0.4.2] - 2026-12-20

### Added
- Native Windows Explorer import/export dialogs for macro sequences (`.cadseq`) and profiles (`.cadprof`) using versioned compact UTF-8 JSON (`schema_version: 1`) with legacy `.json` fallback and ephemeral window-handle stripping.
- Expandable and decomposable `Group` macro blocks, including a **Capture as expandable block** option, **Wrap as block** action, inline expand/collapse drawers, and **Decompose block** flattening.
- Sequence **Import / Export** buttons in the Macro toolbar and **Import file / Export file** buttons in **Settings -> Profiles**.

### Changed
- Opening **Settings -> Profiles** immediately displays the active profile's syntax-highlighted JSON editor with a **Reset** button when edited.
- Added a distinct green **Active** pill badge to the active profile card.
- Redesigned the recording pill with anti-aliased capsule rendering and Per-Monitor DPI scaling.

### Fixed
- Fixed profile cards compressing vertically when many profiles exist by making the profile list scroll cleanly.

## [0.4.1] - 2026-12-20

### Added
- Grouped `MousePath` macro blocks that condense consecutive mouse movements into a single compact step preserving per-point timing and instant stop support.
- Unthrottled live emerald step highlighting during macro playback.
- Full-height, non-resizable VS Code-style syntax-highlighted JSON editor in **Settings -> Profiles**.

### Changed
- Upgraded macro drag-and-drop so dragged rows physically follow the pointer and swap in real time across midpoints.
- Simplified the recording stop-key hint into a compact pill and localized default names for newly created profiles, sequences, and duplicates (EN / FR).

### Fixed
- Aligned the window-targeted blue recording border using extended DWM frame bounds clamped to the target monitor, skipping minimized windows and re-asserting topmost order.

## [0.4.0] - 2026-12-20

### Added
- Macro Record popover supporting **Live capture** (full screen) and **Game window** capture with optional countdown, click-through blue recording border, and exclusive stop-key lock while recording.
- Window-scoped capture and **Background** window replay using `PostMessageW` without moving the physical cursor or stealing focus.
- Reliable pointer-event drag-and-drop reordering for macro rows.
- Amber active state for **Always on top** pin, blue active state for **Floating HUD**, and vertical white accent bars on section headers.

### Changed
- Realigned the titlebar layout so the **Cadence** brand is centered left of the divider and tabs sit cleanly to the right.
- Reorganized the Macro Builder layout, aligned columns, widened coordinate steppers, enforced consistent typography across all controls, and removed native HTML number spinners.

## [0.3.0] - 2026-12-20

### Added
- Overhauled Macro Builder with Quick Sequence key chaining, inline repeat and delay controls, **Default gap / Apply all**, modifier chords (`CTRL` / `ALT` / `SHIFT`), per-step cursor or fixed coordinates, mute toggles, inline rename/duplicate, keyboard shortcuts, macro jitter, and recorded-step compaction.
- Non-hijacking fixed-point clicking modes in the Mouse tab: `Background` (default, via `PostMessageW`), `Snap & Return`, and `Move cursor`, with GUI self-click protection.

### Changed
- Set default language to English (`en`) and enabled the redesigned matte-black 3D mouse by default.
- Polished monochrome sliders, pill toggle switches, circular glowing status dots, and subtle semantic accents (red close/delete hover, emerald active states, crimson recording).

### Fixed
- Rebuilt tooltips as viewport-clamped portals that never clip behind UI panels or remain stuck after dismissal.
- Corrected **Show / Hide** toggle labels for the 3D mouse and 3D keyboard.

## [0.2.0] - 2026-12-20

### Added
- Upgraded Windows bindings to `windows 0.101.0`.
- Added a click-through Win32 fixed-point target reticle overlay, full 104-key matte-black 3D keyboard, independent 3D Keyboard/Mouse visibility toggles, and live GUI input preview.
- Replaced all remaining native HTML controls and the WebView2 context menu with proprietary monochrome UI components.
- Added interactive footer controls for locking a target window and rebinding the Panic Stop hotkey; disabled maximize/fullscreen.

### Fixed
- Eliminated main-thread UI hangs during tray updates and window enumeration.
- Fixed interactive key capture, global hotkeys, Panic Stop reliability, and distinct behavior across all 4 animation presets (`Mechanical`, `Pulse`, `Flat`, `Off`).
- Optimized memory footprint and binary size with lazy HUD creation and font subsetting.

## [0.1.0] - 2026-12-20

### Added
- Initial Rust + Tauri v2 + React + TypeScript release with monochrome 4-tab UI, global Win32 hotkeys, macro recorder, profiles, System Tray, and floating HUD overlay.
