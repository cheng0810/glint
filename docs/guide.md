# Glint user guide

[繁體中文](guide.zh-TW.md)

Everything Glint can do, in detail. For a quick look, start with the [README](../README.md).

## Controls

| Action | Input |
| --- | --- |
| Open a folder | `Ctrl+O` |
| Previous / next photo | `←` / `→`; hold to flip through. Also a click near the left or right side of the photo area, or the back and forward buttons of the mouse |
| First / last photo | `Home` / `End` |
| Look at 100% for a moment | Hold the left mouse button in the middle of the photo; move to see other parts, let go to return |
| Go to a photo by its number | Click the number at the bottom right or press `Ctrl+G`, type and press `Enter`; `Esc` cancels |
| Show / hide photo information | `I` or the information button |
| Turn right / left | `R` / `Shift+R`, or the rotate button for right |
| Sort by name, date or size | **Sort** in the settings. Choosing the same one again reverses it, and the arrow shows the direction; kept for next time |
| Open the photo menu | Right-click the photo, or the **⋯** button |
| Export a copy, or resize and convert many photos | `Ctrl+S` |
| Copy the photo | `Ctrl+C`; in the editor with the edits so far, including a crop that is still being chosen |
| Print | `Ctrl+P` |
| Select a photo / take it out again | `Space`, or `Ctrl` + click in the thumbnail strip |
| See the selected photos; move, copy, export or delete all of them | The pile at the bottom left, which appears once something is selected |
| Rename the photo | `F2` |
| Copy or move it to a folder | The photo menu |
| Move a photo to the Recycle Bin | `Delete`; the next photo opens |
| Bring back deleted photos | **Undo** in the message, or `Ctrl+Z`, newest first, until a folder or image is opened again |
| Show thumbnails | Move the pointer to the bottom edge, except to the number at the right |
| Full screen | `F11` or the photo menu; `Esc` also leaves it in the viewer. The controls and the pointer fade once the mouse has rested for 1.2 seconds; move it or press `Tab` to bring them back |
| Settings | `Ctrl+,`: language, the order of the photos, whether the wheel zooms or changes photos (`Ctrl` + wheel then zooms), whether the zoom is kept between photos, slideshow speed, clearing the folder history, whether to check for updates, the version. They also open while a photo is edited, but its order cannot change then |
| Buttons, menus and dialogs with the keyboard | `Tab` to move, `Enter` to press; in a menu also the arrow keys |
| Make Glint the default photo app | **Open Windows settings** in the settings of the installed edition, then choose Glint there. The row is gone once JPG and PNG files open with Glint |
| Update Glint | **Update** in the message, or the first entry of the photo menu while a newer version is available |
| Compare side by side | `C` keeps the current photo on the left; `←` / `→` change the right one, `C` again keeps that one instead, `Esc` or **Stop comparing** ends it |
| Start / stop the slideshow | `F5`; `Esc`, `Space` or a click also stops it, and `←` / `→` still work |
| Zoom | Slider or mouse wheel for continuous zoom, `+` / `-` for preset steps |
| Choose a percentage | Click the percentage for presets or enter 2–1600% |
| Fit to window | **Fit**, `0` or double-click the middle of the canvas in the viewer |
| 1:1 view | `1` or the **100%** preset |
| Pan | Drag an enlarged photo; hold `Space` while cropping or annotating |
| Enter the editor | `Ctrl+E`, or start Glint with `glint.exe --edit "photo.jpg"` |
| Apply / cancel a crop | `Enter` / `Esc` |
| Compare with the original | Hold **Hold to compare** or `B`. **Compose** shows the whole original, turned as you were viewing it; **Adjust** and **Annotate** keep the crop, turns, flips and straightening, so only colors and annotations change |
| Type on the photo | Choose **Text** and click the photo; `Enter` starts a new line, `Esc` or a click elsewhere finishes |
| Change an annotation | Click it, then drag it or its handles, choose another style, or press `Delete`. Click selected text again to change its words |
| Edit the words of a text, duplicate or delete an annotation | Right-click it in **Annotate** |
| Copy the photo, undo or redo from a menu | Right-click elsewhere on the photo in the editor |
| Erase annotations | Choose **Eraser**. What its circle touches fades; a click or drag removes all of each of those annotations |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Save an edited copy | `Ctrl+S` |
| Keep a color, remove a kept one | **+** beside **My colors**, which replaces the oldest of eight; right-click the color |
| Leave editing | `Esc` (closes the palette or lets go of a selected annotation first), with confirmation for unsaved changes |

Text input fields retain their normal editing shortcuts. In the viewer, `Esc` hides the thumbnail strip. Navigation stops at the first and last file. The logarithmic slider covers 2–1600% and retains the viewed center while dragging. Wheel zoom keeps the detail under the pointer stationary within the available pan bounds. Photos stay centered on each axis that fits the canvas. Dragging is available only along overflowing axes, and stops at the image edges. Zooming out or enlarging the window recenters any axis that fits again.

The information panel includes actions to copy the path and open the file's location. Detailed EXIF is read only while the panel is open or a photo is being edited; thumbnails use a JPEG's embedded preview when it has one. Missing or unreadable metadata is reported without blocking photo viewing.

Adjustment values persist across tools. Use the sliders or enter numbers, reset each control independently, and undo one completed slider gesture at a time.

Switch between **Compose**, **Adjust** and **Annotate** at the top of the editor. All three keep their tools below the photo, with undo and saving in the same place. What the chosen tool can be set to is right above, and **Adjust** shows its seven sliders at once beside the photo. Each annotation tool keeps its own color and size, and resting the pointer on one explains it. **Revert** removes every edit of the photo.

**Apply to others** takes over tones, colors and sharpness, but not crops, turns or annotations. It saves JPEG copies in another folder and leaves the originals as they are.

## Features

- **Browse folders** in File Explorer name order (`IMG_2` before `IMG_10`), or by date or size, in either direction, with previous/next navigation and a floating thumbnail strip that appears when the pointer reaches the bottom edge.
- **Open individual images** by dragging a supported image into the window or passing its path on the command line. JPEG, PNG, WebP, BMP, GIF, TIFF and HEIC/HEIF are supported. Nearby photos in the same folder remain available.
- **Inspect photos** with zoom, pan, fit-to-window and 1:1 view. A zoomed view stays at the same scale and place when you change photos, for comparing details. JPEG EXIF orientation is applied when decoding.
- **Flip through large photos** without waiting: a JPEG that is not decoded yet shows the small preview its camera stored, until the full photo replaces it.
- **Turn a photo** with `R` without changing its file. It stays turned while its folder is open, and copying or editing it keeps the turn.
- **Crop and adjust** with movable crop handles, aspect-ratio presets, rotation, flips, straightening by up to 15°, brightness, contrast, highlights, shadows, saturation, colour temperature, sharpness and one-click automatic tone.
- **Apply one set of adjustments to many photos**: save adjusted copies of the selected photos or the whole folder at once.
- **Annotate** with a pen, marker, highlighter, pencil and eraser, arrows, boxes, circles and numbers that count up, or type right on the photo, with a filled background or an outline. The pen is solid with fine ends, the marker has a flat, slanted tip and lets the photo show through, and the pencil is thinner and grainy. Mix a color, set its red, green and blue, type its code, take one of the main colors of the photo, or pick any place under a magnifier. Everything but covers can be made see-through, and eight colors of your own are kept.
- **Cover private details** with mosaic, blur or a solid color, over a box or along a brush, as coarse as you like.
- **Inspect file information** with a format/dimensions/size summary and an on-demand panel for filename, path, modification time and available EXIF camera settings.
- **One surface**: Glint draws its own title bar over the backdrop, with the usual window buttons, dragging, snapping and resizing. Full screen hides it.
- **Stay current**: files added, removed or renamed in the open folder appear without reopening it, and a renamed folder is followed. A USB drive can still be safely removed while its folder is open. Changes wait while the editor is open or a file is being renamed, copied or moved.
- **Pick up where you left off**: the window returns to its last size and position, stored in `%LOCALAPPDATA%\Glint\window.txt`. The sort order and settings are stored beside it in `sort.txt` and `settings.txt`, your colors in `colors.txt`, the last folders in `folders.txt`, and what is known about updates in `update.txt`.
- **Recent folders**: without a photo open, the start screen lists the last four folders you opened, also through one of their photos. Point at one and press **✕** to take it off the list, which **Undo** or `Ctrl+Z` takes back. **Folder history** in the settings clears the whole list. The folders and their photos stay where they are, and the list never leaves your computer.
- **Organize**: rename a photo, or copy or move it to another folder. Copies and moves get a number when the name is taken, a rename asks for another one, and nothing is replaced.
- **Select several photos**: press `Space` on each while browsing. They gather on a small pile at the bottom left. Click it to see only those photos, take some out again, or move, copy, export or delete all of them. Deleted ones go to the Recycle Bin, and `Ctrl+Z` brings them back together.
- **Compare two photos** side by side with `C`: this one stays on the left while you browse the others on the right. Both zoom and pan together.
- **Update from within Glint**: once a day, after the photo is shown, Glint asks GitHub for the newest version. It downloads nothing until you choose **Update**, checks the download against the published SHA-256 and installs it when you close Glint, or at once with **Restart now**. A download that did not work says why and offers **Try again**. Once the message is closed, a dot stays on the **More** button, and the first row of the photo menu and of the settings goes on with the update. The portable edition opens the download page instead. Turn off **Check for updates** in the settings and Glint does not go online.
- **English and Traditional Chinese**, following Windows unless you choose one in the settings.
- **Slideshow**: full screen, two, four or eight seconds a photo, with the display kept on. It starts over after the last photo.
- **Hand a photo on**: open it with another program, set it as the desktop background or print it, all from the photo menu.
- **Export a copy** from the right-click menu: a JPEG of 1600 or 2560 pixels on the longer side, or full size, without the GPS location unless you keep it. Do the same for all selected photos or the whole folder at once, for example to turn HEIC into JPEG.
- **Save a copy** as PNG or high-quality JPEG, with undo/redo and up to 100 recorded operations. Export requires a new filename and preserves the source file.

## Current limits

- Small mosaic tiles and a light blur can leave text or faces recognizable. Check the preview, or use a solid color for what must stay private.
- Turning a photo in the viewer changes only how it is shown. Thumbnails keep the stored direction, and opening a folder or image again forgets the turns. Save an edited copy to keep one.
- A selection lasts until another folder is opened or Glint closes. `Delete` in the viewer deletes only the photo on screen, selected or not.
- Resizing or converting many photos needs another folder than theirs. A taken name gets a number, so running it twice makes a second set. Other file actions, sorting, the slideshow and the editor wait until it finishes or is canceled, but browsing goes on.
- The date is when a file was last modified, not its EXIF capture time. Sorted by date or size, a file that changes after it appears moves to its new place at the next folder change.
- Folder scanning covers the selected directory. GIF and animated WebP play in the viewer, and the editor and thumbnails use their first frame. An animation over 256 MiB of frames shows its first frame only. TIFF displays the first page. HEIC/HEIF support decodes the primary HEVC image to 8-bit RGBA. RAW, HDR gain maps and depth images remain outside the current scope.
- Optional metadata reading has a 64 MiB I/O budget. Basic file information remains available when EXIF is absent or exceeds the budget.
- Edits are kept during the current editing session. Save a PNG/JPEG copy before leaving to preserve the result; Glint asks when edits are unsaved. Project-file persistence is not implemented.
- Photos with an embedded color profile are shown in sRGB, so colors outside sRGB are clipped and wide-gamut displays gain nothing from them. CMYK and grayscale profiles, profiles that cannot be used, photos tagged as HDR (PQ/HLG), HEIF with unsupported coded values, TIFFs whose profile exceeds about 1/32 of the decoded image and the small EXIF previews used for thumbnails and while a photo loads are shown as stored.
- HEIC support bundles the libheif and libde265 decoders so that it works without Windows extensions. HEVC may be covered by patents in some countries. Glint's license does not grant rights to patents held by parties other than its contributors.
- Export writes the pixels as shown, in sRGB and without an ICC profile. Capture details, camera settings and GPS location carry over from EXIF, so an edited copy reveals the same location as the original. An exported copy leaves the location out by default, but keeps the capture time and camera details. Maker notes, the embedded preview and XMP do not. A file with EXIF over 64 KiB saved as JPEG, EXIF that cannot be read, or a TIFF or WebP over 64 MiB leaves the copy without it, and Glint says so. PNG export preserves transparency.
- Decoding allows up to 24,000 pixels per side and uses a 384 MiB decoder allocation limit and RGBA buffer limit. Full-image copies and rendering require additional memory.
