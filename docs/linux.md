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

Code for Linux is in `src/linux/`, under the name of the module it serves:

- Modules made of Windows calls have a whole counterpart, which `src/lib.rs` selects with a `path` attribute.
- Modules with shared logic take single functions from `crate::linux`, with one `use` at their top.

What is too small or too tied to its surroundings stays in the shared module, marked `target_os = "linux"`: the clock of the benchmark, the name of the window, the wait for a settled window, and what loads the HEIC decoder or refuses to draw text. A new Windows call needs a function of the same name for Linux, which may do nothing or return `shell_actions::unsupported()`.

`src/linux/x11.rs` is the connection to the X server that Glint opens itself.

## First photo

Windows shows the photo in a plain window while the graphics driver loads (`src/first_look.rs`). Linux does without, on purpose: it would tie Linux to every change of the Windows launch, and Wayland lets no program place such a window. Commit `5f993da` has a version for X11.

The numbers in [performance](performance.md) are therefore of Windows alone. On 2026-12-29, before version 1.5.0, a photo took 217 ms from starting the process to its pixels on the screen, on a Ryzen 9 9950X3D with its integrated graphics, Ubuntu 24.04 and GNOME on X11.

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
