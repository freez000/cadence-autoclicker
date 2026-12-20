# Changelog

All notable changes to Cadence are documented in this file.

The format follows Keep a Changelog, and this project adheres to Semantic Versioning.

## [0.1.0] - 2026-12-20

### Added
- Initial Rust + Tauri v2 + React + TypeScript architecture (`stable-x86_64-pc-windows-msvc`).
- Monochrome black-and-white instrument interface with zero emojis and `lucide-react` SVG icons.
- 4-tab layout: AutoClicker (Mouse), Keyboard, Macro, and Settings.
- Interactive pure-CSS 3D mouse paddles and 75% mechanical 3D keyboard with 4 configurable animation presets (`Mechanical`, `Pulse`, `Flat`, `Off`), travel depth, and speed controls.
- High-precision Win32 `SendInput` engine with `timeBeginPeriod(1)`, drift-free hybrid sleep, and seeded jitter randomization.
- Global `WH_KEYBOARD_LL` and `WH_MOUSE_LL` hooks supporting Toggle/Hold modes, interactive key capture, coordinate picker, panic stop (`F12`), and macro recording.
- Target window lock and strict anti-self-click GUI Guard (checking both foreground window and cursor/fixed-point root HWND via `GetAncestor(GA_ROOT)` for WebView2 safety).
- Profiles with create, rename, duplicate, delete, JSON import/export, and atomic auto-save.
- System Tray icon with quick actions and minimize-to-tray support.
- Always-on-top Floating Mini HUD overlay window (`WS_EX_NOACTIVATE`) defaulting to top-right with corner presets and click-through/drag modes.
