# Contributing

Thanks for helping. The most useful contribution is **a scan the plug-in crops wrongly**.

Testing a whole roll? Use the *Beta feedback* form and see [BETA.md](BETA.md).

## Reporting a bad crop

Open an issue with the *Bad crop* template. Please include:

- the plug-in version (Lightroom ▸ File ▸ Plug-in Manager ▸ AutoCrop),
- the scan, as a JPEG export of about 2000 px with the crop reset (a 2 MB file is plenty),
- the lines of `AutoCrop.log` for that photo (the log is in Lightroom's log folder, on macOS
  `~/Library/Logs/Adobe/Lightroom/LrClassicLogs/`),
- what your setup is (camera or scanner, film holder, film type).

Anything you attach to a GitHub issue is public. Only attach scans you are happy to share, and
say whether the maintainer may keep them as test material (they are never committed to the
repository without your permission).

## Code changes

Read [DEVELOPERS.md](DEVELOPERS.md) first. In short:

```bash
cd engine && cargo fmt && cargo clippy --release --all-targets -- -D warnings && cargo test --release
./scripts/build.sh
python3 scripts/regress.py        # on your own scans in samples/, see DEVELOPERS.md
```

- Keep the engine deterministic and local: no network access, no machine-learning runtime.
- Lightroom embeds Lua 5.1: no `goto`, `table.unpack`, `//` or bit operators.
- Raise `VERSION` in `AutoCrop.lrplugin/Info.lua` and add a line to `CHANGELOG.md` with every
  change.
- A change to the detection must be checked on **all** scans you have, not only on the one it
  fixes (`scripts/regress.py`).

By contributing you agree that your contribution is licensed under the MIT License.
