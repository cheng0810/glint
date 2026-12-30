# Startup performance

Startup latency is the first performance constraint. The editor worker, full-resolution edit buffers, detailed EXIF worker and HEIC decoder initialize on demand. Normal launches do not install the measurement callback or write benchmark logs.

## Measure a build

```powershell
.\build.cmd
python benchmark.py target/release/glint.exe - empty
python benchmark.py target/release/glint.exe "C:\Pictures" photos
```

The script runs 11 launches through an isolated Windows desktop. It reports the first sample separately and summarizes the following ten samples. Raw samples are saved under `test-output/bench/` with the chosen label. Reusing a label replaces that label's results.

For a paired comparison, preserve the baseline executable and pass it with `--against`:

```powershell
python benchmark.py target/release/glint.exe - compare --against C:\path\to\baseline.exe
```

Add `--navigate STEPS:DWELL_MS` to a photo workload to measure browsing after the first photo. The application advances STEPS photos, pausing DWELL_MS after each rendered result, and reports the median, maximum and total time from the request to the rendered photo, and the median until the photo or its preview is visible. At least STEPS photos must follow the opened photo; otherwise the run fails without a report. `--hold STEPS` instead repeats the right arrow key every 33 ms, as a held key does, and reports how many photos reached the screen, the average time for each and the longest wait between two.

```powershell
python benchmark.py target/release/glint.exe "C:\Pictures" browse --navigate 10:600
```

Add `--thumbnails` to a photo workload to keep the launch running until every visible thumbnail has loaded and report `thumbnails_ready_ms`. All visible files must decode successfully.

Each executable runs 11 times, alternating which build launches first in each pair. Results use `compare` and `compare-against`; both retain their first sample separately. Reports include executable size, SHA-256 and actual launch order. Hashing happens after the launches to avoid warming the executable file cache by reading it first. Do not compile or change the executables during a measurement. Reusing a label clears its previous summary before launching and replaces its raw samples; missing or invalid output fails the run.

Stage durations are calculated within each sample before aggregating: process creation to application entry, UI construction, UI construction to renderer setup, renderer setup to first paint, and first paint. The UI-to-renderer interval includes callback wiring, event-loop/window creation and graphics initialization; it is not a pure GPU measurement. Photo runs also report time from the first window frame to the first photo frame. Timestamps must be finite and nondecreasing.

Time starts at Windows process creation and ends at Slint's first `AfterRendering` event. The report also includes request-to-process-creation time and, for folder launches, the first frame containing the selected photo. Intermediate markers cover application entry, UI creation and renderer initialization.

The machine is not rebooted and OS caches are not flushed. These are repeated-launch measurements. The background desktop excludes presentation on the physical monitor and does not establish the user's click-to-visible-window time. Compare builds within the same measurement session and retain the first sample.

## Renderer setup

A small vendored backend patch removes a throwaway WGL context and checks shader support on the real context. See its [implementation notes](../vendor/i-slint-backend-winit/GLINT-PATCH.md). The application's glass effects continue to use FemtoVG.

## The first photo

Loading the graphics driver takes most of a launch, however the photo is drawn. `src/first_look.rs` therefore draws the first photo with the processor, in a plain window that lies exactly where Glint's window will be. It goes away once Glint's window has drawn the photo with its controls, or the reason a photo cannot be read. Both come from the same decoded pixels, so the photo is not decoded twice.

When a file is named on the command line, its pixels can reach the plain window before the UI has processed the folder listing. This matters in large folders, where the listing can arrive while the UI thread is setting up graphics. The worker checks the file's size and modification time again before sending those pixels. Choosing another file ends the early window. So does a folder that is still being listed a second after Glint's window has opened, because that window can be used meanwhile. A maximized window ends it after three seconds in any case. When opening a folder, Glint still waits for the selection.

For a reduced view, the processor reuses the same source columns across rows and the same source rows across columns. Fully covered, opaque pixels use integer color sums. Transparent samples and rounded edges still blend with the glass behind the photo.

While Windows loads the graphics driver, which takes about 0.1 seconds, a new thread does not begin to run. The threads that read a reduced JPEG and draw the plain window are therefore started before their work is there, and a thread that is late is not waited for (`src/crew.rs`). The memory for the reduced photo is prepared in the same way, while the compressed data is being decoded.

Measured 2026-12-30 on the background desktop with 12 repeated paired launches at 1600 × 1000, on the computer described below. Medians in ms until the photo is in the plain window. Before (`409eae4`), threads were started when their work was there, the memory was prepared after the decoding and the backdrop was blurred at 192 × 128 instead of 96 × 64. The two smaller photos are not reduced, so they gain from the drawing and the backdrop alone. For the last row, the file was dropped from the system cache before each launch:

| Photo | Before | After |
| --- | ---: | ---: |
| 1200 × 800, 0.3 MB | 35 | 32 |
| 3000 × 2000, 2 MB | 71 | 56 |
| 4000 × 3000, 3.5 MB | 81 | 41 |
| 6000 × 4000, 14 MB | 103 | 69 |
| 6000 × 4000, not in the system cache | 122 | 79 |

All but one of the pairs were faster. The time until Glint's own window opens did not change.

That window stays for as long as the driver takes, which on a busy computer can be many seconds. It is not on the taskbar: a second button there makes Glint's flash when its window takes over. After three of them other windows can be put in front of it. It returns to the front just before Glint's window opens, unless another program has come into use since.

The plain window needs the position saved when Glint was last closed, so the very first launch does without it. A photo that finishes decoding after Glint's window has drawn its first frame does not use it either. A window that opens maximized without that photo in front stays hidden until it has drawn a frame at full size, so that it is not seen growing. That usually takes a few frames. Three seconds after it was maximized it shows in any case. `benchmark.py` runs without saved settings and measures only Glint's own window, not this earlier moment.

`Layout` and `background` in that file repeat what `ui/main.slint` lays out. The GUI test compares the two pictures, so change both together.

The vendored backend opens the window without Windows' fade-in animation. Glint turns animations back on half a second later.

## Comparison with other viewers

Time from starting the program until the photo is on the screen, with the memory used for the 12 MB photo:

| Viewer | Version | 1.1 MB photo | 12 MB photo | Memory | ZIP |
| --- | --- | ---: | ---: | ---: | ---: |
| **Glint** | 1.5.0 | **103 ms** | **110 ms** | 216 MB | 10.9 MB |
| [QuickView](https://github.com/justnullname/QuickView) | 6.59.2.1 | 270 ms | 290 ms | 271 MB | **4.8 MB** |
| [JPEGView](https://github.com/sylikc/jpegview) | 1.3.46 | 152 ms | 352 ms | **115 MB** | 9.0 MB |
| [ImageGlass](https://github.com/d2phap/ImageGlass) | 10.1.0.1221 | 475 ms | 479 ms | 484 MB | 46.6 MB |
| [qView](https://github.com/jurplel/qView) | 7.1 | 398 ms | 505 ms | 228 MB | 38.0 MB |
| [PicView](https://github.com/Ruben2776/PicView) | 5.3.1 | 539 ms | 641 ms | 503 MB | 40.7 MB |
| Windows Photos | 2026.11090.22001.0 | 784 ms | 797 ms | 314 MB | Built in |

Glint was the fastest with both photos. JPEGView used the least memory and QuickView has the smallest ZIP. Differences under 20 ms are within the precision of the timing.

The README shows the launch times from this table. It was measured on 2026-12-30 with a release build that has the application code of 1.5.0. Glint first shows a large JPEG [reduced to about the size of the screen](#reduced-jpeg-checkpoint) and reads it in full when you zoom in; what the other viewers do was not examined for this table. The other viewers are popular open-source projects by GitHub stars that offer a portable Windows ZIP, the newer QuickView, and Windows Photos. The list is not complete: nomacs, qimgv and voidImageViewer have similar numbers of stars and were not measured.

Test computer:

| Part | Used |
| --- | --- |
| Processor | AMD Ryzen 5 5600X, 6 cores |
| Memory | 32 GB DDR4-3200 |
| Graphics | NVIDIA GeForce RTX 4070, driver 591.86 |
| Drive | Kingston A2000 1 TB NVMe SSD, holding the viewers and the photos |
| System | Windows 10 Home 22H2, build 19045.6466, High performance power plan |
| Screen | 2560 × 1440 at 125% scaling, with a second screen connected |

How it was measured:

- **Photos:** two generated JPEGs in four plain colors, 3000 × 2000 (1.1 MB) and 6000 × 4000 (12 MB).
- **Timing:** a script starts the program and reads the real screen about every 15 to 30 ms until all four colors are visible. This includes everything up to the picture on the desktop, whether it is a preview or the full photo.
- **Launches:** nine per viewer and photo, with the viewers in random order and the large photo before the small one. The first is left out and the table shows the median of the rest. Files were already in Windows' cache.
- **Settings:** each viewer keeps its defaults. ImageGlass gets an argument that skips its first-run setup, and Glint had been opened before, so it knew where its window goes.
- **Windows Photos** has no executable to start directly. It is opened through its `ms-photos:` link, and closed completely between launches.
- **Memory** is the working set of all the program's processes one second after the photo appears.
- **Sizes** are in millions of bytes, for memory and ZIP files. JPEGView's ZIP contains both a 32-bit and a 64-bit edition.

No launch failed. For Glint the eight counted launches took 85 to 111 ms with the small photo and 97 to 118 ms with the large one. The installed Glint 1.4.0, launched in the same rounds, took 113 and 156 ms. On 2026-12-27 the same measurement gave Glint 1.4.0 127 and 153 ms and Glint 1.3.0 126 and 153 ms, Glint 1.2.0 123 and 144 ms on 2026-12-25, and a build from before large JPEGs were read reduced 127 and 265 ms and 389 MB.

Only opening a photo was compared, not changing to the next one or a first launch after Windows starts.

## Historical local results

A 2026-11-02 comparison used release builds and the same 15-file fixture folder, beginning with a 1400 × 900 generated JPEG. Each build ran 11 times in sequence.

| Build | First sample, window / photo | Repeated median, window / photo |
| --- | --- | --- |
| Before editor changes | 874.974 / 935.615 ms | 232.465 / 293.396 ms |
| Lazy editor and thumbnail fixes | 576.852 / 645.274 ms | 233.463 / 292.626 ms |

The roughly 1 ms difference in repeated window timing did not demonstrate a material change. Results from earlier UI experiments were collected in different sessions and are unsuitable for calculating an improvement percentage.

## Refactor checkpoint

On 2026-11-03, an empty-window comparison used Windows 10 x64, Rust 1.99.1 GNU and normal release executables. The baseline was built at `5c5f1c6`, after the document/worker extraction and before the UI, binary-layout and icon changes. The updated executable was built from `948e239`. Each build ran 11 times, baseline first, after compilation and GUI tests had finished.

| Build | First sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Before UI/build/icon changes | 771.448 ms | 206.745 ms | 203.952–221.925 ms |
| After UI/build/icon changes | 558.965 ms | 208.369 ms | 204.084–221.020 ms |

Values measure process creation to first rendered frame. The approximately 1.6 ms median difference is within the observed run-to-run variation. The earlier history/worker extraction is already included in the baseline, and this comparison does not isolate every change or establish cold-start performance. Both executables spent over 350 ms before application entry in their first sample.

## Zoom, information and format checkpoint

On 2026-11-03, an empty-window comparison used the same Windows 10 x64 and Rust 1.99.1 GNU environment. Baseline `818c5d1` preceded the zoom slider, information panel, preview-stability fixes and expanded formats. The updated production executable was built from `da1b62b`. Each ran 11 times, baseline first, after compilation and GUI verification completed.

| Build | First sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Before this feature round | 568.668 ms | 216.796 ms | 208.554–233.174 ms |
| Slider, information, preview fixes and bundled HEIC | 559.286 ms | 217.017 ms | 210.722–243.443 ms |

These values measure process creation to the first rendered frame. The median difference was approximately 0.22 ms, within the observed run-to-run variation. The isolated GUI suite also verified that JPEG/PNG viewing and editing leave the HEIC runtime unloaded.

## Editor workspace and annotation checkpoint

On 2026-11-04, baseline `fca914d` and updated production build `41aa0d3` each ran 11 empty-window launches on the same Windows 10 x64 / Rust 1.99.1 GNU environment. Baseline ran first, after all compilation, GUI tests and README preview rendering had finished.

| Build | First sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Before this editor round | 566.003 ms | 193.6525 ms | 192.096–196.837 ms |
| Persistent adjustments, workspace and annotation controls | 545.633 ms | 193.873 ms | 189.243–202.712 ms |

These values measure process creation to the first rendered frame. The approximately 0.22 ms median difference lies within the observed variation; this sample does not demonstrate a material startup change. Editing workers, image buffers and annotation fonts remain on demand. This is not a cold-start measurement.

## Executable-size and startup-stage checkpoint

On 2026-11-04, three release configurations were built from the same application/UI sources as baseline `8ee517f`, using Windows 10 x64 and Rust 1.99.1 GNU. All retained symbol stripping and one codegen unit. The selected profile is committed in `4680d86`: full LTO, optimization level 3 and abort-on-panic. The baseline used Thin LTO, level 3 and unwinding. No feature, renderer, glass-effect or codec code changed.

The baseline EXE is 15,693,824 bytes (14.97 MiB); the selected EXE is 13,515,264 bytes (12.89 MiB), a reduction of 2,178,560 bytes or approximately 13.9%. The bundled HEIC runtime and supporting files are unchanged. The selected executable SHA-256 is `be5a08644c545b2e7aee0c37fe4221ab5edfc4026bc4a2dd33f29e1b19cddd14`.

Each candidate ran against the baseline in alternating pairs, 11 launches per executable for each workload, after all candidate compilation finished. The photo workload contained one generated 4800 × 3086 JPEG (315,681 bytes), resized from the GUI landscape fixture; its SHA-256 is `cb60913eabdf770cf27906f4bd51e92d273c86aa2ef258ab9cd1b767a8e3aaee`. Values below are candidate / paired baseline in milliseconds.

| Candidate | EXE | Repeated window median | Repeated first-photo median | Initial window sample |
| --- | --- | --- | --- | --- |
| Thin LTO, level 3, abort | 13.93 MiB | 207.272 / 207.853 | 351.069 / 351.818 | 250.404 / 220.290 |
| Full LTO, level 3, abort | 12.89 MiB | 208.437 / 205.582 | 346.929 / 349.438 | 766.183 / 206.800 |
| Full LTO, size-oriented `s`, abort | 10.41 MiB | 209.253 / 205.096 | 376.818 / 349.785 | 776.412 / 204.954 |

The smallest candidate slowed first-photo display by about 27 ms (7.7%) in this workload and was rejected. Initial samples are the first observations of each comparison, not controlled cold starts: binaries and OS caches had different prior exposure, and the baseline was reused across pairs. The 766 ms first sample of the chosen candidate included 357 ms before application entry and 380 ms between UI construction and renderer setup. These timings do not establish why those intervals were longer.

After the selected profile passed 36 Rust unit tests and 229 isolated GUI stages, a second comparison reversed the initial pair order (baseline first) and used the production executable at its normal path. No builds or GUI verification ran during these measurements. Each executable again ran 11 times per workload.

| Workload / build | Initial sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Empty window / baseline | 235.235 ms | 207.998 ms | 202.522–221.155 ms |
| Empty window / selected | 297.497 ms | 209.481 ms | 199.571–213.831 ms |
| First photo / baseline | 348.920 ms | 347.001 ms | 337.093–361.879 ms |
| First photo / selected | 349.202 ms | 345.300 ms | 338.604–368.311 ms |

The roughly +1.5 ms window and -1.7 ms photo median differences are within observed variation. This demonstrates the size reduction with comparable repeated-launch results, not a material startup speedup. The larger initial empty-window sample of the selected build included 94.744 ms before application entry versus 19.015 ms for the baseline; both first samples remain visible above.

Per-sample stage medians for the selected empty-window run were 13.790 ms to application entry, 3.077 ms for UI construction, 173.315 ms from UI construction to renderer setup, 0.081 ms to the first paint callback and 18.149 ms for the first paint. Independently aggregated medians need not sum to the total median. The dominant interval includes event-loop/window/graphics initialization, so these markers cannot attribute all of it to GPU work. WPR CPU recording could not start under the current performance-profiling policy (`0xc5585011`); no system trace was collected.

Four inspected screenshots (empty, adjustments, inline text and styled text) matched the pre-change captures pixel for pixel; other inspected differences were confined to toolbar/button regions. Ten Python harness tests also passed. No cold-start, physical-screen latency or cross-machine performance claim is made.

## Annotation removal checkpoint

On 2026-11-04, the annotation-removal build was compared with baseline `5a08289` on Windows 10 x64 / Rust 1.99.1 GNU. The release profile and bundled HEIC runtime were unchanged. The EXE decreased from 13,515,264 bytes (12.89 MiB) to 12,578,304 bytes (12.00 MiB), saving 936,960 bytes (6.9%). The new executable SHA-256 is `be1a3df7abb286bf7e7e32dbdbeae674aaf7437ba9745eda6fe9629466068274`.

After compilation and all 158 isolated GUI stages completed, each executable ran 11 times per workload in alternating pairs, starting with the new build. The photo workload used the same generated 4800 × 3086 JPEG identified above. No build or GUI verification ran during measurement. Values are process creation to first window/photo frame, in milliseconds.

| Workload / build | Initial sample | Repeated median | Repeated range |
| --- | --- | --- | --- |
| Empty window / baseline | 554.423 | 207.195 | 202.445–227.028 |
| Empty window / annotations removed | 569.083 | 207.513 | 200.002–216.728 |
| First photo / baseline | 345.868 | 349.713 | 343.870–367.182 |
| First photo / annotations removed | 380.437 | 346.343 | 339.138–366.664 |

The approximately +0.3 ms window and -3.4 ms photo median differences are within observed variation. These results show a smaller executable with comparable repeated launches, not a demonstrated startup speedup. Initial samples are not controlled cold starts.

Validation passed 25 Rust unit tests and 158 isolated GUI stages, including crop cursors, drag cancellation, numeric adjustments, history, export, HEIC and bounded panning without annotation tools. Updated README screenshots show the remaining composition and adjustment controls.

## Read-path checkpoint

On 2026-11-06, build `78f428a` was compared with a baseline built from `0418786` on Windows 10 x64 / Rust 1.99.1 GNU. The workload was 14 generated 6000 × 4000 JPEGs (about 8.3 MB each). Each executable ran 11 times per workload in alternating pairs. Values are repeated medians in milliseconds.

| Measure | Baseline | New |
| --- | --- | --- |
| Navigation, 600 ms between photos | 293.3 | 42.0 |
| Navigation, no pause | 380.1 | 210.5 |
| First photo frame | 520.0 | 331.2 |
| First window frame, photo launch | 225.8 | 266.6 |
| First window frame, empty launch | 213.7 | 213.0 |

Repeated ranges, baseline / new: navigation with pauses 290.3–405.6 / 38.7–44.6, without pauses 364.7–388.4 / 206.9–219.4, first photo 504.0–599.7 / 307.9–450.4, photo-launch window 217.1–238.7 / 245.0–349.7, empty window 210.4–237.4 / 209.8–222.2. Navigation ranges are of each launch's median. Thumbnails decoded the complete image at this checkpoint.

### First window on photo launches

A photo launch paints its first window about 40 ms later and shows the photo about 190 ms sooner. Most of the window delay, about 32 of 41 ms, is in the UI-to-renderer stage (194.4 to 226.6 ms); first paint adds about 6.5 ms. An empty launch is unaffected. This is consistent with decoding slowing renderer initialization, but that has not been isolated. The current behavior is retained because the alternatives tested were worse or had no effect. These runs used a separate session and an experiment build with the same behavior as `78f428a`, so compare them with each other, not with the table above:

| Launch decode | First window | First photo | Method |
| --- | --- | --- | --- |
| Current | 248.1, 252.1 | 314.8, 315.0 | Two paired runs |
| Below-normal priority | 254.4, 252.4 | 317.6, 314.7 | Two paired runs |
| Delayed 60 ms | 238.6 | 413.4 | Single unpaired run |
| Delayed 120 ms | 242.0 | 436.0 | Single unpaired run |

Lower priority showing no paired difference argues against simple CPU scheduling contention. Two unpaired runs of unchanged behavior differed by 18 ms in first window, so unpaired values only show large effects. Experiment labels are `exp-*` and `prio-*`.

## Embedded thumbnail checkpoint

On 2026-11-06, the embedded-preview build was compared with a baseline built from `2d952ff` on Windows 10 x64 / Rust 1.99.1 GNU, 11 launches each in alternating pairs. Values are repeated medians and ranges in milliseconds until all nine visible thumbnails loaded.

| Files | Baseline | New |
| --- | --- | --- |
| 24 MP JPEGs with a 160 × 107 EXIF preview | 1,581.8 (1,556.3–1,620.5) | 343.5 (332.8–379.8) |
| Same JPEGs without EXIF | 1,583.9 (1,559.3–1,599.2) | 1,545.5 (1,519.1–1,571.9) |

First photo medians stayed within run-to-run variation in both workloads. An earlier version that scanned whole files took about 23 ms longer on files without EXIF; stopping at the frame header removed that cost. The previews were inserted into generated photos with a minimal EXIF block, so real camera files, which carry more metadata, have not been measured.

## Name-order checkpoint

Measured 2026-11-06 on Windows 10 x64 / Rust 1.99.1 GNU with paired launches of `b6a5e7f` against `e58d67e`. Medians in ms, baseline / new, with the new range:

| Folder | Window | First photo |
| --- | ---: | ---: |
| Generated 24 MP JPEGs | 243.2 / 239.8 (217.9–278.7) | 307.7 / 311.9 (280.5–354.7) |
| 5,000 file names | 216.6 / 217.8 (205.1–226.3) | 373.2 / 367.3 (343.8–401.8) |

The differences are within the ranges of the samples, so sort keys show no measurable launch cost.

## Color-profile checkpoint

Measured 2026-11-06 on Windows 10 x64 / Rust 1.99.1 GNU. Each row is one paired run against `b6a5e7f`, using a build whose non-test source matches this checkpoint. Photos are generated 24 MP JPEGs with the profile inserted. Values are medians in ms, baseline / new, with the new range:

| Profile | Window | First photo | Navigation, 600 ms pauses |
| --- | ---: | ---: | ---: |
| None | 215.5 / 217.3 | 285.8 / 278.1 (264.8–374.1) | |
| Windows sRGB | 216.2 / 212.4 | 286.0 / 276.3 (263.0–389.8) | |
| Display P3 | 217.5 / 215.0 | 277.1 / 345.5 (271.1–376.4) | |
| Display P3 | 217.4 / 214.1 | 282.9 / 349.0 (279.8–384.6) | |
| Display P3 | 225.7 / 225.6 | 288.1 / 333.9 (288.7–407.5) | 43.4 / 42.8 (41.3–44.7) |

Windows sRGB means the profile shipped with Windows. Photos without a profile or with an sRGB profile show no measurable change, and the window is unaffected in every row. A wide-gamut first photo takes about 46–68 ms longer, using up to four threads. Prefetching hides the cost during navigation. An earlier build measured +29 and −8 ms, with noisier samples, so treat the cost as approximate. The executable grew by about 437 KiB.

## Direct JPEG checkpoint

Measured 2026-12-23 on Windows 10 x64 / Rust 1.99.1 GNU with paired launches, 11 per build, against `54c5c21`. The workload was 12 generated 6000 × 4000 JPEGs (about 8.5 MB each) with a 160 × 107 EXIF preview, advancing 8 photos without a pause. Medians in ms with ranges:

| Measure | Baseline | New |
| --- | --- | --- |
| Navigation, no pause | 196.5 (194.5–204.1) | 148.2 (146.1–150.1) |
| First photo frame | 305.9 (292.8–315.3) | 301.9 (292.4–386.0) |
| First window frame | 239.4 (229.5–250.1) | 239.6 (233.6–319.1) |

In a separate probe of one such photo, decoding took about 118 ms, expanding RGB to RGBA 24 ms and shrinking the photo for the backdrop 34 ms. The last two are now nearly free. Launch is unchanged because the photo is decoded before the window is ready.

## Preview checkpoint

Measured 2026-12-23 in the environment and with the photos of the previous checkpoint, 11 paired launches per build, against the build of that checkpoint. `nav_visible_median_ms` ends when the photo or its preview is on screen. Medians in ms with ranges:

| Measure | Baseline | New |
| --- | --- | --- |
| Photo or preview, no pause | 146 (145–148) | 6 (6–7) |
| Full photo, no pause | 146 (145–148) | 137 (135–139) |
| Full photo, 600 ms pauses | 41 (39–44) | 41 (39–47) |
| First photo frame | 286 (277–294) | 280 (276–290) |
| First window frame | 225 (220–235) | 222 (218–230) |

The baseline has no preview, so its first row repeats the full photo. Launch does not benefit, because the photo is decoded before the window is ready.

## Review expectations

Record the executable revision, OS, toolchain, folder contents, first sample, repeated range and median. Measure the normal release executable, keep background verification isolated and avoid claiming cold-start or visible-screen latency from this harness. An initialization change also needs the GUI integration suite to confirm that rendering and interactions still work.

## Camera photo checkpoint

Measured 2026-12-23 on Windows 10 x64 / Rust 1.99.1 GNU with 11 paired launches per build, against `f18b999` plus the held-key workload. The workload was a folder of 168 camera JPEGs on a hard disk, about 43 MP and 14–40 MB each, holding the right arrow key for 40 photos. Two thirds were straight from the camera, with a 160 × 120 preview that has black bars. Medians in ms with ranges:

| Measure | Baseline | New |
| --- | --- | --- |
| Average time per photo | 234.7 (227.2–250.0) | 34.4 (34.2–51.7) |
| Longest wait between two photos | 943.7 (928.3–1,085.7) | 89.4 (86.5–733.8) |
| First photo frame | 633.7 (625.3–642.8) | 605.7 (594.2–620.3) |

The key repeats every 33 ms, so the new build keeps up with it. The baseline refused the previews with bars and waited for a photo already passed before it decoded the next. With the files dropped from the system cache before each launch, the average was 69–88 ms over five launches, against 296–371 ms, and 35 or 36 of the 40 photos were drawn.

## Shared thumbnail work checkpoint

Measured 2026-12-23 on Windows 10 x64 / Rust 1.99.1 GNU (6 cores, 12 threads) with 7 repeated paired launches per build, against `87b9aaa`. The workload was 12 generated 6000 × 4000 JPEGs without a preview, about 8.5 MB each, until all nine visible thumbnails loaded. Medians in ms with ranges:

| Measure | Baseline | New |
| --- | --- | --- |
| All visible thumbnails | 1,582.9 (1,573.4–1,621.0) | 825.1 (820.6–850.7) |
| First photo frame | 305.8 (295.7–338.1) | 308.5 (306.3–360.0) |
| First window frame | 243.5 (230.0–275.5) | 241.7 (236.3–253.3) |

Starting all three workers at once loaded the thumbnails in 654 ms but delayed the first photo by about 29 ms, so two of them wait until it is shown. Each worker may hold a decoded photo, so memory use while the strip loads is higher than before; it was not measured.

## Reduced JPEG checkpoint

Measured 2026-12-25 on Windows 10 x64 / Rust 1.99.1 GNU (6 cores, 12 threads) with a 2560 × 1440 monitor, against `b0da7d9`. A 24 MP photo is then decoded at half its size, 3000 × 2000.

Decoding alone, median of 7 in ms, for a generated 24 MP photo of 12 MB and a 43 MP camera photo of 37 MB:

| Decoder | 12 MB | 37 MB |
| --- | --- | --- |
| Whole, one core (before) | 150 | 439 |
| Half size, one core | 158 | 511 |
| Half size, six cores | 40–44 | 128–139 |

The size alone saves nothing, because the compressed data has to be read either way. libjpeg-turbo, which other viewers use, took 92 and 276 ms at half size.

On the background desktop, two runs of each build, not on the monitor:

| 12 MB photo | Before | After |
| --- | --- | --- |
| Photo in the early window | 252–255 ms | 138–145 ms |
| Memory four seconds later, alone in its folder | 192 MiB | 109 MiB |
| Memory with a 6 MP neighbor | 219 MiB | 138 MiB |
| Peak memory, alone in its folder | 272 MiB | 140 MiB |

With thumbnails reduced as well, 12 copies of that photo in one folder, 11 paired launches per build. The memory rows are single runs. Medians in ms with ranges:

| 12 photos of 12 MB | Before | After |
| --- | --- | --- |
| Time per photo, no pause | 188 (182–192) | 61 (59–68) |
| All visible thumbnails | 968 (964–1,027) | 623 (597–650) |
| First photo frame | 347 (332–380) | 346 (325–368) |
| First window frame | 279 (271–303) | 304 (287–331) |
| Memory after four seconds | 464 MiB | 182 MiB |
| Peak memory | 686 MiB | 272 MiB |

Glint's own window comes about 25 ms later, because decoding uses the cores that load the graphics driver. The photo is on screen well before that.

A 6 MP photo is not reduced for this monitor and did not change. Reduced pixels differ slightly from an average of the whole photo's, because high frequencies are left out instead of averaged.
