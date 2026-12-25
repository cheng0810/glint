<p align="right">
    <strong>EN</strong> | <a href="README.zh-TW.md">繁</a>
</p>

<div align="center">
    <img src="assets/icons/app-512.png" width="120" height="120" alt="Glint icon">
    <h1>Glint 微光</h1>
</div>

<p align="center">
    <em>A Windows photo viewer that opens fast and keeps up with you.</em>
</p>

<p align="center">
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/Windows-10%20x64-5e81ac?style=flat&amp;labelColor=e5e9f0" alt="Windows 10 x64"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/HEIC-built%20in-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/HEIC-built%20in-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="Built-in HEIC support"></picture>
    <picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/Rust-Slint-4c566a?style=flat&amp;labelColor=3b4252&amp;logo=rust&amp;logoColor=eceff4"><img src="https://img.shields.io/badge/Rust-Slint-d8dee9?style=flat&amp;labelColor=e5e9f0&amp;logo=rust&amp;logoColor=2e3440" alt="Built with Rust and Slint"></picture>
    <a href="LICENSE"><picture><source media="(prefers-color-scheme: dark)" srcset="https://img.shields.io/badge/License-GPL--3.0-4c566a?style=flat&amp;labelColor=3b4252"><img src="https://img.shields.io/badge/License-GPL--3.0-d8dee9?style=flat&amp;labelColor=e5e9f0" alt="License: GPL-3.0-only"></picture></a>
</p>

<p align="center">
    <img src="assets/readme/viewer.png" alt="Glint displaying a generated landscape with a single-photo canvas and rounded glass controls">
</p>

Glint supports HEIC, folder browsing, cropping, photo adjustments and annotations. It is built with Rust and Slint. Startup latency is the first engineering priority, with editing resources initialized on demand. The repository remains private while it is prepared for a future open-source release.

## Launch speed

Time from starting the program until the photo is on the screen:

| Viewer | 1.1 MB photo | 12 MB photo | Memory | ZIP |
| --- | ---: | ---: | ---: | ---: |
| **Glint** | **127 ms** | 265 ms | 389 MB | 10.5 MB |
| [QuickView](https://github.com/justnullname/QuickView) 6.59.2.1 | 241 ms | **260 ms** | 283 MB | **4.8 MB** |
| [JPEGView](https://github.com/sylikc/jpegview) 1.3.46 | 151 ms | 344 ms | **121 MB** | 9.0 MB |
| [ImageGlass](https://github.com/d2phap/ImageGlass) 10.1.0.1221 | 440 ms | 453 ms | 508 MB | 46.6 MB |
| [qView](https://github.com/jurplel/qView) 7.1 | 371 ms | 490 ms | 239 MB | 38.0 MB |
| [PicView](https://github.com/Ruben2776/PicView) 5.3.1 | 493 ms | 633 ms | 528 MB | 40.7 MB |
| Windows Photos | 749 ms | 775 ms | 328 MB | Built in |

Glint shows the photo first, and its controls once the graphics driver has loaded. Differences under 20 ms are within the timer's precision, so Glint and QuickView tie on the large photo. These are medians of repeated launches on one computer, for the current source rather than the 1.1.0 release. Memory is for the 12 MB photo. [How this was measured](docs/performance.md#comparison-with-other-viewers)

## Features

- **Browse folders** in File Explorer name order (`IMG_2` before `IMG_10`), newest first or largest first, with previous/next navigation and a floating thumbnail strip that appears when the pointer reaches the bottom edge.
- **Open individual images** by dragging a supported image into the window or passing its path on the command line. JPEG, PNG, WebP, BMP, GIF, TIFF and HEIC/HEIF are supported. Nearby photos in the same folder remain available.
- **Inspect photos** with zoom, pan, fit-to-window and 1:1 view. A zoomed view stays at the same scale and place when you change photos, for comparing details. JPEG EXIF orientation is applied when decoding.
- **Flip through large photos** without waiting: a JPEG that is not decoded yet shows the small preview its camera stored, until the full photo replaces it.
- **Turn a photo** with `R` without changing its file. It stays turned while its folder is open, and copying or editing it keeps the turn.
- **Crop and adjust** with movable crop handles, aspect-ratio presets, rotation, flips, straightening by up to 15°, brightness, contrast, highlights, shadows, saturation, colour temperature, sharpness and one-click automatic tone.
- **Apply one set of adjustments to many photos**: save adjusted copies of the marked photos or the whole folder at once.
- **Annotate** with a pen, marker, highlighter, pencil and eraser, arrows, boxes, circles and numbers that count up, or type right on the photo, with a filled background or an outline. Take colors from a palette, mix or type your own, or pick one from the photo.
- **Cover private details** with mosaic, blur or a solid color, over a box or along a brush, as coarse as you like.
- **Inspect file information** with a format/dimensions/size summary and an on-demand panel for filename, path, modification time and available EXIF camera settings.
- **One surface**: Glint draws its own title bar over the backdrop, with the usual window buttons, dragging, snapping and resizing. Full screen hides it.
- **Stay current**: files added, removed or renamed in the open folder appear without reopening it, and a renamed folder is followed. A USB drive can still be safely removed while its folder is open. Changes wait while the editor is open or a file is being renamed, copied or moved.
- **Pick up where you left off**: the window returns to its last size and position, stored in `%LOCALAPPDATA%\Glint\window.txt`. The sort order and settings are stored beside it in `sort.txt` and `settings.txt`, and marks in the `marks` folder.
- **Organize**: rename a photo, or copy or move it to another folder. Copies and moves get a number when the name is taken, a rename asks for another one, and nothing is replaced.
- **Pick the keepers**: mark photos with `Space` while browsing, over several days if you like, then copy all of them to another folder at once. The originals stay.
- **Compare two photos** side by side with `C`: this one stays on the left while you browse the others on the right. Both zoom and pan together.
- **English and Traditional Chinese**, following Windows unless you choose one in the settings.
- **Slideshow**: full screen, two, four or eight seconds a photo, with the display kept on. It starts over after the last photo.
- **Hand a photo on**: open it with another program, set it as the desktop background or print it, all from the photo menu.
- **Share a smaller copy** from the right-click menu: a JPEG of 1600 or 2560 pixels on the longer side, or full size, without the GPS location unless you keep it. Do the same for all marked photos or the whole folder at once, for example to turn HEIC into JPEG.
- **Save a copy** as PNG or high-quality JPEG, with undo/redo and up to 100 recorded operations. Export requires a new filename and preserves the source file.

<details>
<summary>View the editing tools</summary>

![A square crop with a rule-of-thirds grid, corner handles and aspect-ratio controls](assets/readme/crop.png)

![Tone, color and sharpness controls with automatic tone beside the photo](assets/readme/adjustments.png)

![On-demand file information and camera metadata panel](assets/readme/info.png)

Screenshots are captured from the running application using generated test artwork. They show the Traditional Chinese interface.

</details>

## Portable and installed editions

Packages can be built locally and shared with collaborators while the repository remains private.

| Package | Use |
| --- | --- |
| `Glint-<version>-windows-x64-portable.zip` | Extract the entire ZIP, then run `glint.exe`. Keep the `codecs/heif/` folder beside it. |
| `Glint-<version>-windows-x64-setup.exe` | Install for your Windows user account, then launch from the Start menu. A desktop shortcut is optional. |

Both editions include HEIC support and use the same executable. Close Glint before updating. The installed edition appears in Open with and Default apps without changing your default application. Remove it through Windows Settings → Apps. Builds are currently unsigned. [Packaging, updates and verification](docs/packaging.md)

## Build and run

The current validated environment is Windows 10 x64 with Rust 1.99.1 using the GNU toolchain. A Windows Rust toolchain and its linker/resource tools are required. MSVC builds need Visual Studio C++ Build Tools and a Windows SDK. GNU builds need MinGW-w64, including `windres` and `ar`. Setup details are in [Development](docs/development.md).

```powershell
git clone https://github.com/cheng0810/glint.git
cd glint
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

The private repository currently requires collaborator access. Run the executable without an argument to choose a folder, or pass a single image path.

To create both editions locally, install Inno Setup 7 and run `.\package.cmd`. Outputs and SHA-256 checksums are written to `dist/<version>/`; nothing is uploaded automatically.

When moving or packaging the application, keep the generated `codecs/heif/` directory beside `glint.exe`. It contains the bundled HEIC decoder, corresponding sources and license notices. The decoder loads on the first HEIC/HEIF open. [Decoder packaging and rebuild instructions](native/heif/README.md)

```powershell
.\target\release\glint.exe "C:\Pictures\photo.jpg"
```

## Controls

| Action | Input |
| --- | --- |
| Open a folder | `Ctrl+O` |
| Previous / next photo | `←` / `→`; hold to flip through |
| First / last photo | `Home` / `End` |
| Show / hide photo information | `I` or the information button |
| Turn right / left | `R` / `Shift+R`, or the rotate button for right |
| Sort by name, newest or largest | **Name**, **Newest** or **Largest** at the bottom of the photo menu; kept for next time |
| Open the photo menu | Right-click the photo, or the **⋯** button |
| Share a smaller copy, or resize and convert many photos | `Ctrl+S` |
| Copy the photo | `Ctrl+C` |
| Print | `Ctrl+P` |
| Mark a photo to keep / unmark it | `Space` |
| Copy all marked photos, clear marks | Photo menu |
| Rename the photo | `F2` |
| Copy or move it to a folder | The photo menu |
| Move a photo to the Recycle Bin | `Delete`; the next photo opens |
| Bring back deleted photos | `Ctrl+Z`, newest first, until a folder or image is opened again |
| Show thumbnails | Move the pointer to the bottom edge |
| Full screen | `F11`; `Esc` also leaves it in the viewer |
| Settings | `Ctrl+,`: language, whether the wheel zooms or changes photos (`Ctrl` + wheel then zooms), whether the zoom is kept between photos, slideshow speed |
| Compare side by side | `C` keeps the current photo on the left; `←` / `→` change the right one, `C` again keeps that one instead, `Esc` stops |
| Start / stop the slideshow | `F5`; `Esc`, `Space` or a click also stops it, and `←` / `→` still work |
| Zoom | Slider or mouse wheel for continuous zoom, `+` / `-` for preset steps |
| Choose a percentage | Click the percentage for presets or enter 2–1600% |
| Fit to window | **Fit**, `0` or double-click the canvas in the viewer |
| 1:1 view | `1` or the **100%** preset |
| Pan | Drag an enlarged photo; hold `Space` while cropping or annotating |
| Enter the editor | `Ctrl+E` |
| Apply / cancel a crop | `Enter` / `Esc` |
| Compare with the original | Hold **Hold to compare** or `B`; current crop and rotation are retained |
| Type on the photo | Choose **Text** and click the photo; `Enter` starts a new line, `Esc` or a click elsewhere finishes |
| Change an annotation | Click it, then drag it or its handles, choose another style, or press `Delete`. Click selected text again to change its words |
| Erase annotations | Choose **Eraser**, then click or drag over an annotation to remove all of it |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Save an edited copy | `Ctrl+S` |
| Leave editing | `Esc` (closes the palette or lets go of a selected annotation first), with confirmation for unsaved changes |

Text input fields retain their normal editing shortcuts. In the viewer, `Esc` hides the thumbnail strip. Navigation stops at the first and last file. The logarithmic slider covers 2–1600% and retains the viewed center while dragging. Wheel zoom keeps the detail under the pointer stationary within the available pan bounds. Photos stay centered on each axis that fits the canvas. Dragging is available only along overflowing axes, and stops at the image edges. Zooming out or enlarging the window recenters any axis that fits again.

The information panel includes actions to copy the path and open the file's location. Detailed EXIF is read only while the panel is open or a photo is being edited; thumbnails use a JPEG's embedded preview when it has one. Missing or unreadable metadata is reported without blocking photo viewing.

Adjustment values persist across tools. Use the sliders or enter numbers, reset each control independently, and undo one completed slider gesture at a time.

Switch between **Compose**, **Adjust** and **Annotate** at the top of the editor. All three keep their tools below the photo, with undo and saving in the same place. What the chosen tool can be set to is right above, and **Adjust** shows its seven sliders at once beside the photo. Each annotation tool keeps its own color and size, and resting the pointer on one explains it. **Revert** removes every edit of the photo.

**Apply to others** takes over tones, colors and sharpness, but not crops, turns or annotations. It saves JPEG copies in another folder and leaves the originals as they are.

## Current limits

- Small mosaic tiles and a light blur can leave text or faces recognizable. Check the preview, or use a solid color for what must stay private.
- Turning a photo in the viewer changes only how it is shown. Thumbnails keep the stored direction, and opening a folder or image again forgets the turns. Save an edited copy to keep one.
- Marks are stored on this PC by folder path and file name. Renaming a photo in Glint, or its folder while Glint has it open, keeps the mark. Other renames and moves lose it. A new photo with the name of a marked one counts as marked.
- Resizing or converting many photos needs another folder than theirs. A taken name gets a number, so running it twice makes a second set. Other file actions, sorting, the slideshow and the editor wait until it finishes or is canceled, but browsing goes on.
- Newest first goes by when a file was last modified, not by its EXIF capture time. Under newest or largest, a file that changes after it appears moves to its new place at the next folder change.
- Folder scanning covers the selected directory. GIF and animated WebP play in the viewer, and the editor and thumbnails use their first frame. An animation over 256 MiB of frames shows its first frame only. TIFF displays the first page. HEIC/HEIF support decodes the primary HEVC image to 8-bit RGBA. RAW, HDR gain maps and depth images remain outside the current scope.
- Optional metadata reading has a 64 MiB I/O budget. Basic file information remains available when EXIF is absent or exceeds the budget.
- Edits are kept during the current editing session. Save a PNG/JPEG copy before leaving to preserve the result. Project-file persistence is not implemented.
- Photos with an embedded color profile are shown in sRGB, so colors outside sRGB are clipped and wide-gamut displays gain nothing from them. CMYK and grayscale profiles, profiles that cannot be used, photos tagged as HDR (PQ/HLG), HEIF with unsupported coded values, TIFFs whose profile exceeds about 1/32 of the decoded image and the small EXIF previews used for thumbnails and while a photo loads are shown as stored.
- HEIC support bundles the libheif and libde265 decoders so that it works without Windows extensions. HEVC may be covered by patents in some countries. Glint's license does not grant rights to patents held by parties other than its contributors.
- Export writes the pixels as shown, in sRGB and without an ICC profile. Capture details, camera settings and GPS location carry over from EXIF, so an edited copy reveals the same location as the original. A smaller copy leaves the location out by default, but keeps the capture time and camera details. Maker notes, the embedded preview and XMP do not. A file with EXIF over 64 KiB saved as JPEG, EXIF that cannot be read, or a TIFF or WebP over 64 MiB leaves the copy without it and the status bar says so. PNG export preserves transparency.
- Decoding allows up to 24,000 pixels per side and uses a 384 MiB decoder allocation limit and RGBA buffer limit. Full-image copies and rendering require additional memory.

## Development

```powershell
.\build.cmd test
.\build.cmd fmt-check
.\build.cmd gui-test
```

GUI tests run on an isolated Windows desktop and write to a fresh directory under `.codex/tmp/gui/`. The dedicated test binary preserves the normal application executable. Unit tests exercise image operations, editing history, geometry, opening and thumbnail caching.

Read the [development workflow](docs/development.md), [architecture](docs/architecture.md) and [contribution guide](CONTRIBUTING.md) before changing behavior. The [icon source and export formats](assets/icons/README.md) are included in the repository.

## License and release status

Copyright (C) 2026 cheng0810. Glint is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). Dependencies retain their own licenses. Slint is used under its GPL-3.0-only option, and the vendored Slint backend includes its upstream license files and [patch notes](vendor/i-slint-backend-winit/GLINT-PATCH.md). The repository is currently private, and public release preparation is ongoing.

Security reporting, current findings and a recorded antivirus detection are documented in [Security](SECURITY.md). Packages are unsigned, so Windows or antivirus software may warn about them.

For version tags, release checks and GitHub releases, see the [release workflow](docs/releases.md).
