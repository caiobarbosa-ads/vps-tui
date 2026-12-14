# Security policy

vps-tui holds SSH access to your servers, so security reports get priority.

## Reporting a vulnerability

Please **do not open a public issue**. Use GitHub's private reporting instead:
[report a vulnerability](https://github.com/caiobarbosa-ads/vps-tui/security/advisories/new)
(**Security → Report a vulnerability** on this repository).

Include what you found, how to reproduce it and the version (`vps-tui --version`).
You should get an answer within a week.

**Português:** não abra issue pública; use o link acima para denunciar em privado. Pode escrever em português.

**Español:** no abras un issue público; usa el enlace de arriba para reportar en privado. Puedes escribir en español.

## Supported versions

Only the latest release gets fixes.

## What vps-tui promises

- Connects only to servers whose key is in `~/.ssh/known_hosts`, and refuses a changed key.
- Runs only read commands on the servers, never `sudo`.
- Validates anything that comes from a server before it goes into a command.
- Never writes passphrases or unlocked keys to disk.

Anything that breaks one of these is a vulnerability.
