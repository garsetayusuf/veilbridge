# vb-canary

Canary secrets for the Veilbridge verification harness: fake, unique, high-entropy values planted in a scratch project, and the search that finds them again in everything an agent sends out, in every encoding checked (raw, base64, hex, URL-encoded, JSON-escaped, truncated).

- `Canary`, `Placement`: a planted value, and where it lives in the scratch project.
- `ScratchProject`: builds the project files that carry the canaries, and the manifest that names them.
- `Signatures`, `Finding`: the search index over the canaries, and what it found, by canary ID and offset (never by echoing the value into a report).
- `Encoding`, `Needle`: the forms of a canary the scanner looks for.
- `rng`: a seeded generator (`VEILBRIDGE_SEED`) so a run can be reproduced.

Used by `vb-harness` to decide, scenario by scenario, what leaked where.
