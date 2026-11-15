# Developer documentation

AutoCrop is a Lightroom Classic plug-in (Lua) plus a small detection engine (Rust) that the
plug-in runs as a separate program. User documentation is in [README.md](README.md).

```
AutoCrop.lrplugin/     the plug-in (what users install)
  Info.lua             manifest, VERSION, menu items
  AutoCropMenu.lua     main command: previews -> engine -> crop settings
  CropMath.lua         engine result -> Lightroom crop settings (see below)
  Orientation.lua      reads the photo's rotation from Lightroom
  Engine.lua           runs bin/<os>/autocrop, reads its JSON
  Settings*.lua        preferences and the settings dialog
  PluginInfoProvider.lua  Plug-in Manager panel
  ResetCropMenu.lua, SettingsMenu.lua, Version.lua, json.lua
  bin/mac, bin/win     the engine binaries (built, not committed)
engine/                Rust crate: detection library + command line
scripts/build.sh       builds the engine, fills bin/, zips the plug-in
scripts/install-shortcut.sh   macOS helper to bind a key to the menu command
Makefile               shortcuts: make test | build | regress | version | release
scripts/version.py, release_check.py   version from Info.lua; pre-release checks
scripts/regress.py     regression check of the engine on the local scans in samples/
scripts/stress_test.py robustness test on synthetic border variants (see below)
.github/workflows/     CI: tests and release packaging
docs/images/           images for the README
samples/               local test scans (git-ignored, private)
```

## Build and test

Requires Rust (stable) and, for the Lua checks, any Lua 5.1 interpreter (`luajit -bl file.lua`
is a quick syntax check; Lightroom embeds Lua 5.1).

```bash
cd engine && cargo test --release        # synthetic tests
./scripts/build.sh                       # universal macOS binary + dist/AutoCrop.lrplugin.zip
```

Try the engine on real scans and write overlays showing what it found (green = confident,
orange = uncertain):

```bash
cat > /tmp/m.json <<'JSON'
{"options": {"aspect": 1.5, "margin": -0.006},
 "images": [{"id": "a", "path": "/absolute/path/scan.jpg"}]}
JSON
AutoCrop.lrplugin/bin/mac/autocrop detect --manifest /tmp/m.json --out /tmp/out.json --debug-dir /tmp/overlays
AUTOCROP_DEBUG=1 ...    # also prints the edge candidates of every search step
```

**Bump the version with every change.** `VERSION` in `AutoCrop.lrplugin/Info.lua` (the `build`
number for ordinary changes) and a line in `CHANGELOG.md`. The number shows in the Plug-in
Manager, the settings dialog and the log, which is how you can tell which build Lightroom runs.
After rebuilding use *Reload Plug-in* in the Plug-in Manager, or restart Lightroom when files were
added or removed (reload does not notice new files).

## How a run works

1. Photos with an existing crop are reset to full frame (so previews show everything).
2. `LrExportSession` renders 2000 px JPEG previews into a temp folder (the engine works at 1000 px;
   an exact 2:1 reduction keeps results steady, 1600 px changed the outcome on some scans).
3. The engine analyses each preview on its own and returns the frame as a rotated rectangle
   (centre, size, tilt, confidence) in normalised coordinates of the preview.
4. `CropMath` converts that to Lightroom's crop settings; one `withWriteAccessDo` applies all.
5. Low-confidence photos (below 0.5) and photos without a usable frame (below 0.35, not cropped)
   get the keyword `AutoCrop: check`; the dialog lists them.

Safety: videos are filtered out; with no selection (`getTargetPhotos` then returns the whole
filmstrip) the user is asked first; catalog writes use a 30 s timeout; if the run throws after
the crops were reset for the previews, the caller puts them back (`state.restore` in
`AutoCropMenu.lua`).

## Detection engine (engine/src/lib.rs)

Classic image processing, deterministic, no machine learning. Per image:

1. Grayscale, downsample to about 1000 px.
2. **Tilt**: search ±5° for the angle at which straight edges are sharpest, later refined on the
   frame's own edges.
3. **Edge candidates** along each axis: robust steps (the median of the step across most of the
   line, so picture content does not count) and texture edges (smooth film base next to textured
   picture). Each candidate records tone and smoothness of the band outside it.
4. **Frame choice**: the best combination of left/top/right/bottom candidates, scored by edge
   strength, smooth outside bands of matching tone and the aspect ratio. The film strip's outer
   edge is found first, then the search descends to the picture frame inside it. A side that is
   truly invisible is inferred from the aspect ratio.
5. **Sprocket holes** (`find_strip`, `place_with_strip`, `along_search`): rounded rectangles of hole
   size that are almost black (two thresholds, because holes touch a dark rim at the looser one) or
   almost white are found as connected regions; at least four, equally spaced, in a line make a
   row. The pitch (4.75 mm) is the ruler. Measured on the test scans: the frame is 5.12 pitches
   across the strip (spread 0.04) and 7.6 along it, and its centre is 2.89 pitches from the middle
   of a row of holes. **Across the strip the holes fix the frame**; an edge the engine found there
   is kept only if it is within 0.12 pitch of that. **Along the strip** the position is not tied
   to the hole phase (offsets vary by half a pitch between scans), so it is searched for: the pair
   of clear edges one frame length (7.6 pitches, 5 % tolerance) apart, or one clear edge with the
   other end at that distance; edges the engine found on its own get a bonus. If all four of the
   engine's own edges were seen and agree with the holes, its (more exact) frame is kept.
   If the holes disagree with the edges, confidence is set from how well the along edges were
   seen: two clear edges 0.6–1.0, one edge 0.45 (the photo is tagged), none 0.2.
   `Options.use_sprockets` switches this off.
6. Output: rectangle, tilt, confidence (0..1). Below 0.5 the plug-in tags the photo; below 0.35 (or
   a frame smaller than 30 % of the image) there is no usable frame and the photo keeps its crop.

Everything is per image; nothing is shared between photos of a roll.

Tuning notes: the thresholds (step size, tone spread, 0.45 minimum span, descent rules) were set
on about thirty real 35 mm camera scans plus synthetic frames. When a scan fails, run it with
`AUTOCROP_DEBUG=1` and look at the candidate list before changing anything, then re-run *all*
samples to check for regressions (a change that fixes one scan has broken others before).

## What Lightroom does with crops (found by experiment)

- `CropLeft/Top` and `CropRight/Bottom` are **two opposite corners of the tilted crop
  rectangle**, not the bounds of an axis-aligned rectangle. With `CropAngle` ≠ 0 the crop
  rectangle is rotated about its centre; those two corners are where its top-left and
  bottom-right corners end up. (`CropMath.toDevelopSettings`)
- Values are in the photo's **unrotated sensor frame**. Photos rotated in Lightroom report
  `getRawMetadata("orientation")` as `BC` (90° clockwise), `DA` (90° counter-clockwise) or `CD`
  (180°); the crop is mapped accordingly. Landscape photos are `AB`.
- `CropAngle` > 0 tilts the crop clockwise.
- Lightroom's `croppedDimensions` (full-resolution pixels) is a good check: the plug-in's math
  reproduces it to within 0.2 %.

## Regression check

`scripts/regress.py` runs the engine on every scan in `samples/good/` (scans known to be cropped
correctly; new problem scans go into other folders such as `samples/cropissues/` and move to
`good/` once they are right) and compares with `samples/expected.json`: it reports scans whose frame moved
by more than 1.2 % of the image or 0.35°, new and missing scans. Run it after every change to
the engine. Accept new results with `scripts/regress.py --update` only after looking at the
overlays (`--overlays DIR`). A change that improves one scan has broken another before.

## Stress test (robustness beyond the maintainer's setup)

`python3 scripts/stress_test.py [--n 12] [--only 20,44] [--keep DIR]` (needs `numpy` and `Pillow`)
cuts real pictures out of `samples/good` and places them into synthetic surroundings that imitate
other camera-scanning setups, with the true frame known: strip on a light table, black masks,
slide mounts, 120 / half-frame / XPan, raw negative tones, uneven light, tilt, keystone, loose or
cut-off framing, exposure and tone curve. It scores the engine's rectangle by overlap (IoU:
good >= 0.97, ok >= 0.93) and reports how well the confidence separates good from bad crops
and what a higher minimum confidence would do. `--keep DIR` writes the failures with the truth
(blue) and the result (red).

Read it with care: the surroundings are cleaner than real captures (sharp picture edges, uniform
rim, perfect holes, only 31 distinct pictures), so *failures* are real evidence of a weakness and
*passes* are weak evidence of robustness. Findings so far are in the 0.2.0.12 analysis: frames
that fill or exceed the image, non-3:2 and portrait-in-landscape frames, a film rim visible inside
a black mask, dark exposures and lifted blacks.

## Lightroom SDK pitfalls hit so far

- Lightroom embeds **Lua 5.1**. Do not use `goto`, `table.unpack`, `//`, bit operators or
  integer division; `luajit -bl` accepts some of these, Lightroom does not.

- Catalog calls such as `getRawMetadata` **yield**. Inside a plain `pcall` they fail silently
  (returning nil); use `LrTasks.pcall`. This once made rotated photos look unrotated.
- Every `applyDevelopSettings` makes Lightroom write the photo's metadata (XMP) again. Keep writes
  to a minimum: skip photos that need no change, one write block for all photos.
- *Reload Plug-in* does not notice newly added Lua files; restart Lightroom.
- `LrTasks.execute` runs the engine through a shell: paths are single-quoted (see `Engine.lua`).
  On Windows paths get double quotes and the whole command is wrapped in one more pair of quotes
  (`cmd /c` strips the outer pair); see `Engine.lua`. This is untested, see *Windows* below.
- Lightroom has no API for shortcuts or context-menu entries. The macOS shortcut script uses the
  system *App Shortcuts* mechanism with the menu title prefixed by three spaces.

## Logging

The plug-in writes `AutoCrop.log` to Lightroom's log folder (macOS:
`~/Library/Logs/Adobe/Lightroom/LrClassicLogs/`). Each run logs the version and, per photo, the
engine result, the orientation as read from Lightroom and the crop values applied. Ask users to
attach it to bug reports.

## Release checklist

Before a public release (beta or 1.0):

- [ ] `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --release`, `scripts/regress.py` clean
- [ ] `VERSION` and `CHANGELOG.md` updated; `scripts/third_party.py` output committed
- [ ] CI green (`.github/workflows/release.yml`; the Lua 5.1 syntax check must pass)
- [ ] Installed from the zip on a clean Mac / macOS user account; engine starts without a Gatekeeper dialog
- [ ] The release notes say macOS only
- [ ] Tried on the oldest and newest Lightroom Classic available
- [ ] Batch of about 500 photos, a corrupt file, offline photos, a virtual copy, a rotated photo
- [ ] Release notes written; zip and `SHA256SUMS.txt` attached

## Release

1. Bump `VERSION` in `Info.lua`, update `CHANGELOG.md`, run `cargo test --release`.
2. Commit and push to `main`, then run `make release`. It checks that the tree is clean and pushed,
   that `CHANGELOG.md` has the version and that the tag is new, then creates and pushes the tag
   `v<VERSION>` (the version is read from `Info.lua`, so tag and plug-in always agree; `make
   check-release` only checks). Pushing the tag is what starts the release build: `.github/workflows/release.yml` builds the macOS universal engine and
   attaches `AutoCrop.lrplugin.zip` and `SHA256SUMS.txt` to the GitHub release. (The release step
   itself has not run yet; check the first tagged run.)
3. The macOS binary is ad-hoc signed only. Without an Apple Developer ID and notarisation, users
   who download the zip may hit Gatekeeper; the plug-in tries to remove the quarantine flag on
   first run and the README documents the manual command.

## Test material

Only the maintainer's own scans (camera scans of 35 mm film, `samples/`, git-ignored) are
available. Public sets were checked: the BlueNeg negative previews (Hugging Face) are already
cropped to the frame and useless for this. More scans, especially from other holders and
film types, would help most.

## Windows (experimental, untested)

Since 0.2.0.14 the pieces exist but nobody has run them on Windows:

- CI (`engine-win` job in `release.yml`) builds and tests `autocrop.exe` on `windows-latest`; the
  `package` job puts it in `AutoCrop.lrplugin/bin/win/`, so the release zip contains both engines.
  `scripts/build.sh` builds the macOS engine only.
- `Engine.lua` runs `bin/win/autocrop.exe` with Windows quoting (see pitfalls above).
- The quarantine/`chmod` step is macOS-only and skipped on Windows.

To finish it a tester needs to run a roll on Windows and send `AutoCrop.log` (Lightroom's log
folder, `%APPDATA%\Adobe\Lightroom\Logs\LrClassicLogs\` on Windows). Likely trouble spots:
quoting of paths with spaces or non-ASCII characters, temp-folder paths, and SmartScreen / antivirus
warnings for the unsigned exe. When a tester confirms it works, change the README requirements,
the BETA text and the release notes, and add a SmartScreen note ("More info", "Run anyway").

## Known gaps / ideas

- Windows is experimental and untested (see below). The README and beta text still say macOS only.
- No notarised macOS binary (no Apple Developer ID): the engine is ad-hoc signed, and the plug-in
  removes the download quarantine flag on first run.
- Tested only on camera scans of 35 mm film from one setup; other formats and holders need
  sample scans.
- No update check; no localisation (English only).
- Perspective correction is impossible with Lightroom's crop model.
