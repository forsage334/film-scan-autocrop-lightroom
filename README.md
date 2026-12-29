# AutoCrop for Lightroom Classic

Crops scans automatically. Select your scans, run one command, and every photo gets its crop and
tilt set to the picture itself. Everything stays editable with Lightroom's normal Crop tool, and
everything runs on your own computer.

It works with two kinds of scans:

- **Prints and scanner scans:** flatbed or film-scanner scans that are already cropped to the
  picture and only have white left around it.
- **Film photographed with a camera:** frames on a light table or in a film holder, with the film
  rim visible around the picture.

> **This is a fork** of [AutoCrop by Alexander Giagoulas](https://github.com/agiagoulas/film-scan-autocrop-lightroom),
> which crops film photographed with a camera, on macOS. New here: prints and scanner scans, and
> Windows. The film detection is unchanged. Please report problems with the new parts
> [here](../../issues), not to the original project.
>
> **Beta.** Tried in Lightroom Classic 15.0 on Windows with a batch of 57 real scans of prints: all of
> them were cropped correctly. Film scans in this fork, macOS and other Lightroom versions have only been
> tested with a simulated Lightroom. Try it on a few photos first.

## Examples

**Prints and scanner scans**

| Before | After |
| --- | --- |
| ![Tilted print with a paper border on the white of the scanner](docs/images/print-before-1.jpg) | ![Cropped to the picture and straightened](docs/images/print-after-1.jpg) |
| ![Scan cut to the picture, with thin white wedges left along the edges](docs/images/print-before-2.jpg) | ![Cropped to the picture and straightened](docs/images/print-after-2.jpg) |

*Simulated scans: two of the pictures below, placed on white like a print on a flatbed. The grey
line only marks the edge of the scan. Right: the crop AutoCrop finds.*

**Film photographed with a camera**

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

- Finds the picture in each scan and sets Lightroom's **crop rectangle and angle**.
  - *Prints and scanner scans:* the white around the picture is cut away, whether it is on all
    sides, on some sides, or only a thin wedge next to a slightly tilted print. The print's own
    white paper border can go too. A scan without a white edge is left alone.
  - *Film:* film rim, sprocket holes, neighbouring frames and holder are cut away. Works with
    positive and negative scans, light or dark film holders.
- Works on **every photo on its own**, so position, size and tilt can differ from scan to scan.
  Portrait and landscape pictures can be mixed in one run.
- **Non-destructive**: nothing is exported or overwritten. ⌘Z / Ctrl+Z undoes the crop of a run
  (sometimes twice: where Lightroom has to render a preview of a photo that already has a crop,
  resetting that crop is its own step), and **Restore crops from before the last run** puts back
  the crops the photos had before it, also after restarting Lightroom. Make a catalog backup
  before you try it on a big batch.
- **Local**: no uploads, no account, no internet connection needed.
- Photos it is unsure about get the keyword **AutoCrop: check**, and the result dialog lists them
  by name so you can look at those first.

## Requirements

- Lightroom Classic (a recent version; the plug-in uses the Lightroom SDK 6 interface).
- **Windows** 10 or later (64-bit), or **macOS** (Apple silicon and Intel).

## Install

1. Download `AutoCrop.lrplugin.zip` from the [latest release](../../releases/latest) of this
   repository and unzip it. Do not take the *Source code* files listed next to it: the detection
   engine is not in them. The releases of the original project do not have the print mode.
2. Move the `AutoCrop.lrplugin` folder somewhere permanent (Lightroom reads it from there every
   time it starts, so do not leave it in Downloads).
3. In Lightroom Classic: **File ▸ Plug-in Manager… ▸ Add**, choose the `AutoCrop.lrplugin` folder.
   The status should read *Installed and running*.

There is no separate installer or app. To update, quit Lightroom, replace the folder with the new
version and restart (or click *Reload Plug-in* in the Plug-in Manager). This also works for
updating the original version: your settings are kept, and the scan type starts as *Prints and
scanner scans*.

**Windows:** the bundled program `bin\win\autocrop.exe` is not signed. If the plug-in says that the
detection engine is missing, check whether your antivirus program removed it.

**macOS:** if macOS says the engine *cannot be opened because the developer cannot be verified*,
open Terminal and run the following once (adjust the path):

```bash
xattr -dr com.apple.quarantine /path/to/AutoCrop.lrplugin
```

## Use

1. Choose the **scan type** once: **Library ▸ Plug-in Extras ▸ Auto-crop settings…**. *Prints and
   scanner scans* is preset. One run uses one scan type, so crop prints and film separately.
2. In the Library module, select the scans you want to crop.
3. **Library ▸ Plug-in Extras ▸ Auto-crop selected photos**.
4. Wait for the result dialog. It says how many photos were cropped and lists
   - the photos it was not sure about,
   - the photos where it found no clear picture edges or no frame (these keep the crop they had),
   - prints without a white edge (left as they are).

   The first two groups get the keyword *AutoCrop: check*, and *Select uncertain photos* selects
   exactly those, ready to be checked in Develop.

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

| Setting | For | What it does |
| --- | --- | --- |
| **Scan type** | | *Prints and scanner scans* (default) if there is only white around the picture, *Film photographed with a camera* if the film rim is visible. |
| **Also cut off the print's own white paper border** | Prints | On by default. Switch it off to keep the paper border and remove only the scanner's white. |
| **Trim inward** | Prints | Cuts a little into the picture on every side where white was removed, so no thin white line stays visible. Default 0.2 %. |
| **Aspect ratio** | Film | *Automatic (35 mm film)* is the default: where the sprocket holes are visible they give the size and place of the frame, otherwise 3:2 is assumed. Choose a fixed ratio for other formats, or *No aspect lock* if your frames vary. |
| **Trim inward** | Film | Cuts a little into the picture on every side so no thin line of film rim stays visible. Default 0.6 %. Raise it if you still see a sliver; a negative value keeps some of the rim. |
| **Tag uncertain crops** | Both | Adds the keyword *AutoCrop: check* to photos the detection was unsure about and to photos where it found no clear edges or no frame. |

Prints need no aspect ratio: any shape works.

<img src="docs/images/settings.png" alt="Settings dialog of the original version" width="600">

*The dialog of the original version. This version has the scan type at the top, followed by the
settings for prints and the settings for film.*

### Keyboard shortcut (macOS)

Lightroom does not let plug-ins define shortcuts, but macOS can: **System Settings ▸ Keyboard ▸
Keyboard Shortcuts ▸ App Shortcuts ▸ +**, application *Adobe Lightroom Classic*, menu title
`   Auto-crop selected photos` (with **three leading spaces**, as Lightroom lists plug-in entries),
and your key combination. Restart Lightroom afterwards.

## How it works

The plug-in comes with a small program that looks at each picture and returns the crop. It is
classic image processing: no AI, no cloud.

*Prints and scanner scans:* the program reads the scan file itself if it is a JPEG, TIFF or PNG; of
other files Lightroom renders a small preview. It measures the white along the edge of the scan,
follows it inwards until the picture starts, and lays a straight line along each side. Then it measures
every side again in the full-size scan, so that the crop starts right behind blur and shadow. The crop is
laid inside all four sides, at the tilt that costs the least of the picture. At the end the program checks
whether any white is left in the finished crop.

*Film:* Lightroom renders a small preview of each photo. The program looks for the straight edges of
the picture frame and, on 35 mm film, for the two rows of sprocket holes, whose fixed spacing tells
how large the frame is and where it sits.

The result is turned into crop settings and applied. Previews live in a temporary folder and are
deleted when the run ends.

## Privacy

AutoCrop works completely on your computer. The plug-in makes no network connections and
collects nothing. It only reads your scan files and never writes to them. The previews it asks Lightroom for are
written to a temporary folder, read by the bundled program, and deleted when the run ends (if a run
was interrupted, leftovers older than a day are removed at the next run). Your photos and catalog
are only changed by the crop settings it applies.

## Uninstall

Lightroom Classic ▸ File ▸ Plug-in Manager ▸ select *AutoCrop* ▸ **Remove**, then delete the
`AutoCrop.lrplugin` folder. Crops that were applied stay on your photos (they are ordinary crop
settings); use *Reset crop* first if you want them gone. The keyword *AutoCrop: check*, if you
used it, stays in your catalog until you delete it in the Keyword List.

## FAQ

**Does it change my files?** The pictures never. It only sets crop settings in the Lightroom
catalog. If you have *Automatically write changes into XMP* switched on, Lightroom saves them as it
saves any other edit: in a sidecar file for raw photos, in the metadata of the file itself for JPEG
and TIFF.

**Can I fine-tune a crop afterwards?** Yes, with Lightroom's Crop tool. Nothing is locked.

**Does it work with scans from a flatbed or film scanner?** Yes, with the scan type *Prints and
scanner scans*, if there is only white around the picture. If the scan shows the film rim, use the
film type.

**Can I scan several prints at once?** Not for this plug-in. A photo in Lightroom has one crop, so
the pictures are not separated: the crop goes round all of them. Let your scanner software split
them first.

**Does it work with slides, 120 film or half-frame?** 120 film (6x6, 6x9, 6x4.5 landscape) and
slides in light mounts worked in synthetic tests when the right aspect ratio is chosen in the
settings; the sprocket-hole help is for 35 mm film only. Half-frame, portrait frames lying in a
landscape strip and slides in dark mounts are **not supported** (see Limits).

**Why is a photo tagged "AutoCrop: check"?** An edge was hard to see: a very pale sky that runs into
the white of the scanner, a dark picture edge against the film rim, or a side that had to be worked
out from the others. Or some white is still in the crop, for example at a bent corner. The crop is
usually still close.

Prints with uneven sides are tagged as well, if the sides differ by more than 1°. The crop is a straight
rectangle and cuts off a good part of such a picture. If you would rather keep the uneven sides, use
*Reset crop on selected photos* or draw the crop by hand.

## Troubleshooting

**Almost every crop is wrong.** Check the *scan type* in the settings first: scans with only white
around the picture need *Prints and scanner scans*, scans with a visible film rim need *Film
photographed with a camera*.

**"Stopped while …"** The message names the step that failed and shows the error text. Crops that
were reset for the previews are put back.

**"bad argument #2 to 'format' (number expected, got string)".** Versions up to 0.3.0.16, the original
ones included, stop with this error in every catalog that does not have the keyword *AutoCrop: check*
yet. Install version 0.3.0.17 or later. With an older version, switch off *Tag uncertain crops* in the
settings.

**"The detection engine is missing."** The plug-in folder has no `bin` folder, or an antivirus
program removed the program in it. Install the plug-in from the finished zip file.

**"There was an unknown error while writing metadata to this photo."**
Lightroom shows this when it cannot update the photo's metadata file (for raw files the `.xmp`
sidecar) after a change. It happens with any develop change, not only crops. Common causes:
the folder or file is read-only or locked, the drive is a network share or was disconnected, or
another program is touching the file. Check the permissions of the photo's folder, or switch off
*Catalog Settings ▸ Metadata ▸ Automatically write changes into XMP*. Choosing *Retry* usually
works. AutoCrop only changes a photo when needed (a photo without a crop is changed once).

**A crop is wrong.** Photos with a wrong crop are usually tagged *AutoCrop: check*. You can fix any
crop with the Crop tool, or press *Reset crop* and crop by hand. [CONTRIBUTING.md](CONTRIBUTING.md)
says where to report it and what to send.

**A thin white line or a line of film rim is still visible.** For prints, install version 0.3.0.18 or
later first: older versions often left a line of white or shadow. Otherwise raise *Trim inward* in the
settings. Prints and film frames are rarely perfectly rectangular, and one rotated rectangle cannot
follow all four sides exactly.

**White stays along a whole side of a print.** Versions up to 0.3.0.17 did not see the edge where the
white is much darker on one side than elsewhere in the scan. Install version 0.3.0.18 or later.

**A white triangle stays along one side of a print.** The sides of the print are not parallel. Install
version 0.3.0.19 or later.

**Log file.** The plug-in writes `AutoCrop.log` to Lightroom's log folder:

- Windows: `%LOCALAPPDATA%\Adobe\Lightroom\Logs\LrClassicLogs\`
- macOS: `~/Library/Logs/Adobe/Lightroom/LrClassicLogs/`

It lists the steps of each run and, for every photo, what was detected and which crop was applied.
It contains file names, folder names and numbers, no image data.

## Limits

Be aware of these before you run it on a big batch:

- A few wrong crops are not tagged (a small share in tests). Skim the batch after a run.
- Crops the plug-in is very unsure about (confidence below about 35 %) are **not applied**: the
  photo keeps its crop, is listed in the result dialog and gets the keyword *AutoCrop: check*.
- Lightroom crops are a single rotated rectangle: no perspective correction.
- Photos that are *mirrored* (flipped) in Lightroom are skipped and listed in the result dialog.
- The run can be cancelled from the progress bar.

**Prints and scanner scans**

- Prints have been tried on one batch of 57 real scans (with version 0.3.0.18), and all crops were right.
  Of 520 simulated scans with harder cases, 509 were cropped correctly and 8 of the other 11 were tagged.
  Other scanners and photos may do worse.
- **Prints with uneven sides** lose a wedge of the picture at some sides, because the crop is straight. If
  the sides differ by more than 1°, the photo is tagged. If they differ by more than about 3.5°, some
  white can be left.
- **One picture per scan.** With several prints on one scan the crop goes round all of them.
- **Only white or light grey is removed.** A black background (open scanner lid) or a black scanner
  edge counts as part of the picture, and such a scan is left as it is.
- **Very pale skies** that run into the white can be cut off, because there is no edge to see. Most
  of these photos are tagged, but not all.
- **Printed lines or bands within the outer 1.5 % of the picture** are difficult: 89 of 96 such scans were
  correct, the others lost a line or kept a trace of the edge without a tag.
- Prints may be tilted by up to about 10 degrees.
- White narrower than about 0.3 % of the scan's longer side can stay, and prints with rounded
  corners keep some white in the corners.
- Prints with a very wavy (deckle) edge may not be recognised. They are then tagged and not cropped.

**Film photographed with a camera**

- Developed and tested with camera scans of 35 mm film on macOS, from one camera and one film
  holder. Other setups may need more work.
- **The frame needs a visible border.** If the picture fills the whole image or reaches past its
  edge (no rim or holder on some sides), the crop is unreliable.
- **Not supported:** half-frame film, frames that are portrait while the strip lies landscape
  (for example 6x4.5 as the film lies), and slides in dark plastic mounts.
- **Weak spots:** very dark or very bright exposures, strongly lifted blacks, tilt of more than
  5 degrees, and scans where a thin film rim is visible inside a black mask. These are usually
  tagged, but not always, so look through the result.
- If a whole frame blends into the rim, the crop is filled in from the aspect ratio and the photo
  is tagged for review.
- Cropping uses all processor cores; a roll of 36 takes well under a minute.

## License and author

MIT License, see [LICENSE](LICENSE); the licences of the libraries in the bundled program are in
`THIRD_PARTY_LICENSES.txt`. Made by [Alexander Giagoulas](https://github.com/agiagoulas).

The original project was developed together with an AI coding assistant (Claude, by Anthropic). The
design, testing on real scans and release decisions are the author's; the code was written and
reviewed in that collaboration. The changes in this fork (everything from 0.3.0.16 on in the
[changelog](CHANGELOG.md)) were also written by Claude and are not checked or endorsed by the
original author.

AutoCrop is an independent project and is not affiliated with or endorsed by Adobe. Adobe and
Lightroom are trademarks of Adobe Inc.; Negative Lab Pro is a product of its own makers.
Developer documentation: [DEVELOPERS.md](DEVELOPERS.md). Reporting a bad crop and changing the
code: [CONTRIBUTING.md](CONTRIBUTING.md).
