# Changelog

The plug-in version is `VERSION` in `AutoCrop.lrplugin/Info.lua` and is shown in the Lightroom
Plug-in Manager. It is raised with every change.

## 0.2.0.11

- CI: newer versions of the GitHub actions (the old ones ran on the deprecated Node 20), and
  luacheck is blocking again after removing an unused variable. No change in behaviour.

## 0.2.0.10

- README: note that the project was developed together with an AI assistant.

## 0.2.0.9

- Beta call: `BETA.md` (guide for testers), a *Beta feedback* issue template, beta notice in the
  README and draft announcement texts in `docs/beta-announcement.md`. No change in behaviour.

## 0.2.0.8

- macOS only, stated plainly: the untested Windows pieces were removed from the plug-in, the build
  and the release workflow. On Windows the plug-in now says it is not supported instead of looking
  for a missing program. The macOS engine stays ad-hoc signed (no Apple Developer ID).

## 0.2.0.7

- Release preparation only, no change in behaviour: licence notices of the bundled libraries
  (`THIRD_PARTY_LICENSES.txt`), contributing and security notes, issue templates, privacy,
  uninstall and FAQ in the README, formatted and lint-clean engine code, CI checks
  (formatting, clippy, Lua 5.1 syntax, licence file) and checksums for releases.

## 0.2.0.6

- **A damaged or odd scan can no longer stop a batch.** The engine reports a failure per photo
  (and no longer panics on an empty or unusual measurement); the other photos are processed.
- **Faster:** the engine uses all cores. **Progress and cancel** now also work while the frames
  are detected (in batches of 12).
- **Restore crops from before the last run** (also under File ▸ Plug-in Extras), and the commands
  are available from the Develop module. **Reset crop** asks for confirmation first.
- Mirrored photos are skipped and listed instead of getting a wrong crop.
- Left-over temporary folders of interrupted runs are removed.
- Developer: `scripts/regress.py` compares the engine's results on the local scans with the
  accepted ones.

## 0.2.0.5

- **Sprocket holes.** The engine now finds the two rows of sprocket holes of 35 mm film. Their
  spacing fixes the size of the frame and the frame sits halfway between the rows, so an edge that
  is hidden against the film rim (a dark picture edge) is placed from the holes. Edges that agree
  with the holes are left as they are. On the test scans this corrected 04622 (the whole frame
  was too big) and refined 04573 and 04605; all other scans are unchanged.
- **Aspect ratio "Automatic (35 mm film)"** is the new default: the holes give the proportions
  when they are visible, otherwise 3:2 is used. A fixed ratio other than 3:2 switches the holes off.

## 0.2.0.4

- Detection: a scan with a wider frame than 3:2 (04624-type waterfall scan) was cropped too far
  left and narrow, cutting off the picture's right side. Complete frames may now deviate up to
  8 % from the chosen aspect ratio, and the frame found after refining the tilt is preferred when
  it is valid.

## 0.2.0.3

- Detection: scans where the picture is dark against a dark film rim (colour film with a dark
  brown rim) are now cropped to the picture instead of the whole film strip. Edges with little
  contrast count when the rim next to them is very smooth; dark rims may differ a little in tone;
  a frame that is already clearly smaller than the strip is no longer searched further (this had
  cut into the picture on one scan).
- Frames whose edge really cannot be seen are filled in from the aspect ratio and tagged
  *AutoCrop: check*.

## 0.2.0.2

- Crops are now computed exactly as Lightroom stores them (two corners of the tilted crop
  rectangle, in the unrotated frame), so portrait photos and tilted crops land correctly without
  a second correction pass.
- Photos that were rotated in Lightroom are mapped correctly.
- Fewer metadata writes per photo: only photos with an existing crop are reset first, no
  correction pass, and the keyword is only touched when needed. This should make the *unknown error
  while writing metadata* message much rarer.
- Removed the calibration commands and the geometry/tilt options; they are no longer needed.
- Version shown in the Plug-in Manager, in the settings dialog and in the log.
- Added README, developer documentation and the MIT license.

## 0.1.x

- Frame detection reworked (film base tone, texture edges, aspect ratio), result dialog lists
  uncertain photos, settings dialog, author information.
