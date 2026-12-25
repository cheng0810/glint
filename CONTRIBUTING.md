# Contributing

Glint is under active development in a private repository. This guide is for current collaborators and will be updated before public release. The project is licensed under GPL-3.0-only, and contributions are accepted under the same license.

## Before changing code

Read the repository's [AGENTS.md](AGENTS.md), [development setup](docs/development.md) and [architecture](docs/architecture.md). Check the current branch and working tree, and preserve unrelated work.

Startup latency takes priority. Editing resources must remain lazy. UI changes should preserve the single-photo canvas, rounded glass controls and floating thumbnail strip. Avoid unnecessary secondary labels and descriptions. Let the layout do the explaining.

## Change workflow

1. Keep each change focused on one feature, fix or refactoring step.
2. Add regression coverage at the lowest reliable layer when changing behavior or fixing a bug.
3. Run release unit tests and formatting checks. Run the isolated GUI suite for interaction or rendering changes.
4. When user-facing behavior changes, update `docs/guide.md` and `docs/guide.zh-TW.md` together, and both READMEs if their summary or pictures no longer match. Put implementation detail in the linked developer documents.
5. Use a Conventional Commit header and a bullet-list body describing the change and verification.
6. After every commit, start a fresh code-review agent against that exact SHA. Address material findings in a separate commit and request another fresh review.

```powershell
.\build.cmd test
.\build.cmd fmt-check
.\build.cmd gui-test
```

Run GUI tests and benchmarks through the isolated background desktop. Include the actual commands and results in the change description. For startup-sensitive changes, record the first launch separately from repeated samples using the [performance method](docs/performance.md).

## Reporting problems

Include Windows version, application revision, image format and dimensions, reproduction steps and observed behavior. Attach a minimal reproducible image when you have permission to share it. For startup reports, distinguish the time to the first visible window from the time until the photo appears.

Current collaborators can use the repository's issue tracker. Keep account credentials, personal photos, generated test folders, build output and local toolchain caches out of commits. Retain third-party license and attribution files when modifying vendored code.

## Release preparation

The owner controls repository visibility and publication. Public distribution requires verified build instructions and a documented supported-platform matrix.
