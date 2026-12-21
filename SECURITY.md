# Security Policy

## Supported Versions

Only the latest minor release line receives security fixes.

| Version | Supported |
| --- | --- |
| `0.4.x` | Yes |
| `< 0.4` | No |

## Reporting a Vulnerability

Do **not** open a public GitHub issue for security vulnerabilities.

Please report vulnerabilities privately using GitHub Private Vulnerability Reporting:

https://github.com/freez000/cadence-autoclicker/security/advisories/new

Include as much detail as possible:

- Affected Cadence version and Windows version
- Clear description of the issue and potential impact
- Minimal steps to reproduce or a proof of concept

You can expect an initial acknowledgment within **72 hours**.

## Security Scope

Areas of particular interest for security review include:

- Global Win32 hooks (`WH_KEYBOARD_LL` / `WH_MOUSE_LL`) and input injection (`SendInput` / `PostMessageW`)
- GUI self-click guard and target window locking logic
- Parsing, sanitization, and size limits (`4 MiB`) for imported `.cadseq` and `.cadprof` files
- Native Windows Explorer file dialog handling and configuration persistence
