# Linux port

Work in progress on the `linux-port` branch. There is no Linux release, and the guides and READMEs describe Windows only.

## Build

On Ubuntu 24.04 with a stable Rust toolchain:

```bash
sudo apt install build-essential pkg-config libfontconfig-dev libxkbcommon-dev libwayland-dev
cargo build --release
./target/release/glint ~/Pictures/photo.jpg
```

Settings are kept in `$XDG_CONFIG_HOME/glint`, or `~/.config/glint`.

## Structure

Modules made of Windows calls have a counterpart of the same name in `src/linux/`, which `src/lib.rs` selects with a `path` attribute. Modules with shared logic choose between the systems inside. `src/linux/x11.rs` is the connection to the X server that Glint opens itself.

## First photo

`src/linux/first_look.rs` does for X11 what `src/first_look.rs` describes for Windows: the processor draws the photo in a plain window while the graphics driver loads. The differences:

- The window is override-redirect, so the desktop neither moves, animates nor lists it. The server repaints it from a background picture.
- It stays for 250 ms after Glint's window has drawn the photo, to cover the desktop's opening animation. Clicks pass through it.
- It lies above every other window, so it gives up after 10 seconds.
- Wayland lets no program choose where its window appears. There is no early window, and neither its position nor its size is remembered.

Measured on 2026-12-29 from starting the process until the photo's pixels were on the screen, as the median of eight launches after one that was left out, with the cases in random order. The machine: Ryzen 9 9950X3D with its integrated graphics, Ubuntu 24.04, GNOME on X11, 1920 × 1080. The photos were generated noise, which decodes slowly for its size.

| Photo | Early window | Without it |
| --- | ---: | ---: |
| 2000 × 1500, 0.9 MB | 37 ms (34–42) | 216 ms (213–235) |
| 6000 × 4000, 7.5 MB | 65 ms (62–71) | 217 ms (209–225) |

These cannot be compared with the Windows numbers in [performance](performance.md), which come from another computer, and no other viewer was measured.

Known defects are in the [review record](reviews/pending.md).

## Missing

These say that Linux cannot do them yet, and leave the photo alone:

- Deleting to the trash and restoring
- Copying to the clipboard
- Drawing text and numbers on a photo
- Open with, desktop picture and printing. Trying the desktop picture leaves a copy of the photo in the settings folder
- HEIC, whose decoder has to be built for Linux

These are silently absent:

- Icons: they come from a Windows font, and most show as empty boxes
- Noticing changes in the open folder
- Keeping the display on during a slideshow
- Looking for new versions, although its switch is still in the settings
- The GUI tests (`self-test` feature), which use Windows calls
