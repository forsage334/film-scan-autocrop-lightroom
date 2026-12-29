# Changelog

The plug-in version is `VERSION` in `AutoCrop.lrplugin/Info.lua` and is shown in the Lightroom
Plug-in Manager. It is raised with every change. Versions up to 0.2.0.15 are those of the
[original project](https://github.com/agiagoulas/film-scan-autocrop-lightroom); from 0.3.0.16 on they
belong to this fork.

## 0.3.0.19

Prints and scanner scans; film detection is unchanged. Checked with simulated scans and with a scan
rebuilt from a screenshot of the sample, not yet with the scan itself.

- **Fixed: a white triangle could stay along one side of prints whose sides are not parallel**, and the
  photo got no tag ([#3](../../issues/3), sample 433). Old prints were often trimmed by hand. The tilt
  followed the sides that agree with each other and ignored the others, and a line of the crop could not go
  deep enough for a wedge. Now every side is measured along its own line, and the crop is laid inside all
  four of them, at the tilt that costs the least of the picture.
- **Photos with strongly uneven sides are tagged.** If the sides differ by more than 1°, the photo is
  cropped and gets the keyword *AutoCrop: check*. A straight crop costs a good part of the picture there,
  and it can be better to keep the uneven sides.
- Curved cuts are followed up to the corners.
- The check of the finished crop also notices white that is darker in the shadow of the print.
- Prints with parallel sides are cropped as before. Their tilt can change by a few hundredths of a degree.
- Engine: `--report` shows the tilt of every side and how many pixels of the picture are given up there.
- Releases: the macOS engine is now built on Linux, because GitHub often had no Mac free. It asks for the
  same macOS versions as before, but it has not been started on a Mac yet.

## 0.3.0.18

Prints and scanner scans; film detection is unchanged. Both problems come from a first batch of real
800 dpi scans ([#2](../../issues/2)). Checked with the 57 scans of that batch in Lightroom Classic 15.0 on
Windows: all crops are right, no side has white left, and one photo is tagged for a check.

- **Fixed: white could stay along a whole side, and the photo got no tag** (samples 617 and 632). The
  detector expected one tone of white in the whole scan. Next to a dark print, or where little white is
  left, the scanner lid can be much darker than elsewhere, and such a side was taken for picture that
  reaches the border of the scan. Sides are now also found by the line along which the colours change,
  whatever the tone of the white.
- **Fixed: thin slivers of white or shadow along an edge** (samples 598, 602 and 614). The crop was placed
  in a small copy of the scan, where one pixel stands for three or four, and in the middle of the blur.
  Now every side is measured again in the full-size scan, piece by piece, and the crop starts where blur
  and shadow are over. In an 800 dpi scan that takes 2 to 3 pixels more per side.
- **The finished crop is checked.** If part of a side still looks like the scanner lid, the photo gets the
  keyword *AutoCrop: check*.
- Fewer photos are tagged although their crop is fine.
- Engine: the new option `--report` writes what was measured on each print into a text file (numbers and
  colours, no paths), to find out why a crop is off.

## 0.3.0.17

- **Fixed: every run stopped with *bad argument #2 to 'format' (number expected, got string)*** in
  catalogs that do not have the keyword *AutoCrop: check* yet ([#1](../../issues/1)). The plug-in
  created the keyword and asked it for its photos in the same step, but a new keyword cannot be used
  before Lightroom has saved it. Lightroom then took back the whole step, the crops and the keyword, and
  the next run failed in the same place. All earlier versions do this, the original 0.2.0.15 included.
- **The keyword can no longer get in the way of the crops.** If there is a problem with it, the photos are
  cropped all the same and the result dialog says so.
- The keyword is only created when there is a photo to tag. If you have moved it below another
  keyword, photos that are fine now lose it there too.
- **Confirmed in Lightroom itself** (Lightroom Classic 15.0 on Windows, four real scans of prints, a
  catalog without the keyword): the crops are stored exactly as sent, the keyword is created, set and
  taken off again, and film mode gets its previews.
- Releases are built on an Intel Mac, because GitHub often had no other one free. The macOS engine is
  still made for both kinds of Mac.
- Docs and issue forms: problems with this fork can now be reported in its own issue tracker.

## 0.3.0.16

First version of this fork. Tested with simulated scans and a simulated Lightroom, not yet confirmed
in Lightroom itself.

- **Prints and scanner scans.** New scan type for flatbed and film-scanner scans that are already
  cropped to the picture and only have white around it (on all sides, on some, or as thin wedges
  next to a slightly tilted print). It has its own detector (`engine/src/print.rs`), its own trim
  setting (default 0.2 %) and can take off the print's white paper border as well. Scans without a
  white edge are left alone.
- **The new scan type is the default.** For film choose *Film photographed with a camera* in the
  settings; its detection is unchanged.
- **Print scans are read directly.** JPEG, TIFF and PNG files no longer go through a Lightroom
  export, and existing crops are not reset first. Other formats still use previews.
- **Most failing Lightroom calls no longer end the run.** If Lightroom cannot render previews, the files
  themselves are now used where possible; problems with the log or the progress bar are ignored; a
  refused crop is listed for that photo only. An unexpected error now says what the plug-in was doing.
  (Meant to get past *bad argument #2 to 'format' (number expected, got string)*, but it did not:
  see 0.3.0.17.)
- A missing detection engine is reported before the run starts.
- Engine: errors are passed on to the message; 16-bit scans of a full page at 1200 dpi can be read;
  numbers are written with a decimal point on systems that use a comma; file names with non-English
  letters are safe. The Windows engine does not need the Visual C++ runtime.
- Docs: README, developer notes and the other guides cover both scan types and Windows; the log
  folder on Windows is corrected.

## 0.2.0.15

- **A failed run puts the crops back.** If a run stopped with an error after it had reset existing
  crops for the previews, those crops stayed reset. They are now restored and the temp folder is
  removed.
- **Asks before cropping everything.** With no photo selected Lightroom hands over the whole grid
  or filmstrip; the plug-in now asks first.
- **Videos are left out** (and counted in the result dialog).
- **Catalog writes wait up to 30 s** when Lightroom is busy instead of failing at once (also in
  Restore and Reset crop).
- **Photos without a usable frame are tagged** *AutoCrop: check* and included in *Select uncertain
  photos*. Photos that could not be read (offline, damaged) are now listed as such.
- Settings: the 4:3 entry no longer mentions half-frame, which is not supported.
- Docs corrected (undo steps, File menu commands, temp-folder clean-up, beta guide).

## 0.2.0.14

- **Windows build (experimental, untested).** The release workflow now also builds
  `autocrop.exe`, and the plug-in starts it with Windows quoting instead of refusing to run. It has
  not been run on Windows yet; the README still lists macOS only until a tester confirms it.
- README: new *Limits* section (frames without a border, half-frame, portrait frames in a
  landscape strip, dark mounts, exposure extremes).

## 0.2.0.13

- **Doubtful crops are no longer applied.** A stress test on synthetic border variants showed that
  crops with a confidence below 0.35 are mostly wrong (75 % bad between 0.2 and 0.35). They now
  leave the photo as it was and are listed in the result dialog instead of being applied and
  tagged. Crops from 0.35 to 0.5 are still applied and tagged *AutoCrop: check*. No change on
  the 31 real test scans (their lowest confidence is 0.45).

## 0.2.0.12

- **Sprocket holes now place the frame.** On five scans the frame was cut or placed wrongly and
  the photo was not tagged. The engine now finds the holes more reliably (holes that touch a dark
  rim, which failed on one scan), lets them fix the frame across the strip, and finds the position
  along the strip with the known frame length. A lone edge near the border can no longer become a
  frame (this produced a 12 % wide sliver on one scan).
- **Honest confidence.** A frame that the holes contradict is tagged *AutoCrop: check*; a frame
  that is implausibly small gets no crop at all (the photo keeps what it had) and is listed.
- **Previews are 2000 px instead of 1600 px.** The results depended on the preview size on some
  scans; at 2000 px (an exact 2:1 reduction to the engine's working size) they are steady.
- Developer: `scripts/regress.py` uses `samples/good/` and the fresh engine build.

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
