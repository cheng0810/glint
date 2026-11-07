# HEIC runtime provenance

| Component | Version | License notice | Corresponding source |
| --- | --- | --- | --- |
| libheif | 1.23.7 | [libheif COPYING](licenses/libheif-COPYING) | [Source archive](source/libheif-1.23.7.tar.gz) |
| libde265 | 1.1.3 | [libde265 COPYING](licenses/libde265-COPYING) | [Source archive](source/libde265-1.1.3.tar.gz) |
| MinGW-w64 winpthreads | MSYS2 package 11.0.0.r404.g3a137bd87-1 | [winpthreads COPYING](licenses/winpthreads-library-COPYING) and [mingw-w64 COPYING](licenses/winpthreads-COPYING) | [Source archive](source/winpthreads-3a137bd87.tar.gz) |
| Static GCC runtime | 13.2.0 | [GPL-3.0](licenses/GPL-3.0) and [Runtime Exception](licenses/GCC-RUNTIME-EXCEPTION) | [GCC 13.2.0](https://gcc.gnu.org/releases.html) |

The libheif build enables the built-in libde265 HEVC decoder. Runtime assets are loaded on demand through Glint's C bridge. The bridge source and rebuild instructions are in `native/heif/` in the source repository.

The libheif and libde265 archives were retrieved from the upstream tagged releases.

- libheif source SHA-256 `f7483e818503ea6224c8863e4a56ac02c7089021a98472c811c12aa19faf2475`. [Upstream release](https://github.com/strukturag/libheif/releases/tag/v1.23.7)
- libde265 source SHA-256 `554228bd17788c99a7e63b37ab5634722190e6e2bf60c1dcb01cef328e133905`. [Upstream release](https://github.com/strukturag/libde265/releases/tag/v1.1.3)
- winpthreads source SHA-256 `f88ade40c7739e0cbd517c2490d310341e327fd6a8cd0ffcc81765a77c5f9894`. It holds `mingw-w64-libraries/winpthreads` from mingw-w64 commit `3a137bd87ea83d174f4a225568b75cabdbc70852`, with the MSYS2 recipe and patch used for that package. `libwinpthread-1.dll` matches the MSYS2 file after `strip --strip-unneeded`, apart from its PE timestamp and checksum. Building it also needs the `mingw-w64-headers` and `mingw-w64-crt` folders of [the same commit](https://github.com/mingw-w64/mingw-w64/tree/3a137bd87ea83d174f4a225568b75cabdbc70852), which are not bundled.

Keep this directory, its license notices and source archives together when packaging the application. Glint itself is licensed under GPL-3.0-only.
