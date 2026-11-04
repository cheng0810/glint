# Startup performance

Startup latency is the first performance constraint. The editor worker, full-resolution edit buffers, annotation fonts, detailed EXIF worker and HEIC decoder initialize on demand. Normal launches do not install the measurement callback or write benchmark logs.

## Measure a build

```powershell
.\build.cmd
python benchmark.py target/release/photo-viewer.exe - empty
python benchmark.py target/release/photo-viewer.exe "C:\Pictures" photos
```

The script runs 11 launches through an isolated Windows desktop. It reports the first sample separately and summarizes the following ten samples. Raw samples are saved under `test-output/bench/` with the chosen label. Reusing a label replaces that label's results.

For a paired comparison, preserve the baseline executable and pass it with `--against`:

```powershell
python benchmark.py target/release/photo-viewer.exe - compare --against .codex/tmp/startup-lightweight/baseline.exe
```

Each executable runs 11 times, alternating which build launches first in each pair. Results use `compare` and `compare-against`; both retain their first sample separately. Reports include executable size, SHA-256 and actual launch order. Hashing happens after the launches to avoid warming the executable file cache by reading it first. Do not compile or change the executables during a measurement. Reusing a label clears its previous summary before launching and replaces its raw samples; missing or invalid output fails the run.

Stage durations are calculated within each sample before aggregating: process creation to application entry, UI construction, UI construction to renderer setup, renderer setup to first paint, and first paint. The UI-to-renderer interval includes callback wiring, event-loop/window creation and graphics initialization; it is not a pure GPU measurement. Photo runs also report time from the first window frame to the first photo frame. Timestamps must be finite and nondecreasing.

Time starts at Windows process creation and ends at Slint's first `AfterRendering` event. The report also includes request-to-process-creation time and, for folder launches, the first frame containing the selected photo. Intermediate markers cover application entry, UI creation and renderer initialization.

The machine is not rebooted and OS caches are not flushed. These are repeated-launch measurements. The background desktop excludes presentation on the physical monitor and does not establish the user's click-to-visible-window time. Compare builds within the same measurement session and retain the first sample.

## Open investigation

The owner reported a 1–3 second delay between opening the program and seeing its window. Background measurements have not established the cause or demonstrated that this first-launch issue is resolved.

A small vendored backend patch removes a throwaway WGL context and checks shader support on the real context. See its [implementation notes](../vendor/i-slint-backend-winit/PHOTOVIEWER-PATCH.md). The application's glass effects continue to use FemtoVG.

## Historical local results

A 2026-11-02 comparison used release builds and the same 15-file fixture folder, beginning with a 1400 × 900 generated JPEG. Each build ran 11 times in sequence.

| Build | First sample, window / photo | Repeated median, window / photo |
| --- | --- | --- |
| Before editor changes | 874.974 / 935.615 ms | 232.465 / 293.396 ms |
| Lazy editor and thumbnail fixes | 576.852 / 645.274 ms | 233.463 / 292.626 ms |

The roughly 1 ms difference in repeated window timing did not demonstrate a material change. Results from earlier UI experiments were collected in different sessions and are unsuitable for calculating an improvement percentage. Raw local records use the labels `before-editor-check` and `editor-dock` and are excluded from version control.

## Refactor checkpoint

On 2026-11-03, an empty-window comparison used Windows 10 x64, Rust 1.99.1 GNU and normal release executables. The baseline was built at `3adb88f`, after the document/worker extraction and before the UI, binary-layout and icon changes. The updated executable was built from `a742e6d`. Each build ran 11 times, baseline first, after compilation and GUI tests had finished.

| Build | First sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Before UI/build/icon changes | 771.448 ms | 206.745 ms | 203.952–221.925 ms |
| After UI/build/icon changes | 558.965 ms | 208.369 ms | 204.084–221.020 ms |

Values measure process creation to first rendered frame. The approximately 1.6 ms median difference is within the observed run-to-run variation. The earlier history/worker extraction is already included in the baseline, and this comparison does not isolate every change or establish cold-start performance. Both executables spent over 350 ms before application entry in their first sample. Raw local labels are `refactor-before-empty` and `refactor-after-empty`.

## Zoom, information and format checkpoint

On 2026-11-03, an empty-window comparison used the same Windows 10 x64 and Rust 1.99.1 GNU environment. Baseline `5ce74e2` preceded the zoom slider, information panel, preview-stability fixes and expanded formats. The updated production executable was built from `e51b699`. Each ran 11 times, baseline first, after compilation and GUI verification completed.

| Build | First sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Before this feature round | 568.668 ms | 216.796 ms | 208.554–233.174 ms |
| Slider, information, preview fixes and bundled HEIC | 559.286 ms | 217.017 ms | 210.722–243.443 ms |

These values measure process creation to the first rendered frame. The median difference was approximately 0.22 ms, within the observed run-to-run variation. The isolated GUI suite also verified that JPEG/PNG viewing and editing leave the HEIC runtime unloaded. Raw local labels are `slider-info-before` and `slider-info-after`. The visible-window 1–3 second report remains unresolved.

## Editor workspace and annotation checkpoint

On 2026-11-04, baseline `357881d` and updated production build `c1ffd04` each ran 11 empty-window launches on the same Windows 10 x64 / Rust 1.99.1 GNU environment. Baseline ran first, after all compilation, GUI tests and README preview rendering had finished.

| Build | First sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Before this editor round | 566.003 ms | 193.6525 ms | 192.096–196.837 ms |
| Persistent adjustments, workspace and annotation controls | 545.633 ms | 193.873 ms | 189.243–202.712 ms |

These values measure process creation to the first rendered frame. The approximately 0.22 ms median difference lies within the observed variation; this sample does not demonstrate a material startup change. Editing workers, image buffers and annotation fonts remain on demand. Raw local labels are `editor-round-before` and `editor-round-after`. This is neither a cold-start measurement nor a resolution of the reported visible-window delay.

## Review expectations

Record the executable revision, OS, toolchain, folder contents, first sample, repeated range and median. Measure the normal release executable, keep background verification isolated and avoid claiming cold-start or visible-screen latency from this harness. An initialization change also needs the GUI integration suite to confirm that rendering and interactions still work.
