<img src="assets/icons/app-512.png" width="72" height="72" alt="PhotoViewer icon">

# PhotoViewer

A Windows photo viewer with HEIC support, folder browsing, cropping and editable annotations.

**English** · [繁體中文](README.zh-TW.md)

![PhotoViewer displaying a generated landscape with a single-photo canvas and rounded glass controls](assets/readme/viewer.png)

PhotoViewer is built with Rust and Slint. Startup latency is the first engineering priority, with editing resources initialized on demand. The project is in active development and the repository remains private while it is prepared for a future open-source release.

## Features

- **Browse folders** with filename ordering, previous/next navigation and a floating thumbnail strip that appears when the pointer reaches the bottom edge.
- **Open individual images** by dragging a supported image into the window or passing its path on the command line. JPEG, PNG, WebP, BMP, GIF, TIFF and HEIC/HEIF are supported. Nearby photos in the same folder remain available.
- **Inspect photos** with zoom, pan, fit-to-window and 1:1 view. JPEG EXIF orientation is applied when decoding.
- **Crop and adjust** with movable crop handles, aspect-ratio presets, rotation, flips, brightness, contrast and saturation.
- **Edit annotations** including text, arrows, brush strokes, rectangles and ellipses. Select, move, resize, recolor, duplicate or delete objects during an editing session. Place text directly on the photo and double-click it to edit multiple lines.
- **Inspect file information** with a format/dimensions/size summary and an on-demand panel for filename, path, modification time and available EXIF camera settings.
- **Save a copy** as PNG or JPEG, with undo/redo and up to 100 recorded operations. Export requires a new filename and preserves the source file.

<details>
<summary>View the editing tools</summary>

![A square crop with a rule-of-thirds grid, corner handles and aspect-ratio controls](assets/readme/crop.png)

![Inline multiline text editing with contextual annotation controls](assets/readme/annotations.png)

![On-demand file information and camera metadata panel](assets/readme/info.png)

Screenshots are captured from the running application using generated test artwork. The current interface is in Traditional Chinese.

</details>

## Build and run

The current validated environment is Windows 10 x64 with Rust 1.99.1 using the GNU toolchain. A Windows Rust toolchain and its linker/resource tools are required. MSVC builds need Visual Studio C++ Build Tools and a Windows SDK. GNU builds need MinGW-w64, including `windres` and `ar`. Setup details are in [Development](docs/development.md).

```powershell
git clone https://github.com/cheng0810/photo-viewer.git
cd photo-viewer
.\build.cmd
.\target\release\photo-viewer.exe "C:\Pictures"
```

The private repository currently requires collaborator access. Run the executable without an argument to choose a folder, or pass a single image path.

When moving or packaging the application, keep the generated `codecs/heif/` directory beside `photo-viewer.exe`. It contains the bundled HEIC decoder, corresponding sources and license notices. The decoder loads on the first HEIC/HEIF open. [Decoder packaging and rebuild instructions](native/heif/README.md)

```powershell
.\target\release\photo-viewer.exe "C:\Pictures\photo.jpg"
```

## Controls

| Action | Input |
| --- | --- |
| Open a folder | `Ctrl+O` |
| Previous / next photo | `←` / `→` |
| Show / hide photo information | `I` or the information button |
| Show thumbnails | Move the pointer to the bottom edge |
| Zoom | Slider or mouse wheel for continuous zoom, `+` / `-` for preset steps |
| Choose a percentage | Click the percentage for presets or enter 2–1600% |
| Fit to window | **適合**, `0` or double-click the canvas |
| 1:1 view | `1` or the **100%** preset |
| Pan | Drag the photo, or hold `Space` and drag while editing |
| Enter the editor | `Ctrl+E` |
| Apply / cancel a crop | `Enter` / `Esc` |
| Compare with the original | Hold **按住比較** or `B`; current crop and rotation are retained |
| Undo / redo | `Ctrl+Z` / `Ctrl+Y` |
| Duplicate / delete a selected annotation | `Ctrl+D` / `Delete` |
| Finish inline text | `Ctrl+Enter`, `Esc` or **完成** |
| Save an edited copy | `Ctrl+S` |
| Leave editing | `Esc`, with confirmation for unsaved changes |

Choose the text tool and click the photo to type. `Enter` adds a line in the inline editor. Finish text input before exporting. Finishing an empty text field removes that object, with undo available. The properties panel follows the selected annotation.

Text input fields retain their normal editing shortcuts. In the viewer, `Esc` hides the thumbnail strip. Navigation stops at the first and last file. The logarithmic slider covers 2–1600% and retains the viewed center while dragging. Wheel zoom keeps the detail under the pointer stationary within the available pan bounds. Photos stay centered on each axis that fits the canvas. Dragging is available only along overflowing axes, and stops at the image edges. Zooming out or enlarging the window recenters any axis that fits again.

The information panel includes a copy-path action and shares its space with the editor. Detailed EXIF is read only while the panel is open. Missing or unreadable metadata is reported without blocking photo viewing.

Adjustment values persist across tools. Use the sliders or enter numbers, reset each control independently, and undo one completed slider gesture at a time. Photo adjustments are applied before annotation colors.

The editor tool panel can collapse to expand the canvas. Annotation tools stay above the scrolling properties, and the full-photo reset is under **更多**. The text input panel grows with its content and uses available space above or below the selected object.

Annotation properties include numeric size, stroke width and opacity, custom RGB hex colors with five recent choices, bold text, multiline alignment, white/dark text backgrounds, filled shapes and adjustable arrowheads. Font resources load on demand.

Selected annotations move one image pixel with the arrow keys, or ten with `Shift`. Hold `Shift` while dragging a corner to preserve proportions. Use **前移一層 / 後移一層** to reorder overlapping annotations; crop and rotation coordinates remain intact.

## Current limits

- Folder scanning covers the selected directory. GIF and animated WebP display the first frame, and TIFF displays the first page. HEIC/HEIF support decodes the primary HEVC image to 8-bit RGBA. RAW, animation playback, HDR gain maps and depth images remain outside the current scope.
- Optional metadata reading has a 64 MiB I/O budget. Basic file information remains available when EXIF is absent or exceeds the budget.
- The application UI currently uses Traditional Chinese.
- Annotation objects remain editable during the current session. PNG/JPEG exports flatten them into pixels. Project-file persistence is not implemented. Text rendering is limited to 500 characters per object.
- Export does not retain EXIF or ICC metadata. Color management is not implemented. PNG export preserves transparency.
- Decoding allows up to 24,000 pixels per side and uses a 384 MiB decoder allocation limit. Full-image copies and rendering require additional memory.
- A reported 1–3 second first-launch delay remains under investigation. Repeated background launch measurements do not establish visible-window latency. The method and results are documented in [Performance](docs/performance.md).

## Development

```powershell
.\build.cmd test
.\build.cmd fmt-check
.\build.cmd gui-test
```

GUI tests run on an isolated Windows desktop and write to a fresh directory under `.codex/tmp/gui/`. The dedicated test binary preserves the normal application executable. Unit tests exercise image operations, editing history, geometry, opening and thumbnail caching.

Read the [development workflow](docs/development.md), [architecture](docs/architecture.md) and [contribution guide](CONTRIBUTING.md) before changing behavior. The [icon source and export formats](assets/icons/README.md) are included in the repository.

## License and release status

A project distribution license has not yet been selected. The repository is currently private, and public release preparation is ongoing. Dependencies retain their own licenses. The vendored Slint backend includes its upstream license files and [patch notes](vendor/i-slint-backend-winit/PHOTOVIEWER-PATCH.md). Slint's licensing options must be resolved for the intended distribution before release. [Slint licensing](https://slint.dev/pricing/)
