# Security policy

Security fixes go into the newest 1.x version. Glint has no security certification.

Report suspected vulnerabilities privately with [Report a vulnerability](https://github.com/cheng0810/glint/security/advisories/new) on GitHub, not in a public issue. Include the version, reproduction steps and impact. Do not post personal photos, credentials or malicious samples in public issues. Ask before sending a sample.

Glint has no background service. It goes online only for updates: at most once a day it asks GitHub over HTTPS for the newest version, which shows GitHub the IP address and nothing about photos, and **Check for updates** in the settings turns this off. An update is downloaded only when the user asks for it, must match the SHA-256 published with the release, and is checked again before it is installed. That protects against damaged downloads, not against a compromised release. Opening a network path can still cause Windows to access that location. Image and metadata parsers run inside the application process; they are not sandboxed. Allocation and input limits reduce exposure but are not a global memory or CPU limit.

See the [security assessment](docs/security.md) for findings, verification limits and a recorded antivirus detection that was not pursued. Binaries are unsigned. Authenticode signing establishes publisher identity; it does not establish that a binary is safe or guarantee antivirus acceptance.
