# Contributing to Valtro

Thank you for helping improve **Valtro**!

## Code Standards

- Keep every source, config, and catalog file **at or under 300 lines** (`<= 300`).
- Use clean, modular object-oriented Rust (`struct` + focused `impl` blocks).
- Avoid duplicating logic; extract shared helpers for repeated behaviour.
- Update `src/i18n/lang/keys_*.txt` and all 12 language `*_*.txt` catalogs whenever adding UI strings wrapped in `k!(...)`, `tr(...)`, or `trf(...)`.

## Before Opening a Pull Request

```powershell
cargo check
cargo check --features store
cargo test --features store
```
