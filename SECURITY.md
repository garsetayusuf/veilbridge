# Security policy

Veilbridge keeps secrets away from AI agents on a local machine, so a report that it can be bypassed matters.

## Reporting

Do not open a public issue for a vulnerability. Use GitHub's private "Report a vulnerability" (Security Advisories) on this repository. Include what you found, the version (`veilbridge --version`), and a reproduction if you can.

## Supported versions

0.1.x receives fixes until further notice.

## In scope

- The daemon, IPC, vault, hooks, gateway, broker, egress proxy, MCP server and dashboard in this repository.
- Any way a secret that Veilbridge protects reaches an agent's context, a file, a log or another host without an explicit broker action.

## Out of scope

- Attacks that already need code execution as the same user: the vault assumes the account is not compromised.
- The agents Veilbridge integrates with, and vulnerabilities in their own code.

We answer as soon as we can, and credit reporters in the changelog unless they ask otherwise.
