# Startup performance

Startup latency is the first performance constraint. The editor worker, full-resolution edit buffers and annotation fonts initialize on demand. Normal launches do not install the measurement callback or write benchmark logs.

## Measure a build

```powershell
.\build.cmd
python benchmark.py target/release/photo-viewer.exe - empty
python benchmark.py target/release/photo-viewer.exe "C:\Pictures" photos
```

The script runs 11 launches through an isolated Windows desktop. It reports the first sample separately and summarizes the following ten samples. Raw samples are saved under `test-output/bench/` with the chosen label. Reusing a label replaces that label's results.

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

## Review expectations

Record the executable revision, OS, toolchain, folder contents, first sample, repeated range and median. Measure the normal release executable, keep background verification isolated and avoid claiming cold-start or visible-screen latency from this harness. An initialization change also needs the GUI integration suite to confirm that rendering and interactions still work.
