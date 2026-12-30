# Linux port

A beta for Ubuntu 24.04 on x86-64, with GNOME on Wayland or X11. Windows comes first: its releases do not wait for Linux, and what Linux lacks is hidden rather than promised. Nothing has been released yet, and the guides and READMEs describe Windows only.

## Build

On Ubuntu 24.04 with a stable Rust toolchain:

```bash
sudo apt install build-essential cmake pkg-config libfontconfig-dev libxkbcommon-dev libwayland-dev
cargo build --release
./target/release/glint ~/Pictures/photo.jpg
```

`packaging/linux/package.sh` builds the package in `dist/`. `.github/workflows/linux.yml` would run the unit tests and that script for every push, but GitHub Actions is off in this repository, so run both by hand: `cargo test --lib`, then the script.

Settings are kept in `$XDG_CONFIG_HOME/glint`, or `~/.config/glint`.

## Structure

Code for Linux is in `src/linux/`, under the name of the module it serves:

- Modules made of Windows calls have a whole counterpart, which `src/lib.rs` selects with a `path` attribute.
- Modules with shared logic take single functions from `crate::linux`, with one `use` at their top.

What is too small or too tied to its surroundings stays in the shared module, marked `target_os = "linux"`: the clock of the benchmark, the name of the window, the wait for a settled window, and what loads the HEIC decoder or refuses to draw text. A new Windows call needs a function of the same name for Linux, which may do nothing or return `shell_actions::unsupported()`.

`Platform.windows` in `ui/theme.slint` hides what only Windows can do. The icons are in `assets/linux/glint-icons.ttf`, registered under the name of the Windows font. A test fails when `ui/` uses an icon the font lacks; add it to `assets/linux/icons.py` then.

`src/linux/x11.rs` is the connection to the X server that Glint opens itself.

## First photo

Windows shows the photo in a plain window while the graphics driver loads (`src/first_look.rs`). Linux does without, on purpose: it would tie Linux to every change of the Windows launch, and Wayland lets no program place such a window. Commit `5f993da` has a version for X11.

The numbers in [performance](performance.md) are therefore of Windows alone. On 2026-12-29, before version 1.5.0, a photo took 217 ms from starting the process to its pixels on the screen, on a Ryzen 9 9950X3D with its integrated graphics, Ubuntu 24.04 and GNOME on X11.

Known defects are in the [review record](reviews/pending.md).

## Differences

- Photos go to the trash of the desktop. A drive without a usable trash refuses, and the photo stays.
- The HEIC decoder is part of the program. `native/heif/build-linux.sh` builds it from the bundled sources, the first time Cargo builds Glint.
- The clipboard loses a copied photo when Glint closes, unless the desktop keeps it.
- Wayland places the window itself, so only its size is remembered.

## Missing

Hidden:

- Text and numbers on a photo
- Open with, desktop picture and printing
- Looking for new versions

Not hidden:

- Changes in the open folder are not noticed
- The display may turn off during a slideshow
- The GUI tests (`self-test` feature) use Windows calls
