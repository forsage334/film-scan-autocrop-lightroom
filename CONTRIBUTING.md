# Contributing

Thanks for helping. The most useful contribution is **a scan the plug-in crops wrongly**.

## Reporting a bad crop

Where to report it depends on the scan type:

- **Film photographed with a camera:** the film detection is the one of the
  [original project](https://github.com/agiagoulas/film-scan-autocrop-lightroom), which collects
  such scans. Check first that the original version crops the scan wrongly too, then open an
  [issue there](https://github.com/agiagoulas/film-scan-autocrop-lightroom/issues) with the *Bad crop*
  template. For a whole roll see [BETA.md](BETA.md).
- **Prints and scanner scans:** these exist only in this fork, so please do not report them to the
  original project. Open an [issue here](../../issues) with the *Bad crop* template.

Errors and other problems with this fork go into an [issue here](../../issues) as well, with the *Bug
or idea* template.

What helps to find the cause:

- the plug-in version (Lightroom ▸ File ▸ Plug-in Manager ▸ AutoCrop) and the scan type,
- the scan: for film a JPEG export of about 2000 px with the crop reset (a 2 MB file is plenty), for
  prints the scan file itself if possible, because that is what the plug-in reads,
- the lines of `AutoCrop.log` for that photo (the [README](README.md#troubleshooting) says where the
  log is),
- what your setup is (camera or scanner, film holder, film type).

Anything you attach to a GitHub issue is public. Only attach scans you are happy to share, and
say whether the maintainer may keep them as test material (they are never committed to the
repository without your permission).

## Code changes

Read [DEVELOPERS.md](DEVELOPERS.md) first. In short:

```bash
cd engine && cargo fmt && cargo clippy --release --all-targets -- -D warnings && cargo test --release
./scripts/build.sh
python3 scripts/regress.py        # film: on your own scans in samples/, see DEVELOPERS.md
```

`build.sh` builds the macOS engine; [DEVELOPERS.md](DEVELOPERS.md#build-and-test) shows how to build
the one for Windows.

- Keep the engine deterministic and local: no network access, no machine-learning runtime.
- Lightroom embeds Lua 5.1: no `goto`, `table.unpack`, `//` or bit operators.
- Raise `VERSION` in `AutoCrop.lrplugin/Info.lua` and add a line to `CHANGELOG.md` with every
  change.
- A change to the detection must be checked on **all** scans you have, not only on the one it
  fixes (film: `scripts/regress.py`; prints: `engine/tests/print.rs` and your own scans).

By contributing you agree that your contribution is licensed under the MIT License.
