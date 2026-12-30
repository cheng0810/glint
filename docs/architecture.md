# Architecture

Glint is a Windows desktop application using Rust, Slint, winit and FemtoVG. Slint UI files compile into the binary. The window has no system frame: `ui/title-bar.slint` draws the title bar with the current filename, and Windows still provides its shadow, snapping and window menu.

## Code map

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Production process entry point |
| `src/lib.rs` | Application composition, viewer state and photo selection |
| `src/callbacks.rs` | What the viewer's controls and keys do |
| `src/events.rs` | What to do with the results of background work |
| `src/decode.rs` | Bounded photo and thumbnail decoding into display-ready pixels |
| `src/animation.rs` | Reading GIF and animated WebP frames, and playing them |
| `src/opening.rs` | Folder selection, file arguments and shared drag/drop opening pipeline |
| `src/color.rs` | Embedded-profile conversion to sRGB |
| `src/file_order.rs` | The chosen photo order and File Explorer name-order sort keys |
| `src/folder_watch.rs` | Noticing name changes in and around the open folder, and drive ejection |
| `src/formats.rs` | Shared supported extensions and display names |
| `src/reduced_jpeg.rs` | Ordinary JPEGs at a half, a quarter or an eighth of their size, on several cores |
| `src/crew.rs` | Threads started ahead of their work, for reading reduced JPEGs and drawing the first photo |
| `src/detail.rs` | Loading every pixel of a reduced photo once the view or an action needs them |
| `src/heic.rs` | On-demand native decoder loading and bounded HEIC reads |
| `src/heif_color.rs` | Primary-image color tags from HEIF boxes |
| `native/heif/bridge.cpp` | C ABI bridge to the bundled libheif/libde265 decoder |
| `src/photo_loader.rs` | Selected-photo and prefetch workers, decoded-photo cache and thumbnail workers |
| `src/clipboard.rs` | Copying a photo to the Windows clipboard |
| `src/file_actions.rs` | Renaming, copying and moving files without replacing any |
| `src/filing.rs` | Those actions on the photo on screen |
| `src/marks.rs` | The selected photos: their pile, the view of all of them, and copying, moving or deleting them together |
| `src/compare.rs` | The photo pinned on the left of a side-by-side comparison |
| `src/slideshow.rs` | Full screen and keeping the display on during a slideshow, and hiding the pointer |
| `src/shell_actions.rs` | Windows calls for the program chooser, desktop background and print dialog |
| `src/hand_over.rs` | Those calls for the photo on screen. The print dialog runs in a second, windowless Glint process, so closing Glint does not cut off a print |
| `src/share.rs` | Smaller JPEG copies for sharing |
| `src/batch.rs` | The same for many photos, on up to two low-priority threads that start with the batch and can be stopped |
| `src/reveal.rs` | Opening File Explorer at a photo |
| `src/recycle.rs` | Moving a photo to the Recycle Bin and bringing it back |
| `src/thumbnail_cache.rs` | Bounded thumbnail LRU, including failed decodes |
| `src/editor_ui.rs` | Slint callbacks, editor session and pointer gestures |
| `src/editor_document.rs` | Edit operations, adjustment groups, saved checkpoints and undo/redo history |
| `src/editor_geometry.rs` | Crop bounds, corner hit testing and aspect ratios |
| `src/shape_edit.rs` | Hit testing, moving and resizing of drawn annotations |
| `src/annotate.rs` | Lines, arrows, frames, numbers, text and covers (mosaic, blur, solid), drawn the same way in preview and export |
| `src/editor_worker.rs` | Lazy image loading, preview rendering, and full-resolution export and copying |
| `src/editing.rs` | Pixel adjustments, composition operations and file output |
| `src/exif_copy.rs` | The EXIF block written into edited and shared copies |
| `src/palette.rs` | Main colors of the photo, color codes and the kept colors in `colors.txt` |
| `src/photo_info.rs` | Basic file facts and a lazy, coalescing EXIF worker |
| `src/title_bar.rs` | Window moving, resizing and caption buttons for the drawn title bar |
| `src/window_state.rs` | The window size and position kept between launches, and where settings are stored |
| `src/default_app.rs` | Whether Glint is the default photo app, read when the settings open or the window becomes active with them open, and the page of Windows where that is chosen. Glint never changes it |
| `src/updates.rs` | Looking for a newer version, downloading it when asked, and starting its installer when Glint closes |
| `src/web.rs` | HTTPS downloads and SHA-256 through libraries of Windows, loaded on first use |
| `src/settings.rs` | The settings panel's choices and `settings.txt` |
| `src/recent.rs` | The four folders opened last, for the start screen, in `folders.txt` |
| `src/lang.rs`, `lang/` | Chinese and English texts |
| `src/zoom.rs` | Discrete zoom stops and custom-percentage validation |
| `src/early_photo.rs` | Drawing the first photo with the processor |
| `src/first_look.rs` | The first photo, drawn by the processor until Glint's own window shows it |
| `src/startup_metrics.rs` | Opt-in launch timestamps |
| `src/self_test.rs` | Feature-gated integration scenarios and generated fixtures |
| `src/editing_test.rs` | The same for marks in the editor, in a process of its own |
| `src/viewing_test.rs` | The same for viewing photos |
| `src/bin/gui-tests.rs` | Dedicated integration process entry point |
| `ui/main.slint` | Window, photo canvas, keyboard routing and floating thumbnails |
| `ui/title-bar.slint` | The title bar drawn in place of the system frame, and the window's resize edges |
| `ui/components.slint` | Shared glass surfaces, buttons, choices and the switch |
| `ui/theme.slint` | The colors every control shares, described in [design.md](design.md) |
| `ui/inputs.slint` | The slider and the text field |
| `ui/photo-menu.slint` | The right-click and toolbar photo menu |
| `ui/edit-menu.slint` | The right-click menu of the editor, for a mark or for the photo |
| `ui/dialogs.slint` | Dialogs drawn over the photo, and the settings panel beside it |
| `ui/info-panel.slint` | Scrollable file/EXIF fields and native copy-path action |
| `ui/zoom-controls.slint` | Compact zoom controls and on-demand percentage popup |
| `ui/edit-bar.slint` | The bar below the photo with the tools of every editor tab, and the options above it |
| `ui/edit-kinds.slint` | The names of the editor's actions and tools, shared with Rust |
| `ui/adjust-panel.slint` | The adjustment sliders beside the photo |
| `ui/color-palette.slint` | Mixing, RGB, opacity, color codes and kept colors for annotations |
| `ui/photo-number.slint` | The number of the photo at the bottom right, which can be typed |
| `ui/loupe.slint` | The enlarged pixels around the pointer while a color is picked |
| `ui/tip.slint` | The tip shown for the button under the pointer |
| `ui/update-note.slint` | The message about a newer version, with the progress of its download |
| `ui/toast.slint` | The message that says for a moment what just happened, with undo after a deletion |

## Viewer pipeline

Folders are ordered by Windows locale sort keys with digits compared as numbers. Explorer's own `StrCmpLogicalW` is a comparator whose behavior Windows may change, and an inconsistent comparison can panic Rust's sort, which aborts this build. Keys cannot be inconsistent. On Windows 10 they agreed with `StrCmpLogicalW` on all but 21 of 300,000 random name pairs; the differences inspected involved emoji. Circled digits differ too: Explorer places `①.jpg` before `2.jpg`, and the keys place it after.

A path from the command line, folder dialog or drop handler enters the same asynchronous opening pipeline. Command-line targets start before the window is created, and command-line and dropped targets begin decoding before their album reaches the UI, so decoding overlaps window and renderer initialization. `--edit` before the path enters the editor as soon as that photo is on screen, unless another one was chosen meanwhile; each launch has a process and a window of its own, so it works beside a running Glint. Each open request has an identity so an older result cannot replace a newer album. Once an album is shown, a below-normal-priority thread watches its folder for files being added, removed or renamed, and rescans it once on arming and 300 ms after each burst of changes. The rescan replaces the album only while that album is still shown. The photo on screen keeps its view when it remains; otherwise its neighbor is shown. The same thread watches the parent folder for directory names: a folder renamed in place is followed with the same photos, and one moved elsewhere (including the Recycle Bin) or deleted empties the album. A hidden message-only window receives the drive's removal events, so the watch closes its handles when Windows asks to eject the drive, resumes if the ejection is cancelled, and empties the album once the drive is gone. While the editor is open or a file action runs, only the newest rescan is held and is applied when the editor closes. Folders that Windows cannot watch, such as some network shares, stay as they were opened. Folder scanning uses the shared format registry to select JPEG, PNG, WebP, BMP, GIF, TIFF and HEIC/HEIF files in the current directory and sorts them by File Explorer name order, date or size, each in both directions. Dates and sizes come from the listing itself, and the choice is read from `sort.txt` on the first scan, or when the settings open before one.

Decoded pixels are converted to sRGB when the file embeds an RGB ICC profile or, in HEIC/HEIF, coded color values, so the viewer, its backdrop, thumbnails and the editor share the pixels shown, and exports need no profile. A profile that behaves like sRGB is detected by its effect on sample colors and skips the conversion, and one that cannot be parsed leaves the photo as decoded. Conversion runs before narrowing deep images to 8 bits, on threads at the caller's priority. The TIFF decoder does not read a profile over about 1/32 of the decoded image size. Thumbnails convert after shrinking, and EXIF previews used as thumbnails are not converted. HEIF tags come from the primary image, then from the first tile of a grid for any kind of tag the primary lacks. ICC outranks coded values, except that a PQ or HLG coded value leaves the photo as stored, because HDR needs tone mapping. ICC profiles tagged PQ or HLG are skipped for the same reason. HEIF coded values with no usable meaning for a photo are ignored too.

Viewer images, editor sources and thumbnails without a usable embedded preview share the same decoding function. HEIC/HEIF reads load an executable-relative native decoder once, on demand. The bridge decodes the primary HEVC image and applies container transforms before copying straight-alpha RGBA into Rust-owned memory. Other formats use the Rust image crate, checking dimensions before pixel decoding so the eventual RGBA buffer stays within 384 MiB. HEIC dependency search directories are restricted to the codec directory and Windows System32. Ordinary JPEGs decode straight into the RGBA buffer the viewer shows, through the same zune-jpeg version the image crate uses and with identical pixels. Mirrored, grayscale and CMYK ones, and files that cannot be decoded, take the general path. Native decoder bounds and packaging are documented in [the decoder guide](../native/heif/README.md).

Workers send results through `Events`, which wakes the event loop for each result; an idle viewer runs no polling timer. Pixels become shared buffers on worker threads, so displaying a photo copies nothing on the UI thread.

One worker serves the selected photo. A second, below-normal-priority worker prefetches its neighbors: next, previous and the second photo ahead, following the browsing direction. A selection already being prefetched waits for that decode rather than repeating it. Each neighbor is attempted once per selection. A new selection stops decodes outside its browsing window, and the selection worker's own decode of any other photo, because that worker also delivers photos already decoded. Reading and decoding a JPEG check for this throughout; other formats finish and are then kept or evicted. The cache may use 384 MiB for this window, while photos already passed go once everything together exceeds 128 MiB.

A large JPEG is decoded at a half, a quarter or an eighth of its size, the smallest that still has a pixel for each one the largest monitor can show. `Pixels::size` keeps the size of the photo itself, which is what the UI works with. Most of the time goes into the compressed data, so several threads read it from different places and are joined where they agree; `src/reduced_jpeg.rs` explains how. Progressive, damaged and other unusual files go through the general decoder, whole.

Zooming in beyond the pixels on hand makes the loader decode the photo again, whole, and replace the image without touching the view. While the view stays that close, the photos after it are also decoded whole, neighbors included. Both sides of a comparison do this. Copying, sharing, printing and setting the background read the file again on their own thread if the photo on screen is reduced, and the editor always loads its own source.

A selected photo that is not decoded yet shows its preview meanwhile: for a JPEG of at least 4 megapixels, the one stored in EXIF, under the same checks as for thumbnails. A separate thread reads it, so it also appears while the workers are busy with photos already passed. The viewer still counts as loading, which keeps deleting, copying, turning and editing for the full photo. The preview takes the size of the photo it stands for, so the full pixels replace it without moving anything, and a zoom made meanwhile is kept. A stale or differently colored preview is visible only until then.

The view of all selected photos decodes larger thumbnails only for the photos in sight and as many before and after them. Its workers start when it first opens, and closing it frees the pictures.

A side-by-side comparison pins the image already on screen, so it decodes nothing and holds one more decoded photo than browsing does. The right side stays the selected photo, which every action applies to. Zoom and pan are shared: each side grows from its own fit-to-window size, and a pan is scaled to the size of each and reaches as far as the side that needs more. Changing or turning the right photo keeps that growth, so the left one stays as it is. Browsing passes over the pinned photo, and so does the choice of what follows a deleted one. The comparison ends when that photo is selected or gone, and when the editor, a slideshow or another folder opens.

A held arrow key moves on only once the selected photo or its preview is on screen, so photos without a preview pass as fast as they decode. Separate presses always move.

GIF and animated WebP files are first shown as a still. Once that frame is on screen, a below-normal-priority thread decodes every frame under the decoder's size limits, composited, oriented and converted to sRGB, up to 256 MiB in all; it gives up when another photo is selected, and a damaged or larger animation, or one whose canvas leaves no room for two frames, stays a still. Frames asking for 10 ms or less show for 100 ms, as in browsers. They play on UI-thread timers that stop when another photo is selected or the editor opens, without resetting the view. Only the viewer holds the frames, outside the photo cache, and selecting another photo frees them. Decoded photos stay in a 384 MiB cache keyed by path. Eviction drops photos outside the browsing window first, then the farthest neighbor, and always keeps the selected photo. Before delivery, the file's size and modification time are compared with the values read before decoding, so a file changed on disk is decoded again. A failed decode is reported once and never kept, so selecting the photo again retries it; a failed prefetch is discarded unreported. The previous photo stays visible until the next result or preview arrives, a zoomed view keeps its scale and its place in proportion to the photo when it does, and the loading notice appears only after 200 ms.

Up to three below-normal-priority workers decode missing thumbnails nearest the selection first. Until the selected photo is shown no second one starts, so they do not slow down launching with a photo. They read whole files one at a time, which suits hard disks. HEIC and other formats that cannot stop midway are also decoded one at a time, so they compete with the next photo no more than one decode does. A large JPEG is read reduced like a selected photo, but on one core. All shrink a photo before turning it and converting its colors. Each selection replaces the unfinished list and stops JPEG decodes for thumbnails it no longer needs. Main-image responses use selection generations, while thumbnail responses use album generations. A completed thumbnail can survive a photo switch within its album, while results from an old album are rejected.

The thumbnail model persists for the lifetime of the window. It displays at most nine entries and retains up to 64 decoded thumbnails in an LRU cache. Selecting an edge entry shifts the visible range to expose more photos. Reopening a folder clears the cache so changed files can be reloaded. A folder change keeps the thumbnails of the photos that remain. Deleting a photo keeps the cache and moves later entries up one place, so only photos new to the strip are decoded.

Turning a photo in the viewer sets `quarter-turns`, which rotates the image element while drawing, so no pixels are copied and animations keep playing. The image size the UI holds is the turned one. Turns are kept by file name until another open request replaces the album, and are applied when the photo is delivered. Copying rotates the pixels on its worker thread. In the editor its own worker renders the edits at full size for the clipboard, in turn with previews and saving, and the newest copy of either wins. The editor starts its document with matching rotations as the saved state, and the turned element stays until the first preview that contains them.

Deletions from the open folder are remembered until another open request replaces the album. Photos deleted together come back in one step. Undoing one looks through the `$I` records in the drive's Recycle Bin for the original path and the time of that deletion, moves the matching `$R` file back without replacing anything, and removes the record. A photo that can no longer be found is forgotten; after any other failure it can be tried again.

The glass backdrop is a blurred, small derivative of sampled pixels, generated during background decoding. Rendering reuses that image instead of blurring the full photo on every frame.

## Photo information

The viewer worker reads basic file facts for the selected photo and includes them with the decoded image result. For JPEG files, thumbnail work first looks for the preview stored in EXIF, which reads only the JPEG headers, stops at the frame header and avoids decoding the photo. Cameras store a 4:3 preview whatever the photo's shape, so black bars that fill the difference are cut off first. A preview is refused when it is under 144 pixels on its long edge, differs from the photo's aspect ratio by more than 2%, or cannot be decoded; those files, and every other format, decode the full image. A preview is whatever the file stores, so a same-shaped edit by software that left it stale shows the old preview in the strip only. The UI shows format, oriented dimensions and decimal file size after the selected decode completes.

The EXIF worker is created on the first information-panel request. It retains only the latest pending request and sends results through the existing UI event channel. Both the information request ID and photo selection generation must match before a result is displayed. Closing the panel, opening the editor or selecting another image prevents stale details from becoming visible. Reopening the panel reads current file metadata again.

EXIF parsing uses kamadak-exif through a reader with a 64 MiB total-read budget. File modification time is shown in local time with its UTC offset. EXIF capture time retains its source timezone semantics, and an offset is shown only when the file provides one. The path field uses Slint's native read-only text control and copy operation.

The editor worker reads EXIF right after decoding the source, so an edited copy always gets the block that belongs to its pixels. The block is rewritten, not copied: of the TIFF tags only descriptive ones stay, and orientation, pixel dimensions, subject position, color space, component layout, the unique image ID, interoperability tags, maker notes and the preview are dropped because the copy is a different, upright, sRGB and possibly cropped image. Other Exif and GPS tags stay as they are. The JPEG writer cannot hold a block over one 64 KiB segment, so `save_copy` leaves it out and reports that. A PNG or JPEG whose search for EXIF simply ran out, including past the read budget, counts as having none, so EXIF stored that late or cut off in a PNG goes unreported. A TIFF or WebP past the budget is reported, because TIFF is read whole and WebP keeps EXIF after the image.

Texts are written in Traditional Chinese where they are used. In Rust, `lang::tr` and `say!` take the English next to it. In `.slint` files, `@tr` looks it up in `lang/en/LC_MESSAGES/glint.po`, which is compiled into the program, and a unit test fails when a text has no English. The language is chosen before any text is made: from `settings.txt`, or else Chinese when Windows is in Chinese and English otherwise. Changing it in the settings takes effect at once.

## Updates

Five seconds after launch, and later if Glint is still loading, editing or in full screen, a thread looks for an installer from an earlier session and, once a day, asks `releases/latest` on GitHub where it leads. Nothing of this runs before the photo is shown, and benchmarks skip it. A new version is announced once; afterwards a dot on the photo menu button and the first entry of that menu remain. What is known is kept in `update.txt`, and the installer in the `update` folder beside it.

The installer cannot replace files in use, so it starts as the last step of closing Glint. With another Glint window open it waits for the last one to close, or for a later session. With the setting off nothing is installed. A version whose installer was started but which is still not running is offered again, not installed by itself. **Restart now** passes the photo as `/RELAUNCH`, which the installer opens afterwards. The portable edition, recognized by the missing uninstaller, only opens the release page.

## Editor pipeline

Entering the editor creates its worker and loads the full-resolution source and a preview bounded by 1400 × 1400 pixels. On **Adjust** and **Annotate**, original comparison reuses a preview-sized image with only the current geometry applied. The worker caches it by geometry and shares it across render responses; the UI uploads it only when that shared image changes. On **Compose**, a crop, turn, flip or straightening is compared with the first preview as the editor opened it, fitted to the canvas in place of the edited photo. The editor's polling timer runs during editing.

Straightening turns the picture and crops it to the largest upright rectangle of the same proportions. While it is the last composition step its slider changes that step; after another step it starts over from zero. A drag is one undo step, like the other sliders. It does not lock editing while its frame renders, as that would switch the slider off mid-drag. The level lines show for as long as that change is unfinished. Annotations are edits like any other: their positions and sizes are fractions of the picture as it was when they were drawn, so later turns and crops carry them along. Windows draws the text, which covers every script it has fonts for. The outline shown while dragging stays until a preview contains the shape. The size of mosaic tiles and the spread of a blur are chosen by the user as fractions of the picture, and only the covered part is read for them. A brush stroke is stored as its path and width, and masks the same covers. The grains of a pencil line are computed from places in the picture, so they do not depend on its resolution. Adjustments always apply before annotations, so they do not change their colors.

Shadows, highlights and sharpness belong to the same adjustment as brightness. The tone curves keep black, white and the order of all tones, and act on each color by itself, so strong colors keep their detail. Sharpening works at a radius that grows with the photo, so the preview, at most 1400 pixels long, shows what the copy will look like at the same size. It smooths one channel in whole rows, which keeps a 45-megapixel photo at about a second. Applying the adjustment to other photos reuses the batch export with that one operation, and saves at the editor's JPEG quality.

Text is typed in a field over the photo. It becomes one operation when the typing ends, which every other action does first. Changing drawn text hides it in the preview meanwhile and restores it before recording the step, so an unchanged text leaves no history.

In the Annotate tab a click selects the topmost annotation and a drag draws a new one, so shapes can start on top of others. Dragging the selected one, or a grip, changes its operation in place as one undo step. The preview itself follows the drag: the next frame is requested once the last one arrives, so none is skipped. Pointer positions are traced back through later turns, flips, crops and straightening to the picture the annotation was drawn on. These never scale, so grips keep their size on screen. The eraser removes every annotation it passes over, each as its own undo step.

Dragging in the palette recolors the selected annotation as one undo step. Picking a color from the photo reads the preview, which includes the adjustments and earlier annotations. Its main colors come from about 16,000 pixels of the photo before annotations and adjustments, grouped by similarity when the palette opens, which is also when `colors.txt` is read. It is read again before a kept color is added or removed, because another window may have changed it. Lines of the pen and the marker are the area their tip passes over, which the live preview and the export build with the same code. A see-through shape is drawn opaque and then faded as a whole, so its overlapping parts do not show; covers stay opaque.

All buttons share one tip above the window's content. It appears after the pointer rested for a moment and goes away by itself, since a button that disappears cannot take its tip back.

`Document` owns the operation list and history. One persistent adjustment operation precedes composition operations; slider release, accepted numeric input or a tab change completes its undo group. Returning to Adjust restores the current values. The saved checkpoint determines whether the document is dirty. The controller owns transient crop gestures; canceling a gesture restores its starting bounds, and applying a crop records one history entry.

Crop coordinates are normalized. Geometry helpers constrain crop bounds to the image and enforce the selected aspect ratio. Cursor and pointer hit testing use the same corner order and screen-space tolerance. Outside crop mode and the Annotate tab, dragging pans enlarged photos within their bounds; holding Space also permits panning there. Only the left button crops or draws.

The worker renders previews and exports from the operation list. Preview requests may supersede older pending renders. Adjustment sliders remain interactive during preview rendering, and generation checks ensure that the latest values win. Loading, geometric transformations awaiting their matching rendered frame, and export lock editing. Ordinary preview work keeps controls visually stable and retains the previous frame. Save requests preserve the final preview in the worker queue before exporting the latest operations. Export replays operations on the full-resolution source and creates a new file. Existing files are rejected, and the source file remains untouched.

## Boundaries to preserve

- Keep image decoding and rendering off the UI thread.
- Keep editing workers, full-resolution edit buffers out of normal viewer startup.
- Keep document/history and geometry logic independent of Slint.
- Preserve generation checks when changing asynchronous work.
- Preserve upstream license notices and the scoped backend patch when updating Slint.
- Use the dedicated test executable and isolated desktop for GUI verification.

Build commands and verification boundaries are in [Development](development.md). Startup measurements are in [Performance](performance.md).
