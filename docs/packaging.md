# Windows packages

Glint produces a portable ZIP and a per-user installer from the same release executable. Both include the project's `LICENSE.txt`, `THIRD-PARTY-NOTICES.txt` and the complete HEIC runtime, its notices and source archives. Packaging adds no launcher, startup entry or background service. These commands create local artifacts; they do not publish a release.

## Use a package

| Edition | Start | Update | Remove |
| --- | --- | --- | --- |
| Portable ZIP | Extract the entire archive, open its folder and run `glint.exe` | Close Glint and extract the new ZIP into a new folder | Delete the extracted application folder after moving any personal files out, and `%LOCALAPPDATA%\Glint` |
| Setup EXE | Run the installer, then open Glint from the Start menu | Choose **Update** in Glint, or close it and run the newer installer | Windows Settings → Apps → Glint → Uninstall |

The installer supports English and Traditional Chinese. It installs for the current Windows user under `%LOCALAPPDATA%\Programs\Glint` by default, without requesting administrator rights. Glint downloads the same installer for an update and runs it silently; `/RELAUNCH` with a photo path, or `-` for none, makes it start Glint again. The names of the installer and of `SHA256SUMS.txt` in a release are therefore part of the update and must not change. Glint uses its own installer identity, so a PhotoViewer build installed earlier is not replaced and must be uninstalled separately. A desktop shortcut is optional. The installer registers Glint for its supported image formats under the current user, so it appears in **Open with** and Windows Default apps. It does not set a default application: choosing Glint is left to the user, and uninstalling removes the registration. If a format has no default application, Windows may offer Glint for it, and Windows may also show its own prompt that a new application can open a file type. Neither changes a default until the user chooses. The portable edition writes no registry entries. The application chooses its own language: it follows Windows until one is set in its settings.

Keep `codecs/heif/` beside `glint.exe` in the portable edition. Do not run only the EXE from inside the ZIP. Use **Open folder**, `Ctrl+O`, or drag a supported photo into the running window. The packages are unsigned, so Windows may display an unknown-publisher warning.

## Build both editions

Use the Rust environment described in [Development](development.md), PowerShell 5.1 or later, and [Inno Setup 7](https://jrsoftware.org/isdl.php). The validated compiler is Inno Setup 7.1.1 x64. Inno Setup is required only on the packaging machine.

From the repository root:

```powershell
.\package.cmd
```

If the compiler is installed elsewhere:

```powershell
.\package.cmd -IsccPath "C:\Tools\Inno Setup 7\ISCC.exe"
```

The script builds the production binary, verifies its x64 PE architecture, stages only the intended files, and creates both packages before copying them to `dist/<version>/`. The version comes from `[package].version` in `Cargo.toml`; update it before preparing a new version. Rebuilding the same version replaces its three output files.

For version `1.3.0`, the output is:

```text
dist/1.3.0/
  Glint-1.3.0-windows-x64-portable.zip
  Glint-1.3.0-windows-x64-setup.exe
  SHA256SUMS.txt
```

Each package contains `package-manifest.json` with the version, architecture and SHA-256 of every payload file. `SHA256SUMS.txt` records the archive and installer hashes. Generated packages are ignored by Git. Review staging remains under `.codex/tmp/package/` and is disposable after 14 days without modification.

## Verify before sharing

```powershell
python package_test.py dist/1.3.0 --iscc "C:\Tools\Inno Setup 7\ISCC.exe"
```

`--iscc` can be omitted when Inno Setup is in `.tools/inno`, which Git ignores. Verification requires Python 3.9 or later and a Windows session with working OpenGL.

Verification checks archive and payload hashes, the full bundled codec tree, production executable identity, and that no file names the repository folder or user folder of the computer that built it. It launches the extracted and installed applications with an empty window, PNG and HEIC, using a PATH without development tools. All application, installer and uninstaller launches use the isolated background desktop.

To avoid touching an existing installation, the install/update/uninstall test compiles the same installer recipe and payload with a unique test AppId, installs inside repository-local scratch, and suppresses shortcuts. `AllowNoIcons=yes` enables the test's `/NOICONS` option. The test also uses unique registry names and its own settings folder, so the saved settings of an existing installation stay; it checks that updating keeps the settings and uninstalling removes them. A picture set as the desktop background, `%LOCALAPPDATA%\Glint\wallpaper.jpg`, stays after uninstalling because Windows may still be showing it. It compares each extension's default value and UserChoice before and after installing and uninstalling, checks the registration, launches the registered open command with a path containing a space, and confirms removal. Its supported-extension list is read from `src/formats.rs` and fails when that count changes, so the installer is updated with the formats. The test briefly adds its uniquely named entries to the current user's registry. Verification checks real Start Menu and Desktop shortcut fingerprints after each install and uninstall, uninstall registration, a repeat install, removal of installed files and preservation of an unrelated user file. This tests the installation recipe without installing the shipping AppId or checking its interactive wizard. Logs and PASS evidence are retained under `.codex/tmp/package-test/`, disposable after 14 days without modification.

The packaging check complements `build.cmd test` and `build.cmd gui-test`; it does not replace editing/navigation regression tests. When sharing packages, provide the ZIP or setup EXE together with `SHA256SUMS.txt`. Publishing a release is a separate step, and packages are unsigned. `third_party_notices.py` writes `packaging/THIRD-PARTY-NOTICES.txt` from the dependency tree, and packaging fails when that file is out of date, so run it after changing dependencies. Texts that a published package omits, and the notices of the runtimes linked into the executable, are kept in `packaging/third-party/`. Package entries in the script name exact versions, and the script fails when one no longer matches, so recheck them after an update. It also collects copyright statements from package source files. Refresh `rust-standard-library.txt` from the toolchain's `COPYRIGHT-library.html` when Rust changes. A few packages publish no copyright line at all, so nothing can be copied for those.

Installer settings follow Inno Setup's [per-user installation](https://jrsoftware.org/ishelp/topic_setup_privilegesrequired.htm) and [silent command-line](https://jrsoftware.org/ishelp/topic_setupcmdline.htm) conventions.

For a non-launching integrity check, add `--static-only` to `package_test.py`. This verifies package hashes, payload identity and the absence of build folders only; it skips all application and installer execution. GitHub version tags, releases and pre-publication gates are documented in [Release workflow](releases.md).
