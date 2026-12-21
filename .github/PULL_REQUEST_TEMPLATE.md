## Summary

Briefly describe the change and why it is needed.

## Type of change

- [ ] Bug fix
- [ ] New feature
- [ ] Documentation
- [ ] Refactor / Chore

## Related issue

Closes #

## Verification checklist

- [ ] `npm run typecheck` passes
- [ ] `npm test` passes
- [ ] `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` passes
- [ ] `cargo test --manifest-path src-tauri/Cargo.toml` passes
- [ ] No emojis added and no native HTML controls introduced (`select`, `checkbox`, `range`, `number`)
