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

## Keeping it equal to Windows

The GUI tests of Windows run on Linux too, and show that both do the same:

```bash
sudo apt install xvfb gnome-shell dbus libglib2.0-bin x11-xserver-utils
cargo build --release --features self-test --bin gui-tests
python3 gui_test.py
```

`background_run_linux.py` gives each part a GNOME session of its own on an X server without a screen, so nothing appears on the desktop. The three parts run one after another and take about five minutes, because everything is drawn without a graphics card. If the long one stops at stage 199, too few folder watches were left (see [differences](#differences)): close some programs and run it again.

After each merge of `main`:

1. Run `cargo test --lib` and the GUI tests here, and `build.cmd gui-test` on Windows.
2. Bring the lists of [differences](#differences) and [what is missing](#missing) up to date.

## Settings

Settings are kept in `$XDG_CONFIG_HOME/glint`, or `~/.config/glint`.

## Structure

Code for Linux is in `src/linux/`, under the name of the module it serves:

- Modules made of Windows calls have a whole counterpart, which `src/lib.rs` selects with a `path` attribute.
- Modules with shared logic take single functions from `crate::linux`, with one `use` at their top.

What is too small or too tied to its surroundings stays in the shared module, marked `target_os = "linux"`: the clock of the benchmark, the name of the window, the wait for a settled window, and what loads the HEIC decoder or draws text. A new Windows call needs a function of the same name for Linux, which may do nothing or return `shell_actions::unsupported()`.

`Platform.windows` in `ui/theme.slint` hides what only Windows can do. Latin is written in Inter, which is a part of the program (`src/linux/fonts.rs`). `assets/linux/inter.py` made its files, with digits of one width and without the arrows that Inter makes of `->`. The icons are in `assets/linux/glint-icons.ttf`, registered under the name of the Windows font. A test fails when `ui/` uses an icon the font lacks; add it to `assets/linux/icons.py` then.

`src/linux/x11.rs` is the connection to the X server that Glint opens itself.

## First photo

Loading the graphics driver takes most of a launch. Windows covers that with a second, plain window (`src/first_look.rs`), which needs a position that Wayland gives to no program. Linux has one window instead (`src/linux/first_look.rs`), the same way on X11 and Wayland:

1. The window is created before the driver is loaded. The vendored `i-slint-backend-winit` has a small addition for this, `early_window`.
2. A thread draws the photo into it with the processor and `softbuffer`. The drawing itself is shared with Windows (`src/early_photo.rs`).
3. What the driver draws stays back until it shows the photo too, or why it cannot be read, but for one second at most.

GNOME fades a new window in, which hides the photo for about 60 ms more. It does so only for some kinds of windows, so on X11 Glint's is a utility window until 100 ms after it opens. Then it becomes a normal one, which the Dock shows, and asks for the keyboard unless another window got it meanwhile. Wayland has no such choice, and other desktops are left alone.

If an X11 driver has no configuration for that window, another one replaces it, and the photo may flash once.

Like on Windows, this needs a photo to open and the settings of an earlier launch.

Measured 2026-12-30 on GNOME 46 with X11, a 1920 × 1080 screen at 60 Hz and a window of 1200 × 800, from starting the program until the photo is on the screen. Medians in ms of eight launches; the first row was measured in another run:

| | 2000 × 1500 JPEG | 6000 × 4000 JPEG |
| --- | ---: | ---: |
| Without the early photo | 171 | 174 |
| With it, faded in | 117 | 118 |
| With it, at once | 87 | 87 |

The numbers in [performance](performance.md) are of Windows alone.

Known defects are in the [review record](reviews/pending.md).

## Differences

All of these are meant to stay. What Windows does and Linux does not yet is under [Missing](#missing).

- Photos go to the trash of the desktop. A drive without a usable trash refuses, and the photo stays.
- Text on a photo is drawn with the libraries the user interface uses (`src/linux/text.rs`), in Noto Sans CJK TC or else the sans-serif font of the system, so it looks the same as while typing. Windows draws it in Microsoft JhengHei UI.
- "Open with", the desktop picture and printing go through the dialogs of the desktop (`src/linux/portal.rs`), which needs `xdg-desktop-portal`. The desktop shows the picture before it sets it. For printing, it asks for the printer and the paper, and Glint then sends one page as PDF (`src/linux/print.rs`).
- The HEIC decoder is part of the program. `native/heif/build-linux.sh` builds it from the bundled sources, the first time Cargo builds Glint.
- The clipboard loses a copied photo when Glint closes, unless the desktop keeps it.
- Wayland places the window itself, so only its size is remembered.
- Glint does not offer to become the program for photos. Its installer adds it to "Open with", and the settings of the desktop choose.
- Ubuntu lets all programs of a user watch 128 things together. When none is left, Glint looks at the open folder every two seconds instead, and does not follow it when it is renamed.
- What another computer changes in a network folder is not noticed.
- The display stays on during a slideshow where the desktop offers `org.freedesktop.ScreenSaver`, as GNOME does.

## Missing

Hidden:

- Looking for new versions, until Glint for Linux is released
