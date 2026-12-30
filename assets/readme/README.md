# README screenshots

These pictures show the running application, in English (`*.en.webp`) and Traditional Chinese (`*.zh.webp`):

- `viewer` moves through the photos of a folder, with the thumbnail strip. Its pace is chosen for the page and is not a measurement.
- `annotate` shows text, an arrow and a mosaic, with the pens below.
- `adjust` shows the sliders for light, color and sharpness.
- `compare` shows two photos side by side.
- `select` shows six selected photos and what can be done with all of them.
- `opening` shows Glint, in a build with the application code of 1.5.0, and Windows Photos 2026.11090.22001.0 opening the same 12 MB JPEG. It is a screen recording at real speed on the test system of the performance comparison. Each program was opened once before, then three times, and the median launch is shown. The clocks stop at the first frame with the photo. The plain background behind the windows was made transparent. Both versions use the same recording: the program windows are in Traditional Chinese, and only the labels are translated.

`download.en.svg` and `download.zh.svg` are the download buttons.

To take the pictures of Glint again, except `opening`, run `.\build.cmd gui-test` and then `python readme_shots.py`, which needs Pillow. `src/readme_shots.rs` holds the steps. Look at the new pictures before committing them, and keep local paths, such as those in the information panel, out of them.

The photos in `photos/` were generated with FLUX 3 Image Klein for these screenshots. They show no real place, vehicle or person.
