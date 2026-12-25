# Security policy

Security fixes go into the newest 1.x version. Glint has no security certification.

Report suspected vulnerabilities privately with [Report a vulnerability](https://github.com/cheng0810/glint/security/advisories/new) on GitHub, not in a public issue. Include the version, reproduction steps and impact. Do not post personal photos, credentials or malicious samples in public issues. Ask before sending a sample.

The application has no application-level network client, updater or background service. Opening a network path can still cause Windows to access that location. Image and metadata parsers run inside the application process; they are not sandboxed. Allocation and input limits reduce exposure but are not a global memory or CPU limit.

See the [security assessment](docs/security.md) for findings, verification limits and a recorded antivirus detection that was not pursued. Binaries are unsigned. Authenticode signing establishes publisher identity; it does not establish that a binary is safe or guarantee antivirus acceptance.
