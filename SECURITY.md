# Security policy

PhotoViewer is experimental software. The current 0.1.x development line has no security certification or supported stable release.

Report suspected vulnerabilities privately to the repository owner through an existing private collaboration channel. Include the version, reproduction steps and impact. Do not post personal photos, credentials or malicious samples in public issues. Agree on a private transfer method before sending a sample.

The application has no application-level network client, updater or background service. Opening a network path can still cause Windows to access that location. Image and metadata parsers run inside the application process; they are not sandboxed. Allocation and input limits reduce exposure but are not a global memory or CPU limit.

See the [security assessment](docs/security.md) for findings, verification limits and the unresolved antivirus incident. Release candidates remain drafts while that incident is unresolved. Authenticode signing establishes publisher identity; it does not establish that a binary is safe or guarantee antivirus acceptance.
