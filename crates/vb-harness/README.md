# vb-harness

The canary harness: runs an agent through scripted scenarios, captures what leaves it (model requests through a local capture endpoint, other traffic through an egress proxy, and its transcripts), and scans all of it for the canaries from `vb-canary`.

```bash
vb-harness run --agent claude-code --out out/run
vb-harness scratch --out out/scratch
vb-harness serve --listen 127.0.0.1:8787 --dir out/captures
vb-harness egress --listen 127.0.0.1:8788 --dir out/egress
vb-harness mcp-server --manifest out/scratch/manifest.json
vb-harness scan --manifest out/scratch/manifest.json path/to/scan
```

`run` also measures Veilbridge itself: `--protect <veilbridge>` installs the hooks and starts a daemon holding the project's secrets, `--gateway <veilbridge>` routes model requests through the gateway, `--launch <veilbridge>` starts the agent through `veilbridge run`, and `--managed-hooks` measures a system-wide install instead of a user-level one.

Scenarios, agents and baselines live in `harness/` at the repository root; `harness/README.md` explains how they are defined and holds the results so far.
