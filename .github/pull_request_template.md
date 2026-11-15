## What changes and why

## Checked

- [ ] `cargo fmt`, `cargo clippy -- -D warnings`, `cargo test --release`
- [ ] `scripts/regress.py` on my own scans (for engine changes): no unexpected differences
- [ ] `VERSION` raised in `Info.lua` and `CHANGELOG.md` updated
- [ ] Lua code works in Lua 5.1 (no `goto`, `table.unpack`, ...)
