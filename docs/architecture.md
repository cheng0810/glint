# Architecture

PhotoViewer is a Windows desktop application using Rust, Slint, winit and FemtoVG. Slint UI files compile into the binary. The native Windows title bar displays the current filename.

## Code map

| Module | Responsibility |
| --- | --- |
| `src/main.rs` | Production process entry point |
| `src/lib.rs` | Application composition, viewer state, bounded decoding and result dispatch |
| `src/opening.rs` | Folder selection, file arguments and shared drag/drop opening pipeline |
| `src/formats.rs` | Shared supported extensions and display names |
| `src/heic.rs` | On-demand native decoder loading and bounded HEIC reads |
| `native/heif/bridge.cpp` | C ABI bridge to the bundled libheif/libde265 decoder |
| `src/thumbnail_cache.rs` | Bounded thumbnail LRU, including failed decodes |
| `src/editor_ui.rs` | Slint callbacks, editor session and pointer gestures |
| `src/editor_document.rs` | Edit operations, drafts, saved checkpoints and undo/redo history |
| `src/editor_geometry.rs` | Crop geometry, annotation bounds, hit testing and coordinate transforms |
| `src/editor_worker.rs` | Lazy image loading, preview rendering and full-resolution export |
| `src/editing.rs` | Pixel operations, annotation compositing, text rendering and file output |
| `src/photo_info.rs` | Basic file facts and a lazy, coalescing EXIF worker |
| `src/zoom.rs` | Discrete zoom stops and custom-percentage validation |
| `src/startup_metrics.rs` | Opt-in launch timestamps |
| `src/self_test.rs` | Feature-gated integration scenarios and generated fixtures |
| `src/bin/gui-tests.rs` | Dedicated integration process entry point |
| `ui/main.slint` | Window, photo canvas, keyboard routing and floating thumbnails |
| `ui/components.slint` | Shared glass surfaces and command buttons |
| `ui/inline-text-editor.slint` | On-demand multiline text input anchored to the selected annotation |
| `ui/info-panel.slint` | Scrollable file/EXIF fields and native copy-path action |
| `ui/zoom-controls.slint` | Compact zoom controls and on-demand percentage popup |
| `ui/editor-panel.slint` | Editor controls and explicit callback/property bindings |

## Viewer pipeline

A path from the command line, folder dialog or drop handler enters the same asynchronous opening pipeline. Each open request has an identity so an older result cannot replace a newer album. Folder scanning uses the shared format registry to select JPEG, PNG, WebP, BMP, GIF, TIFF and HEIC/HEIF files in the current directory and sorts them by filename.

Viewer images, thumbnails and editor sources share the same decoding function. HEIC/HEIF reads load an executable-relative native decoder once, on demand. The bridge decodes the primary HEVC image and applies container transforms before copying straight-alpha RGBA into Rust-owned memory. Other formats use the Rust image crate. Native decoder bounds and packaging are documented in [the decoder guide](../native/heif/README.md).

One viewer worker decodes the selected image before missing nearby thumbnails. New selections replace the pending job. Main-image responses use selection generations, while thumbnail responses use album generations. A completed thumbnail can survive a photo switch within its album, while results from an old album are rejected.

The thumbnail model persists for the lifetime of the window. It displays at most nine entries and retains up to 64 decoded thumbnails in an LRU cache. Selecting an edge entry shifts the visible range to expose more photos. Reopening a folder clears the cache so changed files can be reloaded.

The glass backdrop is a blurred, small derivative generated during background decoding. Rendering reuses that image instead of blurring the full photo on every frame.

## Photo information

The viewer worker reads basic file facts for the selected photo and includes them with the decoded image result. Thumbnail work performs no extra metadata queries. The UI shows format, oriented dimensions and decimal file size after the selected decode completes.

The EXIF worker is created on the first information-panel request. It retains only the latest pending request and sends results through the existing UI event channel. Both the information request ID and photo selection generation must match before a result is displayed. Closing the panel, opening the editor or selecting another image prevents stale details from becoming visible. Reopening the panel reads current file metadata again.

EXIF parsing uses kamadak-exif through a reader with a 64 MiB total-read budget. File modification time is shown in local time with its UTC offset. EXIF capture time retains its source timezone semantics, and an offset is shown only when the file provides one. The path field uses Slint's native read-only text control and copy operation.

## Editor pipeline

Entering the editor creates its worker and loads the full-resolution source and a preview bounded by 1400 × 1400 pixels. Regular and bold annotation fonts each load on first use. Text bounds and alignment share the same font metrics, and a bounded text layer applies opacity once to both glyphs and background. Original comparison reuses a preview-sized image with only the current geometry applied. The worker caches it by geometry and shares it across render responses; the UI uploads it only when that shared image changes. The editor's polling timer runs during editing.

`Document` owns the operation list and history. One persistent adjustment operation precedes annotations; slider release, accepted numeric input or a tool change completes its undo group. Returning to Adjust restores the current values. The controller owns transient gestures and selection. Gesture previews can update operations continuously, then record one history entry at completion. Style edits are grouped until the next action. Inline text editing uses the same operations and history. An empty, unfinished text field still marks the document dirty. Duplicates are inserted beside their source operation and translated through its coordinate transform so subsequent crops and rotations apply to both objects. The saved checkpoint determines whether the document is dirty.

Coordinates are normalized. Geometry helpers map earlier annotations through subsequent crops, rotations and flips, allowing selection and movement after composition changes. Cursor hit testing and pointer behavior use the same geometry.

The worker renders previews and exports from the operation list. Preview requests may supersede older pending renders. Adjustment sliders remain interactive during preview rendering, and generation checks ensure that the latest values win. Loading, geometric transformations awaiting their matching rendered frame, and export lock editing. Ordinary preview work keeps controls visually stable and retains the previous frame. Save requests preserve the final preview in the worker queue before exporting the latest operations. Each annotation composites its opacity once per object. Export replays operations on the full-resolution source and creates a new file. Existing files are rejected, and the source file remains untouched.

Annotation stacking is stored independently of operation chronology. Reordered objects render through one temporary transparent layer at a time, preserving subsequent crop/rotation/flip transforms; the default order retains the direct render path. Hit testing follows the same stacking order. Arrow-key repeats share a history entry until key release.

## Boundaries to preserve

- Keep image decoding and rendering off the UI thread.
- Keep editing workers, full-resolution edit buffers and fonts out of normal viewer startup.
- Keep document/history and geometry logic independent of Slint.
- Preserve generation checks when changing asynchronous work.
- Preserve upstream license notices and the scoped backend patch when updating Slint.
- Use the dedicated test executable and isolated desktop for GUI verification.

Build commands and verification boundaries are in [Development](development.md). Startup measurements and the unresolved first-launch report are in [Performance](performance.md).
