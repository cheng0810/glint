# Application icon

`app.svg` is the editable source for the original PhotoViewer icon. The whole rounded tile is a sunrise over a dark hill, with no frame, echoing the immersive single-photo view. All runtime assets are checked in.

| File | Purpose |
| --- | --- |
| `app.svg` | Source artwork in a 256-unit viewBox |
| `app-64.png` | Embedded Slint window and taskbar icon |
| `app-512.png` | Documentation and high-resolution preview |
| `app.ico` | Windows executable resource |

The ICO contains 16, 20, 24, 32, 40, 48, 64, 128 and 256 pixel variants with transparency. After changing the SVG, export both PNG sizes with an SVG renderer and regenerate all ICO variants. Inspect the result at 16, 32, 64 and 256 pixels on light and dark backgrounds.

The current artwork was rendered from the SVG at 1024 pixels with headless Microsoft Edge. Pillow downscaled it and packaged the multiresolution ICO. These tools are only needed when regenerating artwork. Cargo builds use the committed PNG and ICO files.

`build.rs` embeds the ICO and executable metadata at build time through winresource. The MSVC toolchain needs the Windows SDK resource compiler. GNU builds need MinGW-w64 `windres` and `ar` on PATH. The window icon is compiled into the Slint UI, so startup does not look up an external icon file. [winresource documentation](https://docs.rs/winresource/0.1.34/winresource/)
