# Beta testing AutoCrop

> **This guide belongs to the [original project](https://github.com/agiagoulas/film-scan-autocrop-lightroom)**
> and is about its film mode on macOS. Test the original version for it, not this fork, and send
> feedback there. The parts that only exist in this fork (prints and scanner scans, reading scan files
> directly) are described in the [README](README.md).

AutoCrop crops camera-scanned 35 mm film frames in Lightroom Classic. It has been tested on one
person's scans (about 30 frames, one camera and holder). **Scans from other setups are what is
missing**, and that is what a beta tester can give.

## Who can help

- You digitise film with a **digital camera** (film holder, light table, copy stand), and
- you use **Lightroom Classic on a Mac** (Apple silicon or Intel).

The original version does not officially support Windows yet (an experimental, untested build exists;
if you are on Windows and want to try it, say so in your report). Flatbed or film-scanner files that
are already cropped are not useful here, because only this fork can crop them.

## What to do (about 20 minutes)

1. Install the plug-in from the [latest release](https://github.com/agiagoulas/film-scan-autocrop-lightroom/releases)
   of the original project as described in the [README](README.md#install). **Make a catalog backup
   first.** The plug-in only changes crop settings, and *Restore crops from before the last run* puts
   the earlier crops back, but a backup is cheap.
2. Select one roll (10–40 frames) and run **Library ▸ Plug-in Extras ▸ Auto-crop selected photos**.
3. Look at the results in the grid or Develop. For each photo decide: good, slightly off, or wrong.
4. Also try, if you can: a portrait frame, a very dark frame, a frame with the next picture visible
   at the edge, a different film stock or holder, a batch of 100+ photos.
5. Send feedback (below). The *bad* crops are the most valuable part.

## What to send

Use the [feedback form](https://github.com/agiagoulas/film-scan-autocrop-lightroom/issues/new?template=beta-feedback.yml)
or the *Bad crop* form for single photos. Helpful details:

- plug-in version (Plug-in Manager), Lightroom version, macOS version,
- your setup: camera, holder or carrier, light, film type,
- how many photos were good / slightly off / wrong,
- for wrong ones: a JPEG export of about 2000 px with the crop reset, and the lines of
  `AutoCrop.log` for that photo (`~/Library/Logs/Adobe/Lightroom/LrClassicLogs/`).

**Privacy:** anything attached to a GitHub issue is public. Only share scans you are happy to share,
and say whether they may be kept as test material. The plug-in itself sends nothing anywhere.

## Things to expect

- The first start may show a macOS "cannot be verified" dialog for the bundled program (there is no
  paid Apple developer certificate). The README has the one-line fix.
- Dark frames against a dark film rim are the hardest case. Those photos are tagged
  *AutoCrop: check*; the result dialog lists them.
- Where the plug-in finds no usable frame it does not crop at all: the photo keeps its crop, is
  tagged and listed. Half-frame, frames that fill the whole image and slides in dark mounts are
  known not to work (see *Limits* in the README).
- Mirrored (flipped) photos are skipped.

Thank you!
