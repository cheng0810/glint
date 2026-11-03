# README screenshots

These PNG files are captures of the running Slint application using the generated landscape fixture in `src/self_test.rs`.

- `viewer.png` shows the single-photo viewer with its thumbnail dock hidden.
- `crop.png` shows the square crop editor and aspect-ratio controls.

Regenerate them with `build.cmd gui-test`. Copy `test-output/viewer.png` and `test-output/crop-square.png` from the newly printed `.codex/tmp/gui/<run>/` directory after checking the current UI. Screenshots exclude the native Windows frame and contain generated test artwork.
