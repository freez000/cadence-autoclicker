# Changelog

All notable changes to Cadence are documented in this file.

The format follows Keep a Changelog, and this project adheres to Semantic Versioning.

## [0.1.0] - 2026-12-20

### Added
- Rust + Tauri v2 + React + TypeScript architecture pinned to `stable-x86_64-pc-windows-msvc`.
- Strict monochrome black-and-white instrument interface with zero emojis, bundled IBM Plex Sans / IBM Plex Mono fonts, and `lucide-react` SVG icons.
- 4-tab layout: Souris (AutoClicker), Clavier (Keyboard Clicker), Macro, and Parametres (Settings), with FR/EN switching.
- Interactive pure-CSS 3D mouse paddles and 75% mechanical 3D keyboard with 4 configurable animation presets (`Mechanical`, `Pulse`, `Flat`, `Off`), travel depth, and speed controls.
- Win32 `SendInput` engine with `timeBeginPeriod(1)`, drift-free hybrid sleep, 25 ms double-click spacing, virtual-desktop multi-monitor normalization, and seeded jitter randomization.
- Global `WH_KEYBOARD_LL` and `WH_MOUSE_LL` hooks with Toggle/Hold trigger modes, interactive key capture (including macro step keys and M4/M5 mouse buttons), coordinate picker, conflict detection, panic stop (`F12`), and macro recording.
- Target window lock and strict anti-self-click GUI Guard (checking both foreground window and cursor/fixed-point root HWND via `GetAncestor(GA_ROOT)` for WebView2 safety) with an in-flow hatched status banner.
- Profile management (create, rename, duplicate, delete, JSON import/export) with atomic temp-file save and backup-swap fallback.
- System Tray icon with quick actions and minimize-to-tray support.
- Always-on-top Floating Mini HUD overlay window (`WS_EX_NOACTIVATE`) defaulting to top-right with corner presets, click-through lock, and live telemetry.

### Verification
- Rust unit tests: 31 passed, 0 failed (`cargo test --manifest-path src-tauri/Cargo.toml`).
- Frontend tests: 9 passed, 0 failed including automated zero-emoji check (`npm test`).
- TypeScript check: 0 errors (`npm run typecheck`).
- Release build: `npx tauri build --no-bundle` succeeded producing standalone `cadence.exe`.
