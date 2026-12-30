# Development

Glint targets Windows x64. The current local validation environment is Windows 10 x64 with Rust 1.99.1 and the GNU toolchain. The application uses Slint 1.18.1, winit and FemtoVG/OpenGL.

## Set up a checkout

Install Rust through rustup. For the MSVC target, install Visual Studio Build Tools with the Desktop development with C++ workload and a Windows SDK. For the GNU target, install a matching MinGW-w64 toolchain and make its tools, including `windres` and `ar` for the executable icon, available on PATH. Python 3.9 or newer is needed for background GUI tests and benchmarks. [Rust installation](https://rust-lang.org/tools/install/)

```powershell
git clone https://github.com/cheng0810/glint.git
cd glint
.\build.cmd
.\target\release\glint.exe "C:\Pictures"
```

The dependency versions are recorded in Cargo.lock. The build wrappers use `--locked` and produce release binaries.

Cargo copies the checked-in Windows x64 HEIC runtime, licenses and corresponding source archives into `target/release/codecs/heif/`. Distribute that entire directory beside the executable. Building the Rust application uses the bundled DLLs. Rebuilding those DLLs is a separate optional workflow documented in [the decoder guide](../native/heif/README.md).

The wrappers use the installed Rust toolchain. A portable one in `.tools/rust` is used instead when it exists; that folder is ignored by Git.

## Commands

Run commands from the repository root.

| Command | Result |
| --- | --- |
| `.\build.cmd` | Build `target/release/glint.exe` |
| `.\build.cmd test` | Run the unit tests without opening a window |
| `python -m unittest discover -s tests -p "test_*.py"` | Verify benchmark calculations, paired ordering, output freshness and artifact identity |
| `.\build.cmd check` | Type-check the library and enabled binaries |
| `.\build.cmd fmt-check` | Check formatting of project-owned Rust source |
| `.\build.cmd gui-test` | Build `gui-tests.exe` and run on isolated Windows desktops |
| `.\build.cmd test -Release`, `.\build.cmd gui-test -Release` | The same tests with the settings of a release |
| `.\package.cmd` | Build portable ZIP, per-user installer and checksums under `dist/<version>/` |
| `python package_test.py dist/1.5.0 --iscc "C:\Tools\Inno Setup 7\ISCC.exe"` | Verify packages and background install/update/uninstall using a unique test identity |

The CMD wrapper delegates to `build.ps1`. PowerShell callers can use `./build.ps1 -Task test`. The existing `-Test` switch is also supported. The script restores the caller's PATH and CARGO_HOME when it finishes.

Everyday tests use the `quick` profile, which compiles in parts and keeps what did not change, in `target/quick/`. The release settings are for `build.cmd`, for the tests before a release and for measuring speed. Never ship or time a quick build.

Release builds use full LTO and optimization level 3, with symbols stripped and one codegen unit. `panic = "abort"` removes stack-unwinding support: an unexpected Rust panic terminates the process, including a panic in a worker thread. Normal reported errors still use the existing `Result` paths. Rust unit-test harnesses use unwinding regardless of this setting, so the separate release GUI executable also validates the shipping panic strategy. Size-oriented optimization was evaluated and rejected because it slowed the large-photo launch workload.

The equivalent production build is `cargo build --locked --release --bin glint`, except that `build.cmd` also replaces the paths of the repository and Cargo folders inside the executable with `glint` and `cargo`. The GUI test binary requires `--bin gui-tests --features self-test`. It has a separate output filename, so the GUI test command preserves the production executable.

## Background integration tests

`gui_test.py` runs three parts at the same time: the long general one, and two short ones about marks in the editor and about viewing photos. For each it creates a unique sandbox under `.codex/tmp/gui/` and calls `background_run.py`. The runner creates an isolated Windows desktop, launches the test process there and waits for it without switching the interactive desktop. It checks the process exit code and a fresh PASS result. A timeout fails the command.

The suite exercises navigation, thumbnail boundaries and reuse, drop events, zoom controls, lazy photo information, crop handles and ratios, crop gesture cancellation, preview stability, history, export, source preservation and compact layouts. Editor coverage includes persistent numeric adjustments, per-control reset, original comparison, composition controls, bounded panning while editing, and annotating with pens, shapes, text, mosaic and blur. Format coverage includes JPEG, PNG, WebP, BMP, GIF, TIFF and bundled HEIC/HEIF decoding, with HEIC editing and PNG export. The suite verifies that ordinary browsing and editing leave the HEIC runtime unloaded. It generates fixtures and screenshots and uses the synthetic HEIC fixture described in [fixture provenance](../tests/fixtures/README.md). The artifacts remain in the printed sandbox paths for inspection and are disposable after 14 days.

The tests inject Slint input events and call the shared winit drop handler. Native file dialogs and dragging from Explorer still need manual acceptance. Use a Windows session with working OpenGL support for the background suite.

The same binary takes the README pictures. After `.\build.cmd gui-test`, run `python readme_shots.py`, which needs Pillow. See [README screenshots](../assets/readme/README.md).

The same tests run on Linux, as [its document](linux.md#keeping-it-equal-to-windows) describes. After each merge of `main` into the Linux branch, run both and update the differences listed there.

Avoid starting the integration binary directly on the interactive desktop. Use `build.cmd gui-test` for the complete sequence.

Package setup, usage and verification boundaries are in [Windows packages](packaging.md).

## Performance checks

Use a normal release binary. Compare versions with the same folder, background runner and machine state. The first sample and subsequent warm samples must be reported separately. See the measurement method in [Performance](performance.md).

## Dependency updates

The vendored winit backend contains a small Windows initialization patch. Preserve upstream license files and re-check the patch whenever updating Slint. Its rationale and scope are recorded in [GLINT-PATCH.md](../vendor/i-slint-backend-winit/GLINT-PATCH.md).

The vendored `winit` differs from upstream only in how input methods and dragged files work on X11, see [its notes](../vendor/winit/GLINT-PATCH.md). Slint decides which version is needed.

The vendored `icu_segmenter_data` leaves out word dictionaries that Glint does not need, which makes `glint.exe` 3 MB smaller. Repeat the change when Slint updates that package, as described in [GLINT-PATCH.md](../vendor/icu_segmenter_data/GLINT-PATCH.md).
