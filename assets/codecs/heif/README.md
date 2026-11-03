# HEIC runtime provenance

| Component | Version | License notice | Corresponding source |
| --- | --- | --- | --- |
| libheif | 1.23.7 | [libheif COPYING](licenses/libheif-COPYING) | [Source archive](source/libheif-1.23.7.tar.gz) |
| libde265 | 1.1.3 | [libde265 COPYING](licenses/libde265-COPYING) | [Source archive](source/libde265-1.1.3.tar.gz) |
| MinGW-w64 winpthreads | MSYS2 build distributed with GCC 13.2.0 toolchain | [winpthreads COPYING](licenses/winpthreads-COPYING) | [Upstream source](https://github.com/mingw-w64/mingw-w64/tree/master/mingw-w64-libraries/winpthreads) |
| Static GCC runtime | 13.2.0 | [GPL-3.0](licenses/GPL-3.0) and [Runtime Exception](licenses/GCC-RUNTIME-EXCEPTION) | [GCC 13.2.0](https://gcc.gnu.org/releases.html) |

The libheif build enables the built-in libde265 HEVC decoder. Runtime assets are loaded on demand through PhotoViewer's C bridge. The bridge source and rebuild instructions are in `native/heif/` in the source repository.

Source archives were retrieved from the upstream tagged releases.

- libheif source SHA-256 `f7483e818503ea6224c8863e4a56ac02c7089021a98472c811c12aa19faf2475`. [Upstream release](https://github.com/strukturag/libheif/releases/tag/v1.23.7)
- libde265 source SHA-256 `554228bd17788c99a7e63b37ab5634722190e6e2bf60c1dcb01cef328e133905`. [Upstream release](https://github.com/strukturag/libde265/releases/tag/v1.1.3)

Keep this directory, its license notices and source archives together when packaging the application. The project's own distribution license remains undecided.
