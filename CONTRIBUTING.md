# Contributing to Cadence

Thank you for your interest in contributing to Cadence. This guide covers local setup, checks, and project conventions.

## Prerequisites

- **Windows 10 or 11**
- **Rust** (`stable-x86_64-pc-windows-msvc`, configured automatically via `rust-toolchain.toml`)
- **Node.js 20+** and `npm`
- **Microsoft Edge WebView2 Runtime** (preinstalled on Windows 11)

## Local Development

```powershell
# Install frontend dependencies
npm install

# Start the app in development mode with hot reload
npm run tauri dev
```

## Required Checks Before Opening a PR

Run all checks locally before submitting a pull request. CI enforces these on `windows-latest`:

```powershell
npm run typecheck
npm test
npm run build
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

Note: `npm run build` must run before `cargo clippy` / `cargo test` if `dist/` does not yet exist, because `tauri::generate_context!()` embeds `../dist`.

## Project Conventions

- **No emojis** in UI text, source code, docs, or commit messages (enforced by automated tests).
- **Proprietary monochrome UI components** — do not introduce native HTML `<select>`, `<input type="checkbox">`, `<input type="range">`, or `<input type="number">` controls. Reuse the existing custom components in `src/components/ui/`.
- **Offline and private by default** — do not add telemetry, analytics, external network calls, or API keys.
- **Safety first** — preserve the GUI self-click guard, held-key cleanup on stop, and file-import size/sanitization checks.
- **Minimal dependencies** — prefer existing `windows` crate features and standard library primitives over adding new crates or npm packages.

## Pull Requests and Commits

- Keep pull requests focused on a single fix or feature.
- Use [Conventional Commits](https://www.conventionalcommits.org/) (for example: `feat:`, `fix:`, `docs:`, `refactor:`, `chore:`).
- Update relevant tests when changing behavior, and include a clear summary in the PR template.
