# Security Policy — Mithrandir

## Supported Versions

Security fixes are released for the latest `main` branch and latest tagged release.

| Version | Supported |
|---|---|
| `1.7.x` | Yes |
| `< 1.7.0` | No (please upgrade) |

## Reporting a Vulnerability

Please **do not** disclose security vulnerabilities in public GitHub issues or pull requests.

Report vulnerabilities privately using **GitHub Private Vulnerability Reporting**:
- https://github.com/Antux912012/mithrandir/security/advisories/new

Please include:
- Affected version, distro/package format (`.deb`, `.rpm`, Flatpak, Snap, AUR, Nix)
- Minimal reproduction steps and expected impact
- Any relevant sanitized logs (do **not** attach passwords, tokens, or personal data)

## Response Timeline

- Acknowledgement: target within 7 days
- Triage & remediation: coordinated disclosure; reporters credited unless anonymity is requested
- This project does not offer a paid bug bounty program.

## Security & Privilege Model

- Unprivileged by default; privileged actions (`sysctl`, firewall, DNS, power rules) require explicit user initiation and Polkit authentication.
- Destructive cleanup operations guard critical OS paths and respect sandbox boundaries.
- Zero automatic telemetry or remote command execution.
- Opt-in AI features require explicit user configuration and command confirmation before executing proposed commands.
