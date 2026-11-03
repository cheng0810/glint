# UI design

Avoid unnecessary secondary labels and descriptions. Let the layout do the explaining.

# Development priorities

- Treat startup latency as the first performance constraint.
- Initialize editing workers, full-resolution editing buffers and annotation fonts on demand.
- Preserve the existing glass UI and immersive single-photo layout.
- Run GUI verification and launch benchmarks through the isolated background desktop.
- Keep generated verification artifacts and scratch work under ignored repository-local paths.

# Commits and review

- Make each commit one coherent feature, fix or refactoring step.
- Use Conventional Commits with a bullet-list body describing changes and verification.
- After every commit, start a fresh review agent against that exact commit SHA.
- Give the reviewer the intended behavior and relevant validation commands.
- Fix material review findings in a separate commit and request a new review for that commit.
- Check documentation against the resulting behavior before finishing a change.
- Keep the repository private until the owner explicitly requests publication.
