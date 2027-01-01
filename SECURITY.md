# Security

## Reporting a problem

Please report it privately through [a security advisory](https://github.com/eiei114/bloodmoon/security/advisories/new), not in a public issue. Say which program it is about (`bloodmoon-send`, `bloodmoon-view` or the launcher), the commit, and how to reproduce it.

This is a personal project with one maintainer, so there is no promised response time. Fixes go to `main`; older commits and packages are not patched.

## What to know before using it

- Whoever has the key file can see and control the Mac. Treat it like a password.
- Keep the UDP port (47810) off the open internet: use a LAN or Tailscale.
- The sender holds two strong macOS permissions, Screen Recording and Accessibility.
- Blood is pre-alpha, and nobody has audited bloodmoon.

What the key does and does not protect is in [docs/architecture.md](docs/architecture.md#what-the-key-protects). What runs outside Blood's checks is in [docs/native-code.md](docs/native-code.md).
