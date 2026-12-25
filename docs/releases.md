# Release workflow

The repository stays private. GitHub Actions is turned off for it, so every check runs locally and releases are uploaded by hand. Nothing publishes a release, changes repository visibility or clears an antivirus incident on its own.

## Checks and evidence

The [Windows workflow](../.github/workflows/windows.yml) is kept for when Actions is turned back on. It would then verify every push and pull request and create a **draft pre-release** for a version tag. It uses a pinned Rust toolchain, hash-pinned scanner/installer downloads and commit-pinned GitHub Actions. The build job has read-only repository permissions. A separate tag-only job receives write permission to create the draft, downloads artifacts from that same run and executes no repository code.

Checks include locked dependencies, formatting, Rust unit tests, native DLL hashes, live RustSec advisories, redacted history/worktree secret scans and static package verification. A Git secret scan that fails or scans zero commits fails the gate. Advisory warnings are retained for review. Dependency scanning does not cover all native-library vulnerabilities or establish that a file is malware-free.

Run the security gate locally without launching Glint:

```powershell
python security_check.py
```

Python 3.9+ and network access are required. Downloads are verified before scanner execution. Reports and redacted logs are under `.codex/tmp/security-check/<id>/`; cached downloads are under `.tools/security/`. Scratch copies of tracked/nonignored source are local only. Reports and scratch are disposable after 14 days.

When enabled, CI builds the portable ZIP and installer from the same executable, records their hashes and adds `build-info.json` with the source commit, toolchain and workflow URL. CI uses `package_test.py --static-only`: it does **not** establish GUI, installation or startup performance results. Hosted CI is a clean independent build, not a bypass or resolution of a local antivirus detection.

## Prepare a version

1. Finish the feature commits and their fresh-agent reviews. Update `[package].version` in `Cargo.toml`, refresh `Cargo.lock` and commit the version change. Never reuse a published version or move an existing tag.
2. Run `python security_check.py`, `build.cmd test`, `build.cmd gui-test`, `package.cmd` and `python package_test.py dist/<version>`. GUI and installer checks use the isolated background desktop. Preserve their revision and evidence. If protection blocks execution, stop the affected validation and investigate; do not count it as passed.
3. Push the reviewed commit.
4. From a clean checkout at the intended reviewed commit, create an annotated tag matching Cargo exactly, then push that tag:

   ```powershell
   git tag -a v1.2.0 -m "Glint 1.2.0"
   git push origin v1.2.0
   ```

   Use the actual new version. Do not rerun this example for an existing tag.
5. When the owner asks for a GitHub release, create it from that tag with the [GitHub CLI](https://cli.github.com/), uploading the packages built in step 2:

   ```powershell
   gh release create v1.2.0 --title "Glint 1.2.0" --notes "Packages are unsigned, so Windows may warn about an unknown publisher." (Get-ChildItem dist/1.2.0).FullName
   ```

   Downloaded archive/installer hashes must match `SHA256SUMS.txt`. Keep all files in the extracted portable folder together.

If a check fails, fix the source in a new reviewed commit and use a new version/tag for a new candidate. Never replace the files of a published version.

## Before publishing

Test the exact intended build on a Windows desktop and verify install/update/uninstall. The owner chose on 2026-11-07 not to pursue an antivirus review or code signing, so releases do not wait for them. The [recorded Kaspersky detection](security.md) remains unexplained. Review native advisories and all informational warnings. The repository must be public or source otherwise offered, as GPL-3.0-only requires. The repository owner must explicitly authorize making the repository public. The owner authorized version 1.0.0 on 2026-12-23, version 1.1.0 on 2026-12-24 and version 1.2.0 on 2026-12-25, with the repository staying private.

Packages are unsigned, so Windows may warn about an unknown publisher. If signing is adopted later, it needs an owner-provided certificate or signing-service identity: add signing for application/native binaries before assembling the payload, then sign the completed installer and compute final hashes. Do not sign packages afterward without regenerating their manifests and checksums. Signing is not currently automated; no private key belongs in Git or artifacts.

Only after these gates are satisfied should the owner mark a release as final. Publishing a release in a private repository does not make the repository public. Release notes state that packages are unsigned.

See [Windows packages](packaging.md) for installation details and [Security](../SECURITY.md) for reporting.
