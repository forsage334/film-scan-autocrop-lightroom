# AutoCrop for Lightroom Classic

> **Beta.** Tested on one setup so far. If you digitise 35 mm film with a camera and use Lightroom
> Classic on a Mac, please help test it: see [BETA.md](BETA.md).

Crops camera-scanned film frames automatically. Select your scans, run one command, and every
photo gets its crop and tilt set to the picture inside the film rim. Everything stays editable
with Lightroom's normal Crop tool, and everything runs on your own computer.

| Before | After |
| --- | --- |
| ![Scan with film rim](docs/images/before-1.jpg) | ![Cropped](docs/images/after-1.jpg) |
| ![Scan with film rim](docs/images/before-2.jpg) | ![Cropped](docs/images/after-2.jpg) |
| ![Scan with film rim](docs/images/before-3.jpg) | ![Cropped](docs/images/after-3.jpg) |
| ![Scan with film rim](docs/images/before-4.jpg) | ![Cropped](docs/images/after-4.jpg) |

*Left: the scan as photographed. Right: the crop AutoCrop sets, straightened and with the rim
removed. The pictures above were rendered from the detected crop; in Lightroom the crop is
stored as ordinary crop settings.*

## What it does

- Finds the picture frame in each scan (film rim, sprocket holes, neighbouring frames and holder
  are cut away) and sets Lightroom's **crop rectangle and angle**.
- Works on **every photo on its own**, so frame position, size and tilt can differ from shot to
  shot. Portrait and landscape frames can be mixed in one run.
- Works with positive and negative scans, light or dark film holders.
- **Non-destructive**: nothing is exported or overwritten. ⌘Z / Ctrl+Z undoes the crop of a run
  (twice if the photos already had a crop, because resetting it is its own step), and **Restore crops from before the last run** puts back the crops the photos had before it,
  also after restarting Lightroom. Make a catalog backup before you try it on a big batch.
- **Local**: no uploads, no account, no internet connection needed.
- Photos it is unsure about get the keyword **AutoCrop: check**, and the result dialog lists them
  by name so you can look at those first.

It is made for **camera scans of film** (for example a digital camera and a light table or film
holder), where the film rim and holder are visible around each frame.

## Requirements

- Lightroom Classic (a recent version; the plug-in uses the Lightroom SDK 6 interface).
- **macOS** (Apple silicon and Intel). Windows is not supported yet: the plug-in tells you so
  instead of running.

## Install

1. Download `AutoCrop.lrplugin.zip` from the [Releases](https://github.com/agiagoulas/film-scan-autocrop-lightroom/releases) page and unzip it.
2. Move the `AutoCrop.lrplugin` folder somewhere permanent (Lightroom reads it from there every
   time it starts, so do not leave it in Downloads).
3. In Lightroom Classic: **File ▸ Plug-in Manager… ▸ Add**, choose the `AutoCrop.lrplugin` folder.
   The status should read *Installed and running*.

There is no separate installer or app. To update, quit Lightroom, replace the folder with the new
version and restart (or click *Reload Plug-in* in the Plug-in Manager).

If macOS says the engine *cannot be opened because the developer cannot be verified*, open
Terminal and run the following once (adjust the path):

```bash
xattr -dr com.apple.quarantine /path/to/AutoCrop.lrplugin
```

## Use

1. In the Library module, select the scans you want to crop.
2. **Library ▸ Plug-in Extras ▸ Auto-crop selected photos**.
3. Wait for the result dialog. It says how many photos were cropped and lists those it was not
   sure about and those where it found no usable frame (these keep the crop they had). Both groups
   get the keyword *AutoCrop: check*, and *Select uncertain photos* selects exactly those, ready to
   be checked in Develop.

If nothing is selected, Lightroom hands over every photo in the grid or filmstrip; AutoCrop asks
before it crops them all. Videos are left out.

Running it again on photos that already have a crop starts from scratch with the current settings.
**Restore crops from before the last run** takes the last run back. **Reset crop on selected
photos** removes the crop of the selected photos (it asks first). The crop and restore commands
are also in *File ▸ Plug-in Extras*, so they work from the Develop module as well.

<img src="docs/images/menu.png" alt="AutoCrop commands in the File menu under Plug-in Extras" width="420">

*In **File ▸ Plug-in Extras** the commands carry the prefix "AutoCrop:".*

<img src="docs/images/result-dialog.png" alt="Result dialog: Cropped 38 of 38 photos, not sure about 5, with a button to select them" width="300">

*The result dialog lists the photos the plug-in was unsure about; **Select uncertain photos**
selects them so you can check them first.*

### Settings

**Library ▸ Plug-in Extras ▸ Auto-crop settings…** (also available from the Plug-in Manager).

| Setting | What it does |
| --- | --- |
| **Aspect ratio** | *Automatic (35 mm film)* is the default: where the sprocket holes are visible they give the size and place of the frame, otherwise 3:2 is assumed. Choose a fixed ratio for other formats, or *No aspect lock* if your frames vary. |
| **Trim inward** | Cuts a little into the picture on every side so no thin line of film rim stays visible. Default 0.6 %. Raise it if you still see a sliver; a negative value keeps some of the rim. |
| **Tag uncertain crops** | Adds the keyword *AutoCrop: check* to photos the detection was unsure about and to photos where it found no usable frame. |

<img src="docs/images/settings.png" alt="AutoCrop settings dialog" width="600">

### Keyboard shortcut (macOS)

Lightroom does not let plug-ins define shortcuts, but macOS can: **System Settings ▸ Keyboard ▸
Keyboard Shortcuts ▸ App Shortcuts ▸ +**, application *Adobe Lightroom Classic*, menu title
`   Auto-crop selected photos` (with **three leading spaces**, as Lightroom lists plug-in entries),
and your key combination. Restart Lightroom afterwards.

## How it works

For each photo the plug-in asks Lightroom for a small preview, and a small program bundled with
the plug-in looks for the straight edges of the picture frame and, on 35 mm film, for the two rows of
sprocket holes, whose fixed spacing tells how large the frame is and where it sits: classic
image processing, no AI, no cloud. The result is turned into crop settings and applied. The previews live in a temporary
folder and are deleted when the run ends.

## Privacy

AutoCrop works completely on your computer. The plug-in makes no network connections and
collects nothing. The previews it asks Lightroom for are written to a temporary folder, read by
the bundled program, and deleted when the run ends (if a run was interrupted, leftovers older than a day are removed at
the next run). Your photos and catalog are only changed by the crop settings it applies.

## Uninstall

Lightroom Classic ▸ File ▸ Plug-in Manager ▸ select *AutoCrop* ▸ **Remove**, then delete the
`AutoCrop.lrplugin` folder. Crops that were applied stay on your photos (they are ordinary crop
settings); use *Reset crop* first if you want them gone. The keyword *AutoCrop: check*, if you
used it, stays in your catalog until you delete it in the Keyword List.

## FAQ

**Does it change my files?** No. It only sets crop settings in the Lightroom catalog (and, if you
have *Automatically write changes into XMP* switched on, in the usual sidecar files).

**Can I fine-tune a crop afterwards?** Yes, with Lightroom's Crop tool. Nothing is locked.

**Does it work with scans from a flatbed or film scanner?** It is built for camera scans where
the film rim or holder is visible around the frame. Scans that are already cropped to the
picture have nothing to detect.

**Does it work with slides, 120 film or half-frame?** 120 film (6x6, 6x9, 6x4.5 landscape) and
slides in light mounts worked in synthetic tests when the right aspect ratio is chosen in the
settings; the sprocket-hole help is for 35 mm film only. Half-frame, portrait frames lying in a
landscape strip and slides in dark mounts are **not supported** (see Limits).

**Why is a photo tagged "AutoCrop: check"?** The frame was hard to see (dark picture edge against
the film rim) or one side had to be worked out from the others. The crop is usually still close.

## Troubleshooting

**"There was an unknown error while writing metadata to this photo."**
Lightroom shows this when it cannot update the photo's metadata file (for raw files the `.xmp`
sidecar) after a change. It happens with any develop change, not only crops. Common causes:
the folder or file is read-only or locked, the drive is a network share or was disconnected, or
another program is touching the file. Check the permissions of the photo's folder, or switch off
*Catalog Settings ▸ Metadata ▸ Automatically write changes into XMP*. Choosing *Retry* usually
works. AutoCrop only changes a photo when needed (a photo without a crop is changed once).

**A crop is wrong.** Photos with a wrong crop are usually tagged *AutoCrop: check*. You can fix any
crop with the Crop tool, or press *Reset crop* and crop by hand. If you would like it fixed in the
plug-in, open an [issue](https://github.com/agiagoulas/film-scan-autocrop-lightroom/issues) and
attach the scan (a 2000 px JPEG export is enough) and the log file described below.

**A thin line of film rim is still visible.** Raise *Trim inward* in the settings. Frames are
rarely perfectly rectangular on the film, and one rotated rectangle cannot follow all four sides
exactly.

**Log file.** The plug-in writes `AutoCrop.log` to Lightroom's log folder (on macOS
`~/Library/Logs/Adobe/Lightroom/LrClassicLogs/`). It lists, for every photo, what was detected and
which crop was applied. It contains file names and numbers, no image data.

## Limits

Be aware of these before you run it on a big batch:

- Developed and tested with camera scans of 35 mm film on macOS, from one camera and one film
  holder. Other setups may need more work; please report them.
- **The frame needs a visible border.** If the picture fills the whole image or reaches past its
  edge (no rim or holder on some sides), the crop is unreliable. Crops the plug-in is very unsure
  about (confidence below about 35 %) are **not applied**: the photo keeps its crop, is listed
  in the result dialog and gets the keyword *AutoCrop: check*.
- **Not supported:** half-frame film, frames that are portrait while the strip lies landscape
  (for example 6x4.5 as the film lies), and slides in dark plastic mounts.
- **Weak spots:** very dark or very bright exposures, strongly lifted blacks, tilt of more than
  5 degrees, and scans where a thin film rim is visible inside a black mask. These are usually
  tagged, but not always, so look through the result.
- A few wrong crops are not tagged (a small share in tests). Skim the batch after a run.
- If a whole frame blends into the rim, the crop is filled in from the aspect ratio and the photo
  is tagged for review.
- Lightroom crops are a single rotated rectangle: no perspective correction.
- Photos that are *mirrored* (flipped) in Lightroom are skipped and listed in the result dialog.
- Cropping uses all processor cores; a roll of 36 takes well under a minute. The run can be
  cancelled from the progress bar.

## License and author

MIT License, see [LICENSE](LICENSE); the licences of the libraries in the bundled program are in
`THIRD_PARTY_LICENSES.txt`. Made by [Alexander Giagoulas](https://github.com/agiagoulas).

This project was developed together with an AI coding assistant (Claude, by Anthropic). The
design, testing on real scans and release decisions are the author's; the code was written and
reviewed in that collaboration, so please report anything that looks wrong.

AutoCrop is an independent project and is not affiliated with or endorsed by Adobe. Adobe and
Lightroom are trademarks of Adobe Inc.; Negative Lab Pro is a product of its own makers.
Developer documentation: [DEVELOPERS.md](DEVELOPERS.md). Contributions and bad-crop reports are
welcome: [CONTRIBUTING.md](CONTRIBUTING.md).
