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
    <a href="https://github.com/cheng0810/glint/releases/latest"><img src="assets/readme/download.en.svg" height="48" alt="Download for Windows"></a>
</p>

<p align="center">
    <a href="docs/guide.md">User guide</a> · <a href="https://github.com/cheng0810/glint/releases">What's new</a>
</p>

<p align="center">
    <img src="assets/readme/viewer.en.webp" alt="Glint moving through a folder of landscape photos, with a strip of thumbnails below">
</p>

<table align="center">
    <tr>
        <td align="center" width="33%"><h3>0.13 s</h3>to open a 12 MB JPEG<br><sub><a href="#performance-comparison">Windows Photos: 0.75 s</a></sub></td>
        <td align="center" width="33%"><h3>HEIC</h3>iPhone photos open directly<br><sub>no extra codec to install</sub></td>
        <td align="center" width="33%"><h3>0</h3>ads, accounts or tracking<br><sub>free and open source</sub></td>
    </tr>
</table>

Glint is an open-source photo viewer for Windows, designed for fast startup and smooth browsing, with built-in editing, annotation and privacy masking.

## Features

- **Fast startup:** shows the photo first, then loads the rest of the interface.
- **Smooth browsing:** move through a folder with the arrow keys or thumbnails, including large photos, or go straight to a photo by its number.
- **Format support:** JPEG, PNG, WebP, GIF, BMP, TIFF and HEIC, with no extra codecs to install.
- **Checking sharpness:** hold the middle of a photo to see it at 100%, and let go to return.
- **Editing:** crop, straighten, and adjust light, color and sharpness without changing the original file.
- **Annotation and masking:** pens, arrows and text, plus mosaic, blur or solid color for sensitive details.
- **Comparison and selection:** view two photos side by side, or select several to move, copy, export or delete together.
- **Resizing and conversion:** process one photo or a whole folder, with the GPS location removed by default.
- **Privacy:** no ads, accounts, tracking or photo uploads. Glint goes online only to look for a new version, which can be turned off.
- **Languages:** English and Traditional Chinese.

## Performance comparison

<p align="center">
    <img src="assets/readme/opening.en.webp" alt="The same photo opening in Glint after 0.13 seconds and in Windows Photos after 0.75 seconds, side by side">
    <br>
    <sub>One recorded launch of each program with the same 12 MB JPEG, at real speed.</sub>
</p>

Time from starting the program until the photo is on the screen, as the median of eight launches measured separately from the recording. Lower is better.

| Viewer and version | Small JPEG (1.1 MB) | Large JPEG (12 MB) |
| --- | ---: | ---: |
| **Glint 1.4.0** | **127 ms** | **153 ms** |
| [JPEGView](https://github.com/sylikc/jpegview) 1.3.46 | 158 ms | 343 ms |
| [QuickView](https://github.com/justnullname/QuickView) 6.59.2.1 | 258 ms | 285 ms |
| [qView](https://github.com/jurplel/qView) 7.1 | 389 ms | 492 ms |
| [ImageGlass](https://github.com/d2phap/ImageGlass) 10.1.0.1221 | 449 ms | 459 ms |
| [PicView](https://github.com/Ruben2776/PicView) 5.3.1 | 517 ms | 614 ms |
| Windows Photos 2026.11090.22001.0 | 782 ms | 804 ms |

- **Large JPEG:** Glint first decodes it at about the size of the screen and reads the full photo when you zoom in.
- **Test system:** Ryzen 5 5600X, 32 GB of memory, GeForce RTX 4070, NVMe SSD, Windows 10 22H2, 2560 × 1440 screen at 125% scaling.
- **Test date:** 2026-12-27.

See the [performance document](docs/performance.md#comparison-with-other-viewers) for memory use, file sizes and the test method.

## Screenshots

**Annotation and masking**

![A camper van with a text label, an arrow and a mosaic over its license plate, above the row of pens](assets/readme/annotate.en.webp)

To mask confidential content, use large mosaic tiles or a solid color. Copies saved from the editor keep their GPS location. Exporting a copy removes it by default.

**Light and color adjustment**

![Tea terraces with seven sliders for light, color and sharpness beside the photo](assets/readme/adjust.en.webp)

**Side-by-side comparison**

![A mountain lake at sunrise and at sunset, side by side](assets/readme/compare.en.webp)

**Selecting several photos**

![Six selected photos in a grid, with buttons to move, copy, export or delete all of them](assets/readme/select.en.webp)

## Installation

Requires Windows 10 x64. Download one of these packages from [Releases](https://github.com/cheng0810/glint/releases/latest):

| Package | Usage |
| --- | --- |
| **Installer** `setup.exe` | Run the installer. It does not change your default photo app, which you can set in Windows Settings or from the settings of Glint. |
| **Portable** `portable.zip` | Extract the whole archive, then run `glint.exe`. |

The packages are not code-signed, so Windows may show a warning. This document describes version 1.4.0.

## Keyboard shortcuts

| Key | Action |
| --- | --- |
| `←` `→` | Previous or next photo; hold to keep moving |
| `Ctrl+G` | Go to a photo by its number |
| Mouse wheel | Zoom |
| Hold the middle of the photo | Look at 100% for a moment |
| `F11` | Full screen |
| `R` | Rotate the photo |
| `Space` | Select the photo |
| `C` | Compare side by side |
| `Ctrl+E` | Edit |
| `Ctrl+S` | Export a copy, or save your edit |
| `Delete` | Move to the Recycle Bin; `Ctrl+Z` restores it |

Other functions are in the photo's right-click menu. See the [user guide](docs/guide.md) for all keys, features and limits.

## Building from source

Glint is written in Rust with Slint. After [setting up the development environment](docs/development.md), run:

```powershell
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

See also [Architecture](docs/architecture.md), [Packaging](docs/packaging.md), [Releases](docs/releases.md), [Contributing](CONTRIBUTING.md) and [Security](SECURITY.md).

## License

Copyright (C) 2026 cheng0810. Glint is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). Dependencies keep their own licenses. The photos in the screenshots were [generated with AI](assets/readme/README.md).
