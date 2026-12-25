# README screenshots

These pictures show the running application, in English (`*.en.webp`) and Traditional Chinese (`*.zh.webp`):

- `viewer` moves through the photos of a folder, with the thumbnail strip. Its pace is chosen for the page and is not a measurement.
- `annotate` shows text, an arrow and a mosaic, with the pens below.
- `adjust` shows the sliders for light, color and sharpness.
- `compare` shows two photos side by side.

`download.en.svg` and `download.zh.svg` are the download buttons.

To take the pictures again, run `.\build.cmd gui-test` and then `python readme_shots.py`, which needs Pillow. `src/readme_shots.rs` holds the steps. Look at the new pictures before committing them, and keep local paths, such as those in the information panel, out of them.

The photos in `photos/` were generated with FLUX 3 Image Klein for these screenshots. They show no real place, vehicle or person.
