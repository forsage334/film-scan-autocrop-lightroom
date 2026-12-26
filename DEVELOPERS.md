# Developer documentation

AutoCrop is a Lightroom Classic plug-in (Lua) plus a small detection engine (Rust) that the
plug-in runs as a separate program. User documentation is in [README.md](README.md).

This repository is a fork of [agiagoulas/film-scan-autocrop-lightroom](https://github.com/agiagoulas/film-scan-autocrop-lightroom).
The fork adds the print detector, reading scan files without a preview, runs that survive a failing
Lightroom call, and the work on Windows. The film detector is the original one, unchanged.

```
AutoCrop.lrplugin/     the plug-in (what users install)
  Info.lua             manifest, VERSION, menu items
  AutoCropMenu.lua     main command: scan files or previews -> engine -> crop settings
  CropMath.lua         engine result -> Lightroom crop settings (see below)
  Orientation.lua      reads the photo's rotation from Lightroom
  Engine.lua           runs bin/<os>/autocrop, reads its JSON
  Settings*.lua        preferences and the settings dialog
  PluginInfoProvider.lua  Plug-in Manager panel
  LastRun.lua, RestoreMenu.lua   the crops before the last run, and putting them back
  ResetCropMenu.lua, SettingsMenu.lua, Version.lua, json.lua
  bin/mac, bin/win     the engine binaries (built, not committed)
engine/                Rust crate: detection library + command line
  src/lib.rs           options, result and the film detector
  src/print.rs         the print detector
  src/main.rs          command line: manifest in, JSON results out, several images at once
  tests/               synthetic tests: synthetic.rs (film), print.rs (prints)
scripts/build.sh       builds the macOS engine, fills bin/, zips the plug-in
scripts/install-shortcut.sh   macOS helper to bind a key to the menu command
Makefile               shortcuts: make test | build | regress | version | release
scripts/version.py, release_check.py   version from Info.lua; pre-release checks
scripts/regress.py     regression check of the film detector on the local scans in samples/
scripts/stress_test.py robustness test of the film detector on synthetic border variants
.github/workflows/     CI: tests and release packaging
docs/images/           images for the README
samples/               local test scans (git-ignored, private)
```

## Build and test

Requires Rust (stable) and, for the Lua checks, any Lua 5.1 interpreter (`luajit -bl file.lua`
is a quick syntax check; Lightroom embeds Lua 5.1).

```bash
cd engine && cargo test --release        # synthetic tests, film and prints
./scripts/build.sh                       # macOS: universal binary + dist/AutoCrop.lrplugin.zip
```

**On Windows** (PowerShell, Rust with its default MSVC toolchain):

```powershell
cd engine
cargo build --release
New-Item -ItemType Directory -Force ..\AutoCrop.lrplugin\bin\win
Copy-Item target\release\autocrop.exe ..\AutoCrop.lrplugin\bin\win\
```

The `AutoCrop.lrplugin` folder is then complete and can be added in the Plug-in Manager. The engine
contains its own C runtime (`engine/.cargo/config.toml`), so nothing else has to be installed.

**The Windows engine from Linux** (needs the target `x86_64-pc-windows-gnu` from `rustup` and the
package `gcc-mingw-w64-x86-64`), handy for test builds:

```bash
cd engine
CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc \
  RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build --release --target x86_64-pc-windows-gnu
mkdir -p ../AutoCrop.lrplugin/bin/win
cp target/x86_64-pc-windows-gnu/release/autocrop.exe ../AutoCrop.lrplugin/bin/win/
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

That is the film detector, the engine's default. For prints use the options the plug-in sends:
`{"mode": "print", "margin": -0.002, "paper_border": true}`.

**Bump the version with every change.** `VERSION` in `AutoCrop.lrplugin/Info.lua` (the `build`
number for ordinary changes) and a line in `CHANGELOG.md`. The number shows in the Plug-in
Manager, the settings dialog and the log, which is how you can tell which build Lightroom runs.
After rebuilding use *Reload Plug-in* in the Plug-in Manager, or restart Lightroom when files were
added or removed (reload does not notice new files).

## How a run works

1. The current crops are read, to put them back where nothing is changed and for *Restore crops
   from before the last run*.
2. **Prints:** JPEG, TIFF and PNG files go to the engine as they are (`detectFiles` in
   `AutoCropMenu.lua`). No preview is needed and existing crops are not touched. What the engine
   cannot read (raw files, PSD, a damaged file) goes on with step 3.
3. **Film, and what is left of the prints:** photos with an existing crop are reset to full frame (so
   previews show everything), then `LrExportSession` renders 2000 px JPEG previews into a temp
   folder. The film detector works at 1000 px; an exact 2:1 reduction keeps results steady, 1600 px
   changed the outcome on some scans. If Lightroom cannot make the previews at all, film scans are
   read from their files too, where the engine can.
4. The engine analyses each image on its own and returns the picture as a rotated rectangle (centre,
   size, tilt, confidence) in normalised coordinates of that image. For a print without a white edge
   it returns `clean`, and the photo is left alone.
5. `CropMath` converts that to Lightroom's crop settings. A preview shows the photo as it is rotated
   in Lightroom. The pixels of the file are already in the unrotated frame that crops are stored in,
   so results from files are converted as if the photo were not rotated (`fromFile`).
6. Low-confidence photos (below 0.5) and photos without a usable frame (below 0.35, not cropped)
   are to get the keyword `AutoCrop: check`, photos that are fine now are to lose it. The photos
   themselves are asked whether they have it (`keywordOn`). Only if one still needs it is the keyword
   looked up or created, in a write block of its own (`getKeyword`; the pitfalls below say why).
7. One `withWriteAccessDo` writes all crops and keyword changes, so they are one undo step. If it fails
   with the keyword changes in it, the crops are written without them. The dialog lists the photos
   that are worth a look.

Safety: videos are filtered out; with no selection (`getTargetPhotos` then returns the whole
filmstrip) the user is asked first; catalog writes use a 30 s timeout. A failure stays as small as
possible: a photo that the engine cannot read or whose crop Lightroom refuses is listed and the
others go on, and a problem with the log, the progress bar, the keyword or the list for *Restore*
does not stop a run. If the run throws anyway, the caller puts back the crops that were reset for the
previews (`state.restore`) and names the step it was in (`state.step`).

## Film detector (engine/src/lib.rs)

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

## Print detector (engine/src/print.rs)

Used with `"mode": "print"`. Same principles, but a separate detector: a print has no rim or
sprocket holes, any proportions, and only white around it. It works at 1400 px, in colour:

1. **White**: the light, colourless tones in a thin ring along the image border. There can be up to
   three candidates (a pale sky that reaches the border is one too); each is tried, and the one
   that gives the clearest edges wins.
2. **Rays** run inwards from every pixel of the border until the image stops being white. Slow
   changes (uneven light) are followed, specks of dust are skipped.
3. **Tilt**, up to 10°: the angle at which the ends of the rays line up best, refined with a
   straight-line fit over all sides together.
4. **Sides**: the line with the most ray ends on it and the fewest outside it. Rays that start in
   the picture mean that the picture reaches the image border; that side is *open* and is not cropped.
5. **Evidence**: at least one side needs 60 % of its length on one line, or two sides need a thin
   wedge at the same tilt. Otherwise the scan counts as `clean`. In the simulated scans a real white
   edge had 85 % or more on its best side, and lines that were only picture content stayed below 35 %.
6. **Paper border** (`paper_border`): a light, even band of one tone on at least three sides. If the
   fourth side cannot be seen, it gets the width of the others and the photo is tagged.
7. **Settle**: the edge moves past blur and the shadow of the scanner (grey and much more even than a
   picture), by at most 1.5 %.
8. **Confidence** follows the worst side. White that fades into the picture instead of ending at an
   edge (a washed-out sky) limits it to 0.45, so the photo is tagged.

The thresholds were set on simulated scans: about thirty sample photos placed on white with tilt,
uneven light, shadow, dust, noise and paper borders, with the true crop known. Of 980 such scans 967
were cropped correctly: less than 0.4 % white left, and less than 4 % of the picture lost (12 % for
tilted scans without a margin on some sides, where straightening costs the corners). Of the other 13,
ten kept a thin sliver of white, two kept their paper border, and one lost a little more than that. In
a separate set of 70 pictures whose sky fades to white 45 were correct, and 21 of the 25 others were
tagged or not cropped. The generator is not in the repository; `engine/tests/print.rs` covers the
basic cases. **Real scans are missing**, and they matter more than any of these numbers.

An automatic choice between film and print was tried and dropped: a film strip on a light table has
white around it too, and prints without a white edge then went to the film detector, which cut into
the picture.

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
This covers the film detector only.

## Stress test (robustness beyond the maintainer's setup)

This one is for the film detector as well.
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
  (`cmd /c` strips the outer pair); see `Engine.lua` and *Windows* below.
- **A new keyword cannot be used in the write block that creates it.** Adding it to a photo works
  there, asking it for something does not. In Lightroom Classic 15.0
  - `getPhotos()` fails with `bad argument #2 to 'format' (number expected, got string)`,
  - `getName()` fails with `attempt to index a nil value`,
  - `localIdentifier` fails with `Can't get keyword information after creating keyword inside the same
    withWriteAccessDo function`.

  The error rolls the block back, the keyword included, so the next run fails in the same place. The
  first of the three stopped every run up to 0.3.0.16 in catalogs without the keyword
  `AutoCrop: check` ([#1](../../issues/1)). Create objects in a write block of their own and use them
  after it. A catalog that already has the keyword hides the mistake: **test with a new catalog**.
- **An error message without file and line comes from inside a Lightroom call.** Errors in the
  plug-in's own code start with something like `AutoCropMenu.lua:123:`, errors from Adobe's compiled
  modules do not. The message names the step, and `AutoCrop.log` lists the steps.
- Lua's `%c` pattern and the decimal separator of `string.format` follow the system's locale. `json.lua`
  therefore names control characters by number and always writes a decimal point.
- Lightroom has no API for shortcuts or context-menu entries. The macOS shortcut script uses the
  system *App Shortcuts* mechanism with the menu title prefixed by three spaces.

## Logging

The plug-in writes `AutoCrop.log` to Lightroom's log folder (macOS:
`~/Library/Logs/Adobe/Lightroom/LrClassicLogs/`, Windows:
`%LOCALAPPDATA%\Adobe\Lightroom\Logs\LrClassicLogs\`). Each run logs the version, the scan type and
its steps, and per photo whether the file or a preview was analysed, the engine result, the
orientation as read from Lightroom and the crop values applied. Ask users to attach it to bug
reports.

## Release checklist

Before a public release (beta or 1.0):

- [ ] `cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test --release`, `scripts/regress.py` clean
- [ ] `VERSION` and `CHANGELOG.md` updated; `scripts/third_party.py` output committed
- [ ] CI green (`.github/workflows/release.yml`; the Lua 5.1 syntax check must pass)
- [ ] Installed from the zip on a clean Mac / macOS user account; engine starts without a Gatekeeper dialog
- [ ] Installed from the zip on Windows; a batch runs without an error dialog
- [ ] A run in a new catalog, with *Tag uncertain crops* on and at least one uncertain photo
- [ ] Prints: a JPEG, a 16-bit TIFF, a file only Lightroom can read, a scan without a white edge, a scan
      rotated in Lightroom, a file name with non-English letters
- [ ] The release notes say what was tested on which system
- [ ] Tried on the oldest and newest Lightroom Classic available
- [ ] Batch of about 500 photos, a corrupt file, offline photos, a virtual copy, a rotated photo
- [ ] Release notes written; zip and `SHA256SUMS.txt` attached

## Release

1. Bump `VERSION` in `Info.lua`, update `CHANGELOG.md`, run `cargo test --release`.
2. Commit and push to `main`, then run `make release`. It checks that the tree is clean and pushed,
   that `CHANGELOG.md` has the version and that the tag is new, then creates and pushes the tag
   `v<VERSION>` (the version is read from `Info.lua`, so tag and plug-in always agree; `make
   check-release` only checks). Pushing the tag is what starts the release build:
   `.github/workflows/release.yml` builds the engines for macOS and Windows and attaches
   `AutoCrop.lrplugin.zip` and `SHA256SUMS.txt` to the GitHub release. Without `make`, for example on
   Windows: `git tag -a v0.3.0.17 -m "AutoCrop 0.3.0.17"` and `git push origin v0.3.0.17`.
   The same workflow runs for a push to `main` and can be started by hand on the *Actions* tab; the
   finished zip is then under *Artifacts* on the page of the run. If the macOS job ends with *The job
   was not acquired by Runner*, GitHub had no machine free: choose *Re-run failed jobs*. That is why the
   job uses an Intel machine; it builds both halves of the universal engine.
3. The macOS binary is ad-hoc signed only. Without an Apple Developer ID and notarisation, users
   who download the zip may hit Gatekeeper; the plug-in tries to remove the quarantine flag on
   first run and the README documents the manual command.

## Test material

Film: only the original author's own scans (camera scans of 35 mm film, `samples/`, git-ignored) were
used, and they are not in the repository. Public sets were checked: the BlueNeg negative previews
(Hugging Face) are already cropped to the frame and useless for this. More scans, especially from
other holders and film types, would help most.

Prints: only simulated scans (see *Print detector*). Real ones are needed.

## Windows

What exists:

- CI (`engine-win` job in `release.yml`) builds and tests `autocrop.exe` on `windows-latest`; the
  `package` job puts it in `AutoCrop.lrplugin/bin/win/`, so the release zip contains both engines.
  `scripts/build.sh` builds the macOS engine only; *Build and test* shows how to build the Windows one.
- `Engine.lua` runs `bin\win\autocrop.exe` with Windows quoting (see pitfalls above).
- The quarantine/`chmod` step is macOS-only and skipped on Windows.

What was tested in Lightroom Classic 15.0 on Windows, with 0.3.0.17, four real TIFF scans of prints and
a catalog without the keyword: Lightroom stores the crops exactly as sent, the keyword is created, set
and taken off again, the photos are found again for *Restore*, and film mode gets its previews. The
print and the film detector, which work differently, put the edges of these scans within 0.6 % of the
picture of each other.

What was tested outside Lightroom: CI runs the engine's own tests on Windows. The engine built there
and a MinGW build were then run under Wine, with identical results, started by the plug-in's own Lua
code through `cmd /c` against a simulated Lightroom SDK. That covered paths with spaces, `&`, `%` and
non-English letters, 16-bit TIFF, rotated and already cropped photos, a missing engine, a damaged
file, cancelling, Lightroom calls that fail, and the keyword in new and existing catalogs.

What is open in Lightroom on Windows: film scans, big batches, and SmartScreen or antivirus warnings
for the unsigned exe. When it is confirmed, update the notes in the README (*Beta* at the top,
*Limits*).

## Known gaps / ideas

- In Lightroom itself only prints have been tried, on Windows (see above). Nothing in this fork has been
  tried on macOS yet.
- The print detector was tuned on simulated scans and has seen only a few real ones. It handles one
  picture per scan, and only white or light grey around it.
- No notarised macOS binary (no Apple Developer ID): the engine is ad-hoc signed, and the plug-in
  removes the download quarantine flag on first run.
- The film detector was tested only on camera scans of 35 mm film from one setup; other formats and
  holders need sample scans.
- `docs/images/settings.png` still shows the settings dialog of the original version.
- No update check; no localisation (English only).
- Perspective correction is impossible with Lightroom's crop model.
