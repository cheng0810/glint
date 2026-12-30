# Bundled HEIC decoder

Glint loads `photoviewer_heif.dll` on the first HEIC/HEIF open. The bridge uses libheif 1.23.7 and libde265 1.1.3 to decode the primary HEVC image, apply HEIF container transforms and return 8-bit, straight-alpha RGBA pixels. Each decode owns its context and frees native allocations before returning or reporting an error.

The Rust loader uses an absolute executable-relative path and Windows search flags limited to the codec directory and System32 (subject to normal loaded-module and system-DLL rules). The runtime stays loaded for the process lifetime. A synchronized first-use initializer keeps libheif's global registry stable while independent viewer and editor contexts decode concurrently. Normal JPEG/PNG browsing creates no HEIC context and loads no HEIC DLLs.

## Decoder choice

The owner chose on 2026-11-07 to keep this decoder. Windows decoding appears to need a separate HEVC extension, which is normally paid: on Windows 10 with only the HEIF extension, Windows Imaging Component failed on `tests/fixtures/sample.heic` with `0xC00D5212`. Decoding with that extension installed was not tested. Speed and image quality through Windows were not compared.

## Package layout

Distribute `glint.exe` with the entire `codecs/heif/` directory produced by Cargo. `build.rs` copies the checked-in runtime, license files and corresponding source archives there. The bundled runtime targets Windows x64 and works with both GNU and MSVC Rust applications through a C ABI.

The bridge keeps its original `photoviewer_heif.dll` and `pv_heif_*` names from before the project became Glint, because changing them needs a rebuilt DLL.

## Rebuild

The application build uses the committed DLLs. To rebuild the codec itself, install an MSYS2 MinGW-w64 GCC, CMake and Ninja toolchain, then run from the repository root.

```powershell
.\native\heif\rebuild.ps1 -Toolchain C:\msys64\mingw64\bin
```

The script verifies and extracts the libheif and libde265 source archives into `.codex/tmp/rebuild-heif`, builds shared libraries with libde265 decoding enabled, compiles `bridge.cpp`, copies the pinned winpthreads runtime from the toolchain and strips unused symbols. It stops if the toolchain has a different winpthreads build, because the bundled source would no longer match. The committed binaries were built with GCC 13.2.0, CMake 3.27.8 and Ninja. The libheif and libde265 sources, build options and bridge source are included so those libraries can be rebuilt or replaced. The winpthreads source is included for reference, and `assets/codecs/heif/README.md` lists what else it needs.

## Linux

Glint for Linux contains the same decoder instead of loading it. `build.rs` runs `build-linux.sh`, which builds libde265, libheif and `bridge.cpp` as static libraries from the same source archives with the same codecs. It needs CMake and a C++ compiler, and runs again only when one of those files changes.

## Bounds and image representation

Compressed HEIC input is limited to 128 MiB. The native context limits images to 96 Mi pixels, individual allocations to 384 MiB and tracked native memory to 512 MiB. Output dimensions are checked both before and after transforms, with a 24,000-pixel per-side limit and a 384 MiB RGBA buffer limit. These are component limits, and the whole process can use additional memory.

The bridge returns pixels only; `src/heif_color.rs` reads the primary image's color tags in Rust, so color support needs no bridge rebuild. The viewer displays the primary 8-bit image. HDR gain maps, PQ/HLG tone mapping, depth images, image sequences and HEIC export are outside this implementation. Editing exports PNG or JPEG copies.

Third-party versions, source archives and notices are listed in [the packaged runtime](../../assets/codecs/heif/README.md).
