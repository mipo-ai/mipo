# Security Policy

## Reporting a Vulnerability

Please do **not** file public GitHub issues for security vulnerabilities (especially memory vault encryption, MCP local loopback authorization, or `.mipoapp` sandbox / sidecar isolation bypasses).

Report vulnerabilities privately via GitHub Private Vulnerability Reporting in `mipo-ai/mipo` or contact the maintainers through the security contact listed in the release notes.

## Plugin Runtime Security Guarantees

- **Strict Sidecar Environment Allowlist**: Local plugins and sidecars do not inherit arbitrary user environment variables (`AWS_*`, `GITHUB_TOKEN`, SSH keys, AI provider keys, or MIPO session/license tokens).
- **5-Tier Trust & SHA-256 Binding**: Third-party native executables require explicit user approval tied to the binary's SHA-256 digest and re-verification if modified.
- **Canonical Containment**: Per-app data directories reject `../` traversal and symlink escapes outside their sandboxed root.
