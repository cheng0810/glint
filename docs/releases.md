# Release workflow

The repository stays private. GitHub Actions verifies every push and pull request; a version tag also creates a **draft pre-release** after those checks pass. Nothing automatically publishes a release, changes repository visibility or clears an antivirus incident.

## Checks and evidence

The [Windows workflow](../.github/workflows/windows.yml) uses a pinned Rust toolchain, hash-pinned scanner/installer downloads and commit-pinned GitHub Actions. The build job has read-only repository permissions. A separate tag-only job receives write permission to create the draft, downloads artifacts from that same run and executes no repository code.

Checks include locked dependencies, formatting, Rust unit tests, native DLL hashes, live RustSec advisories, redacted history/worktree secret scans and static package verification. A Git secret scan that fails or scans zero commits fails the gate. Advisory warnings are retained for review. Dependency scanning does not cover all native-library vulnerabilities or establish that a file is malware-free.

Run the security gate locally without launching PhotoViewer:

```powershell
python security_check.py
```

Python 3.9+ and network access are required. Downloads are verified before scanner execution. Reports and redacted logs are under `.codex/tmp/security-check/<id>/`; cached downloads are under `.tools/security/`. Scratch copies of tracked/nonignored source are local only and are not uploaded as CI evidence. Reports and scratch are disposable after 14 days. CI retains selected reports and packages for 14 days.

CI builds the portable ZIP and installer from the same executable, records their hashes and adds `build-info.json` with the source commit, toolchain and workflow URL. CI uses `package_test.py --static-only`: it does **not** establish GUI, installation or startup performance results. Hosted CI is a clean independent build, not a bypass or resolution of a local antivirus detection.

## Prepare a version

1. Finish the feature commits and their fresh-agent reviews. Update `[package].version` in `Cargo.toml`, refresh `Cargo.lock` and commit the version change. Never reuse a published version or move an existing tag.
2. Run `python security_check.py`, `build.cmd test`, `build.cmd gui-test`, `package.cmd` and `python package_test.py dist/<version>`. GUI and installer checks use the isolated background desktop. Preserve their revision and evidence. If protection blocks execution, stop the affected validation and investigate; do not count it as passed.
3. Push the reviewed commit and inspect its successful **Windows verification and draft release** run. A draft candidate may be prepared while local GUI/antivirus work is pending, but must remain clearly marked as blocked.
4. From a clean checkout at the intended reviewed commit, create an annotated tag matching Cargo exactly, then push that tag:

   ```powershell
   git tag -a v0.1.0 -m "PhotoViewer 0.1.0 development candidate"
   git push origin v0.1.0
   ```

   Use the actual new version. Do not rerun this example for an existing tag. The workflow rejects a tag/version mismatch and never automatically overwrites an existing release. The default branch need not change to build a tag; the workflow is taken from the tagged revision.
5. Inspect the draft under GitHub → Releases. It includes both packages, `SHA256SUMS.txt`, `build-info.json`, the source tag and a link to the build. Downloaded archive/installer hashes must match the checksum file. Keep all files in the extracted portable folder together.

If a run fails, inspect the failing step and retained evidence. Fix source changes in a new reviewed commit and use a new version/tag for a new candidate. If the upload failed after creating a partial draft, inspect that draft and its hashes before manually repairing it; automatic reruns refuse to overwrite it.

## Before publishing

Resolve the [Kaspersky incident](security.md), rerun blocked validation, test the exact intended build on a Windows desktop and verify install/update/uninstall. Source-level or CI results alone do not clear the detection. Review native advisories and all informational warnings. Packages must also carry notices for the Rust dependencies compiled into the executable, which they do not yet, and the exact winpthreads source must be bundled or pinned, because `assets/codecs/heif/README.md` only links its upstream tree. The repository must be public or source otherwise offered, as GPL-3.0-only requires. The repository owner must explicitly authorize making the repository public.

The current packages are unsigned. Trusted signing needs an owner-provided certificate or signing-service identity. Once chosen, add signing for application/native binaries before assembling the payload, then sign the completed installer and compute final hashes. Do not sign packages afterward without regenerating their manifests and checksums. Signing is not currently automated; no private key belongs in Git or artifacts.

Only after these gates are satisfied should the owner publish the draft. Publishing a release in a private repository does not make the repository public. For now, the draft release notes deliberately retain the antivirus hold and pending desktop checks.

See [Windows packages](packaging.md) for installation details and [Security](../SECURITY.md) for reporting.
