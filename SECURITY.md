# Security policy

Veilbridge keeps secrets away from AI agents on a local machine, so a report that it can be bypassed matters.

## Reporting

Do not open a public issue for a vulnerability. Use GitHub's private "Report a vulnerability" (Security Advisories) on this repository. Include what you found, the version (`veilbridge --version`), and a reproduction if you can.

## Supported versions

The `0.1.x` line receives fixes until further notice. `0.1.0` is the first stable release (after the `0.1.0-alpha.1`, `alpha.2` and `beta.1` pre-releases); while the project is in alpha and beta, fixes target the latest published pre-release and `main`. Pre-releases are early development builds and should not be used with real secrets yet.

## In scope

- The daemon, IPC, vault, hooks, gateway, broker, egress proxy, MCP server and dashboard in this repository.
- Any way a secret that Veilbridge protects reaches an agent's context, a file, a log or another host without an explicit broker action.

## Out of scope

- Attacks that already need code execution as the same user: the vault assumes the account is not compromised.
- The agents Veilbridge integrates with, and vulnerabilities in their own code.

We answer as soon as we can, and credit reporters in the changelog unless they ask otherwise.
