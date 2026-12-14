# Security Policy

## Supported Versions

Only the latest release on macOS Apple Silicon (`arm64`) is supported with security fixes.

## Reporting a Vulnerability

Please **do not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities privately via GitHub Security Advisories on
[anclav-dev/anclav](https://github.com/anclav-dev/anclav/security/advisories/new).

Include as much detail as possible to help reproduce and verify the issue:

- Affected version (`anclav --version`) and macOS version
- Steps to reproduce or a minimal proof of concept
- Potential security impact (e.g., host-guest isolation boundary, proxy/exit fail-closed bypass, secret store exposure, sandbox escape)

## Scope Highlights

Security-sensitive boundaries in `anclav` include:

- **VM isolation & network fail-closed boundary:** guest VMs run over `libkrun` / Hypervisor.framework with an isolated user-space network stack (`crates/net`); profiles with an exit configured must not fall back to the host network when the exit is down.
- **Secret storage:** local secrets are encrypted with `XChaCha20-Poly1305` (`vault.enc`) under a single macOS Keychain master key (`anclav.vault`), or delegated to 1Password / Bitwarden.
- **Host build bridge (`anclav host-build`):** host-side builds run inside a macOS Seatbelt sandbox with path and environment redaction.
- **Release verification:** every GitHub Release ships `SHA256SUMS.txt`; always verify checksums before removing macOS quarantine attributes.
