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

Glint opens the photo you double-clicked almost at once, and is just as quick to flip through the rest of its folder. When a photo needs a fix, a note or something covered up, that is built in too.

## What it does

- **Opens fast.** The photo appears first, before the buttons. That is what Glint is built around.
- **Flips through folders.** Use the arrow keys or the thumbnails. Even large photos follow along.
- **Opens common formats.** JPEG, PNG, WebP, GIF, BMP, TIFF and iPhone HEIC, with nothing else to install.
- **Edits.** Crop, straighten, and adjust light and color. Your original is never changed.
- **Annotates and covers.** Pens, arrows and text, plus mosaic or blur for plates, faces and names.
- **Helps you choose.** Compare two photos side by side, mark the keepers and copy them out together.
- **Shares.** Save smaller copies or turn HEIC into JPEG, one photo or a whole folder, without the GPS location.
- **Keeps to itself.** No ads, no account, no tracking, and your photos are never uploaded. Glint is fully open source, so anyone can check.

It speaks English and Traditional Chinese.

## A closer look

**Annotate, and cover what should stay private**

![A camper van with a text label, an arrow and a mosaic over its license plate, above the row of pens](assets/readme/annotate.en.webp)

For anything that must stay private, use large tiles or a solid color. A copy saved from the editor keeps its GPS location; sharing removes it.

**Adjust light and color**

![Tea terraces with seven sliders for light, color and sharpness beside the photo](assets/readme/adjust.en.webp)

**Compare two photos**

![A mountain lake at sunrise and at sunset, side by side](assets/readme/compare.en.webp)

## Get started

Glint runs on Windows 10 x64. Download it from [Releases](https://github.com/cheng0810/glint/releases). This page describes version 1.2.1.

- **Installer:** run the `setup.exe` file. Your default photo app stays as it is; choose Glint under **Open with** or in Windows Settings.
- **Portable:** extract the whole ZIP, then run `glint.exe`.

Glint is not code-signed yet, so Windows may show a warning.

## Handy keys

| Key | What it does |
| --- | --- |
| `←` `→` | Previous or next photo; hold to flip |
| Mouse wheel | Zoom |
| `F11` | Full screen |
| `R` | Turn the photo |
| `Space` | Mark a photo to keep |
| `C` | Compare side by side |
| `Ctrl+E` | Edit |
| `Ctrl+S` | Share a smaller copy, or save your edit |
| `Delete` | Move to the Recycle Bin; `Ctrl+Z` brings it back |

Right-click a photo for most other things. The [user guide](docs/guide.md) lists every key, feature and limit.

## How fast?

Time from starting the program until the photo is on the screen:

| Viewer | Version | Small JPEG (1.1 MB) | Large JPEG (12 MB) |
| --- | --- | ---: | ---: |
| **Glint** | 1.2.0 | **123 ms** | **144 ms** |
| JPEGView | 1.3.46 | 150 ms | 339 ms |
| QuickView | 6.59.2.1 | 249 ms | 264 ms |
| qView | 7.1 | 333 ms | 473 ms |
| ImageGlass | 10.1.0.1221 | 439 ms | 444 ms |
| PicView | 5.3.1 | 481 ms | 610 ms |
| Windows Photos | 2026.11090.22001.0 | 793 ms | 780 ms |

Each time is the median of eight launches. Glint opens a large JPEG at about the size of the screen and reads it in full when you zoom in.

Test computer: Ryzen 5 5600X, 32 GB of memory, GeForce RTX 4070, NVMe SSD, Windows 10 22H2, 2560 × 1440 screen at 125% scaling. Measured on 2026-12-25. [Memory, sizes and how this was measured](docs/performance.md#comparison-with-other-viewers)

## For developers

Glint is written in Rust with Slint. With the [tools set up](docs/development.md), build and run it with:

```powershell
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

See also [Architecture](docs/architecture.md), [Packaging](docs/packaging.md), [Releases](docs/releases.md), [Contributing](CONTRIBUTING.md) and [Security](SECURITY.md).

## License

Copyright (C) 2026 cheng0810. Glint is licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). Dependencies keep their own licenses. The photos in the screenshots were [generated with AI](assets/readme/README.md).
