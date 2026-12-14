# Security Policy

## Reporting a Vulnerability

If you discover a security vulnerability in `anclav` (CLI, microVM engine, or desktop app, including VM isolation bypasses, network exit leaks, vsock/RAM credential handling issues, or host privilege escalation), please **do not** open a public GitHub issue.

Instead, report it privately using **GitHub Security Advisories** on this repository (`Security` -> `Advisories` -> `Report a vulnerability`).

Please include:

- A clear description of the issue and affected component
- Steps to reproduce or a minimal proof of concept
- Affected version and host operating system
- Any suggested mitigation if known

## Security Model Reference

For details on microVM isolation, fail-closed networking, RAM-only credential loading, and trust boundaries, see **[docs.anclav.sh/security-model](https://docs.anclav.sh/security-model)**.
