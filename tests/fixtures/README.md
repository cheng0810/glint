# HEIC test fixture

`sample.heic` is a project-generated 96 × 64 RGB gradient encoded with libheif's `heif-enc` tool at quality 90. `sample-source.png` preserves the source pixels. Tests check dimensions and representative color regions while allowing lossy compression.

```powershell
heif-enc -q 90 -o sample.heic sample-source.png
```

The fixture is used by unit tests and the isolated GUI suite. The application distributes the HEVC decoder runtime described in [native/heif](../../native/heif/README.md).
