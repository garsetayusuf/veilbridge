# NEXT: the Veilbridge release loop (autonomous continuation)

Read this first, then continue the loop. Update this file at the end of every cycle.
If it says DONE at the top, do nothing and reply DONE.

## State (2026-12-20)

- Published release: **v0.7.3** (`a705c23`, CI + Release green, Linux x86_64/aarch64 assets).
- Local commit **bd2f360** is NOT pushed: it adds the missing `overview.requests` locale key
  (found in the box UI walk; all 8 locales, web checks green).
- Main box named `main` (Linux x86_64 Ubuntu 24.04): `veilbridge 0.7.3` installed,
  daemon + dashboard on 127.0.0.1:8666 running, managed hooks for all seven agents,
  `/home/user/veilbridge` is a clone of origin/main, `/home/user/vb-lab` is the working
  project, `/home/user/full-command-matrix.sh` (163 checks) and
  `/home/user/vb-gate-sweep.sh` (seven-agent gate) are ready.
- Box package was verified: command matrix 163/163, gate PASS zero waivers, the
  sanitizing Cursor gateway run with the real CLI (S01 Clean, 12/12), and most of the
  dashboard UI was walked in Chrome (setup, Overview, Secrets, Policies, Agents,
  Approvals approve, Status, Activity, Audit, Settings, Playground reveal both ways).
  One UI bug was found and fixed (bd2f360).

## Next cycle (do in order)

1. Release **v0.7.4** with bd2f360:
   - bump `[workspace.package] version` 0.7.3 -> 0.7.4 in `Cargo.toml` and the eight
     workspace packages in `Cargo.lock`;
   - add `## [0.7.4] - <date>` to `CHANGELOG.md` (Fixed: overview.requests label) and a
     matching section to `site/src/routes/changelog.tsx` (Latest badge) plus
     `site/src/lib/docs.ts` headings;
   - update current-version strings: `README.md` warning line, `crates/veilbridge/README.md`
     (three places), `site/src/routes/index.tsx`, `site/src/routes/docs.index.tsx`,
     `install.sh` and `DESIGN.md` examples;
   - run: `docker run --rm -v "$PWD:/src:ro" -v vb-cargo-target:/target -e CARGO_TARGET_DIR=/target -w /src rust:1-bookworm bash -c 'rustup component add clippy >/dev/null 2>&1; cargo test --workspace --locked && cargo clippy --workspace --all-targets --locked -- -D warnings && cargo doc --no-deps'`
   - web: `cd web && npm run typecheck && npm test && npm run build`
   - site: `cd site && npm run typecheck && npm run build`
   - only if all pass: commit, `git tag -a v0.7.4 -m v0.7.4`, push main and the tag,
     wait for the Release workflow (`gh run watch`), confirm the release assets.
2. Box retest (only after the release is published):
   - `veilbridge update` on the box (it updates itself from the release), restart the
     daemon and dashboard with `VEILBRIDGE_DASHBOARD_IDLE_SECS=86400
     VEILBRIDGE_DASHBOARD_MAX_SECS=259200`, reinstall managed hooks for the seven agents;
   - rerun `/home/user/full-command-matrix.sh` (edit its version checks to the new version),
     expect `SUMMARY pass=... fail=0`;
   - rerun `/home/user/vb-gate-sweep.sh`, expect `GATE: PASS`;
   - open the dashboard in Chrome and check the Overview now says "Requests".
3. Continue the UI walk that was not finished: Sessions, Doctor, the 8-language switch,
   the JSON dialogs (Sessions row, Activity "View JSON payload"), the Secrets tabs
   (Stored), the Policies 409 read-only state, and the Playground history/snippets.
   For each: navigate, snapshot, click what is interactive, and check the display.
4. Any bug found: write it under "Bugs" below with the page, expected/actual, fix it in
   a small commit with a test, release the next patch (repeat step 1), retest (step 2).
5. When a full cycle ends with no new bugs, set the first line to `DONE` and stop.

## Bugs

- (fixed in bd2f360) Overview rendered the raw key OVERVIEW.REQUESTS.

## Guardrails

- Never re-enable or touch M5/M6 network-sealing features.
- Never push a commit whose local tests fail; one concern per commit.
- Keep public claims no stronger than the test evidence; n/a and skipped cells are not passes.
- Never put a secret name or value in output, tests or fixtures (canaries only).
- Box calls are slow and billed: batch commands, test in Docker first.
- `docs/` is git-ignored locally; commit intended docs with `git add -f`.
- The repo's `cargo fmt --check` fails repo-wide at HEAD (pre-existing, no rustfmt config);
  do not mass-reformat.
- If a cycle cannot make progress (a blocker that needs the user), append it under
  "Blocked" and stop until the user returns.

## Blocked

- (none)
