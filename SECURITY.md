# Security Policy

## Supported Versions

Security fixes are applied to the latest released minor version and
`main`.

## Reporting a Vulnerability

Do **not** open a public GitHub issue for security vulnerabilities.

Instead, report vulnerabilities via:

- GitHub Security Advisories:
  <https://github.com/leidarljos/ljos/security/advisories/new>
- Email: [rgoswami@ieee.org](mailto:rgoswami@ieee.org)

Please include:

- A description of the vulnerability and affected component(s)
- Minimal reproduction steps or proof-of-concept
- Expected impact and any suggested mitigation

We aim to acknowledge reports within 48 hours and provide an initial
remediation plan within 7 days.

## Scope & Hygiene

- All GitHub Actions workflows are pinned to full commit SHAs.
- Dependencies are audited in CI via `cargo deny check`.
- Release archives are published with SHA-256 checksums and SLSA build
  provenance attestations (`actions/attest-build-provenance`).
