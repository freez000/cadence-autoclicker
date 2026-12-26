# Cadence

[![CI](https://github.com/freez000/cadence-autoclicker/actions/workflows/ci.yml/badge.svg)](https://github.com/freez000/cadence-autoclicker/actions/workflows/ci.yml)
[![Release](https://img.shields.io/github/v/release/freez000/cadence-autoclicker)](https://github.com/freez000/cadence-autoclicker/releases/latest)
[![License](https://img.shields.io/github/license/freez000/cadence-autoclicker)](LICENSE)

Lightweight Windows desktop auto-clicker, keyboard clicker, and macro recorder built with Rust, Win32, Tauri v2, and React.

**Windows 10/11** · **~4.3 MB binary** · **~5 MB Rust core** · **Zero telemetry** · **EN / FR** · **MIT License**

> Full Rust + Win32 rewrite of the original Python auto-clicker, focused on low resource usage, clean monochrome UI, and reliable global input handling.

## Download

Prebuilt binaries are available on [GitHub Releases](https://github.com/freez000/cadence-autoclicker/releases/latest) (no Rust or Node.js required).

- **Windows Installer (`Cadence_*_x64-setup.exe`)**: Standard NSIS installer with Start Menu shortcut and uninstaller.
- **Portable (`Cadence_*_x64-portable.exe`)**: Single standalone `.exe`; run directly with no installation.

> Requires Windows 10/11 (WebView2 is built into Windows 11 and most up-to-date Windows 10 systems). The Rust backend uses ~5 MB RAM; Windows Task Manager groups the system Edge WebView2 UI processes with it (~100-150 MB while actively open). Because releases are unsigned open-source binaries, Windows SmartScreen may show a warning on first launch (*More info -> Run anyway*). Verify downloads against the attached `SHA256SUMS.txt`.

## Demo

https://github.com/user-attachments/assets/bb020324-5f08-4121-bdc6-7be8389fcfb4

## Screenshots

| Mouse | Keyboard |
| --- | --- |
| ![Mouse tab and Floating HUD](docs/screenshots/mouse.png) | ![Keyboard tab with 104-key 3D view](docs/screenshots/keyboard.png) |
| **Macro** | **Settings** |
| ![Macro Builder with expandable block](docs/screenshots/macro.png) | ![Settings and Floating HUD](docs/screenshots/settings.png) |

## Features

- **Mouse Auto-Clicker**: Left, right, and middle buttons, single, double, or hold actions, CPS/interval with optional jitter, click/duration limits, Toggle or Hold trigger mode, interactive 3D mouse visualizer with real-time press/hold feedback, and free cursor or fixed-point clicking (`Background` non-hijacking `PostMessageW`, `Snap & Return`, or `Move cursor`) with a click-through Win32 target reticle.
- **Keyboard Clicker**: Interactive key capture, tap or hold key press mode, customizable repeat cadence with jitter, Toggle/Hold trigger modes, and a full 104-key matte-black 3D keyboard visualizer with real-time press/hold feedback and 4 animation presets (`Mechanical`, `Pulse`, `Flat`, `Off`).
- **Macro Recorder & Builder**: Live screen capture or window-scoped capture with optional countdown and a click-through blue border, grouped `MousePath` movement blocks, expandable/decomposable `Group` blocks, `Quick sequence` chaining, modifier chords (`CTRL`/`ALT`/`SHIFT`), drag-and-drop reordering, live step highlighting, and `Direct` or `Background` window replay.
- **Safety & Desktop UX**: GUI self-click guard (never clicks inside Cadence), optional target window lock, single-instance guard, System Tray, always-on-top pin, toggleable Floating HUD, syntax-highlighted JSON profile editor, EN/FR localization, and custom monochrome controls with zero native HTML widgets.

## Default Hotkeys

All hotkeys can be rebound interactively from the app footer or **Settings -> Global hotkey**.

| Action | Default |
| --- | --- |
| Toggle / Hold Mouse Clicker | `F6` |
| Toggle / Hold Keyboard Clicker | `F7` |
| Play / Stop Macro | `F8` |
| Record / Stop Macro | `F9` |
| Panic Stop (stop everything) | `F12` |

## Build from Source

**Prerequisites:** Windows 10/11, [Rust](https://www.rust-lang.org/) (MSVC toolchain), [Node.js](https://nodejs.org/) 20+, and Microsoft Edge WebView2 Runtime (preinstalled on Windows 11).

```powershell
# Install frontend dependencies
npm install

# Run in development mode
npm run tauri dev

# Build the standalone release executable (~4.3 MB)
npx tauri build --no-bundle

# Build the Windows NSIS installer (~1.84 MB)
npx tauri build --bundles nsis
```

The compiled executable is output to `src-tauri/target/release/cadence.exe`.

**Tests:**

```powershell
npm run typecheck
npm test
cargo test --manifest-path src-tauri/Cargo.toml
```

## File Formats & Privacy

- **Sequences (`.cadseq`) & Profiles (`.cadprof`)**: Exported and imported through native Windows Explorer dialogs as compact, versioned UTF-8 JSON (`schema_version: 1`) with legacy `.json` import support.
- **Safe by design**: Imports are capped at `4 MiB`, sanitized on load, and strip ephemeral window handles (`HWND`) on both export and import.
- **100% offline**: No network requests, no analytics, no telemetry, and no external API keys. Settings are stored locally on your machine.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) before opening a pull request, and report security issues privately via [SECURITY.md](SECURITY.md).

## Changelog

See [CHANGELOG.md](CHANGELOG.md) for the release history.

## License

MIT License. See [LICENSE](LICENSE).

## Development Note

This project was mostly written with AI assistance. I direct the design, test releases on Windows, and review security-sensitive code. Bug reports are welcome.

All sensitive parts (Win32 input handling, local file import/export validation, and zero-network behavior) are manually checked alongside automated tests and CI before each release, and the full source code is open for inspection.
