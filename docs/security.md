# Security assessment

Assessment date: 2026-11-04; dependency and secret checks refreshed 2026-12-27. Scope: application Rust code, native HEIC bridge, image/metadata input, export, packaging and Git history. This is a source review and dependency assessment, not a penetration test, malware verdict or exhaustive audit of upstream libraries.

## Input and loading boundaries

- Standard image decoding checks dimensions before pixel decoding and rejects images whose RGBA representation exceeds 384 MiB. This closes a gap where RGB or grayscale decoding could fit the decoder budget but expand beyond it for display. The regression fixture contains only an oversized BMP header, avoiding a large pixel allocation.
- HEIC loading uses an absolute executable-relative path. Its explicit dependency search directories are the codec directory and Windows System32, excluding application, user-added, current-working and PATH directories. Normal Windows loader rules for already loaded modules and system DLLs still apply. This does not defend against an attacker who can replace the installed application or codec files.
- HEIC input is limited to 128 MiB; native output and allocation limits are described in the [decoder guide](../native/heif/README.md). EXIF parsing has a cumulative 64 MiB read budget. Browsing a folder parses the EXIF block of each visible JPEG to find its preview, so EXIF input is reached without opening the information panel. That path walks only the JPEG headers within the same budget, and a preview must fit in 4096 × 4096 pixels and a 64 MiB decoder allocation.
- Export uses exclusive creation and refuses to overwrite an existing file. Paths are not interpolated into shell commands.
- The installer is per-user and creates no autostart entry. Installer tests use a separate application identity and suppress shortcuts.

- Update requests go to fixed `https://github.com` addresses through WinHTTP, which validates certificates and refuses redirects to plain HTTP. A version is accepted only as three numbers, because it becomes part of an address and a file name. The checksum list is limited to 64 KiB and the installer to 100 MiB. The installer must match the SHA-256 in the list of the same release, when it is downloaded and again right before it starts. Both files come from the same place and binaries are unsigned, so this does not protect against a compromised GitHub account. `winhttp.dll` and `bcrypt.dll` are loaded only from System32, on first use.

Image decoders run in-process. There is no decode deadline, process sandbox or global memory budget; concurrent decode, editing, transformations and rendering can consume additional memory. These are remaining hardening opportunities, not guarantees provided by the current limits. The checks above run on image access, preserving lazy startup.

Large ordinary JPEGs are read by Glint's own decoder in `src/reduced_jpeg.rs`, which is safe Rust and runs only after the general decoder has checked the headers and the size. It gives up on anything it does not expect, on data with far more units than the photo has, and where no start is found within 4096 bits, so crafted data costs little time and memory. On 2026-12-25, 25,000 randomly damaged copies of a photo, half of the changes in the headers, caused no panic. That was a short random run, not a guarantee.

HEIC/HEIF color tags are read by a bounded box walk over the already size-limited file. ICC profiles come from the photo and are parsed by moxcms, which rejects profiles of 10 MiB or more. Release builds abort on panic, so a parser panic would close the application. Profiles listing more than 256 tags are refused unread, because each entry costs a parse. A small profile can still cost more than ordinary decoding, and decoding has no deadline. On 2026-11-06, 400,000 randomly mutated matrix profiles and 27,021 mutated lookup-table profiles (18,003 of them parsed and converted) caused no panic. These were short random runs of the pure-Rust code, not a guarantee.

`Delete` moves the current file to the Recycle Bin through the Windows shell. It asks Windows to warn before a permanent delete on a drive without one, which has not been tested. It does nothing while a photo is loading, because the previous photo is still on screen. `Ctrl+Z` moves a photo deleted from the open folder back from the Recycle Bin and never replaces an existing file.

Copies saved from the editor keep EXIF, including GPS location. The Share command removes the location by default.

## Dependency and secret checks

Cargo-audit 0.22.2 reported **no known vulnerability in any Rust package of the lockfile** on 2026-12-30 against advisory database commit `55fbfd28e673c42dbf029e5ad0271f8b8c68d22f`. Before that, zbus was updated to 5.19.2 and zvariant to 5.15.2 for RUSTSEC-2026-0724, RUSTSEC-2026-0740 and RUSTSEC-2026-0741. They are D-Bus libraries that are only used on other systems and are not part of the Windows build. The security check can accept a reviewed advisory of such a package while it finds that the package is not in the Windows build, but none is accepted now. Before version 1.0.0, serde_json was updated to 1.0.157 and url to 2.5.9 for that result. serde_json is used only while building. Glint does not use the url crate for its update requests, so the url advisory (RUSTSEC-2026-0592) had no known path to it. Seven unmaintained-package warnings remain:

| Advisory | Package | Current enabled Windows graph |
| --- | --- | --- |
| RUSTSEC-2025-0141 | bincode 2.0.1 | Not enabled; retained in lockfile resolution |
| RUSTSEC-2026-0543 | chrono 0.4.45 | Enabled: formats file times, and used by Slint |
| RUSTSEC-2026-0441 | pin-utils 0.1.1 | Build-time only, through Slint macros and `spin_on` |
| RUSTSEC-2026-0192 | ttf-parser 0.25.1 | Non-Windows Wayland dependency chain |
| RUSTSEC-2026-0371 | zbus_names 4.3.5 | Non-Windows D-Bus dependency chain |
| RUSTSEC-2026-0370 | zvariant 5.15.2 | Non-Windows D-Bus dependency chain |
| RUSTSEC-2026-0372 | zvariant_derive 5.15.1 | Non-Windows D-Bus dependency chain |

The authors have withdrawn seven versions in the lockfile without an advisory: async-executor 1.14.0, field-offset 0.3.6, owned_ttf_parser 0.25.1, pin-project-lite 0.2.17, and serde, serde_core and serde_derive 1.0.229. All but async-executor and owned_ttf_parser are in the Windows build or used while building it. Newer versions exist and were not taken yet.

Reassess these warnings when dependencies, features or supported platforms change. They are not blanket exemptions. On 2026-12-30, Gitleaks 8.30.1 scanned all commits in the local repository with redaction and found no secrets. On 2026-11-04, an initial Git ownership failure scanned zero commits despite a successful exit code; that result was discarded and the scan rerun successfully.

Bundled native versions are libheif 1.23.7, libde265 1.1.3 and winpthreads 11.0.0.r404.g3a137bd87. RustSec does not audit these DLLs. Upstream advisories were checked separately for libheif and libde265 on 2026-12-25, but not for winpthreads. Both were the latest releases, and every published advisory names a fix no newer than the bundled versions or a range that ends before them, except the libheif ones discussed next. The libheif source contains the binary-search fix relevant to [GHSA-74mj-m37q-h3q9](https://github.com/strukturag/libheif/security/advisories/GHSA-74mj-m37q-h3q9). The bridge does not call the item-data API in [GHSA-h27h-4hc4-5vf5](https://github.com/strukturag/libheif/security/advisories/GHSA-h27h-4hc4-5vf5), the mask-writing API in [GHSA-5hqq-636x-r3cr](https://github.com/strukturag/libheif/security/advisories/GHSA-5hqq-636x-r3cr), or the heif-enc TIFF input helper in [GHSA-wjj2-gjqj-5gr4](https://github.com/strukturag/libheif/security/advisories/GHSA-wjj2-gjqj-5gr4). This is a scoped exposure review, not a declaration that the native libraries have no vulnerabilities.

## Kaspersky detection, not pursued

The owner reported the following while the project was named PhotoViewer, so its file names keep that name:

| Field | Value |
| --- | --- |
| Component | Intrusion Prevention |
| Result | Object deleted; high threat |
| Detection | `VHO:Trojan.Win32.Fsysna.gen` |
| Relative path | `target/release/deps/photo_viewer-1d9c5b059afdf3bd.exe` |
| Reported MD5 | `F47484CAC95E7D3CE7FFF94BB73EF617` |

The path matches the Rust unit-test executable invoked by `cargo test --release --lib`. Local attempts failed before test execution with Windows access denied (OS error 5), and the executable disappeared. The deleted bytes are unavailable for an independent hash or binary examination. Those runs were **blocked**, not passed.

The previously built shipping `target/release/photo-viewer.exe` is a different artifact: MD5 `8D6AB25E483212620EC765CAD10D6BA1`, SHA-256 `be1a3df7abb286bf7e7e32dbdbeae674aaf7437ba9745eda6fe9629466068274`. Those hashes describe the earlier build, not subsequent source changes or evidence that it is safe.

On 2026-11-06 the unit-test executable ran once (26 passed), then failed after a rebuild with the same access-denied error, at the same path. The file remained but could not be read, so no hash was obtained, and no Kaspersky report was inspected. The owner then added the repository to Kaspersky's exclusions, after which `build.cmd test` passed 34 tests. Those local results depend on that exclusion. It does not establish a false positive or show how an unexcluded user's antivirus treats these binaries.

The cause is unconfirmed. An unsigned binary, a clean dependency scan or a successful build on another machine cannot establish a false positive. Antivirus exclusions and protection changes are not part of the release procedure; an owner's local exclusion does not clear a build. If protection blocks a test executable again, do not repeatedly rebuild or execute it to get past the block. The owner chose on 2026-11-07 not to pursue this further, so the detection stays unexplained and releases do not wait for it.

If it is reopened, follow [Kaspersky's review procedure](https://support.kaspersky.com/us/common/error/other/1870): inspect the report in OpenTip and request reanalysis if appropriate. Obtain owner authorization before transferring binaries to a third party. A rebuilt file must be identified by its own hash, not presented as the deleted sample.

## Signing and validation status

The inspected shipping executable is unsigned; no usable code-signing certificate was found in the current user's certificate store. The owner chose on 2026-11-07 not to pursue signing. If it is adopted later, it needs an owner-provided certificate or signing-service account; a self-signed certificate is not a substitute for a publicly trusted publisher identity. Signing must cover application binaries and the installer before final package hashes are computed.

The RGBA and DLL-search changes passed `build.cmd check`. Runtime unit and HEIC loading validation later passed locally under the exclusion described above. Earlier GUI/package results apply only to their recorded revisions; they do not validate these changes. Independent CI results, if available, do not resolve the Kaspersky verdict.
