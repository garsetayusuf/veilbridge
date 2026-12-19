# Veilbridge web dashboard

The local console served by the Veilbridge daemon. Vite + React + TypeScript, Tailwind v4, shadcn/ui-style primitives, TanStack Router and TanStack Query.

## Auth

One local account protects the console. The server sets an HttpOnly session cookie; the SPA just calls `fetch` (same-origin by default) and re-checks `GET /api/session` -> `{registered, authenticated, name, email, csrf}`.

- `registered: false` - the app shows `/setup` (name, email, password, confirm; validated inline) and posts `POST /api/setup`. The password must be at least 8 characters.
- `registered && !authenticated` - the app shows `/login` and posts `POST /api/login`; a 401 is reported generically ("Email or password is incorrect") because there is only one local account.
- Otherwise the console renders, with the account name and a log-out action (`POST /api/logout`) in the header.

The bearer token path still works: `veilbridge run` opens `http://127.0.0.1:<port>/#token=<hex>`. At startup the SPA POSTs that fragment token once to `/api/session/exchange`; the server sets the session cookie and returns a CSRF token, which the SPA keeps in memory and sends as `X-VB-CSRF` on every POST/PUT/DELETE. The fragment is then removed from the address bar and the token is never sent as a bearer again. If the exchange endpoint is unavailable, the old bearer path is kept as a fallback. No password or token is ever logged or persisted by the app.

The API is loopback-only and refuses any `Host` that is not `127.0.0.1:<port>` or `localhost:<port>` (DNS-rebinding guard). Every `/api/*` call needs either the API bearer token (printed once on its own line when the dashboard starts) or a live session cookie; only setup, login, the session probe and the launch-token exchange are open. Cookie-authenticated writes must be same-origin and carry the per-session CSRF token. Sessions expire (15 minutes idle, 8 hours absolute). Any 401 from a session-authenticated call shows "Your session expired. Sign in again." and routes to `/login`; a 401 from the login, setup or change-password forms stays on the form with its own message.

## Pages

- **Overview** - daemon status at a glance: version, uptime, secrets, tokens, requests, recent activity, agent protection count, and quick actions.
- **Secrets** - registered secrets and stored vault tokens in two tabs. Registered: names, classes, verdicts, reasons and sources; never a value. "Add secret" (name, class, value; the value is cleared from state once submitted), "Import from file" (path, plus discovery of candidate credential files under a directory with an optional home-folder scan), and a confirmed Remove action that posts `POST /api/secrets/remove`. Stored: token metadata by project, class and revoked status. Values are never shown.
- **Policies** - the display-only switch: whether reversible values are restored in responses (`never` / `display only`), written to the user's `~/.veilbridge/display-policy.toml`. Display-only restoration only puts reversible values on screen, never into the agent's context; secrets and redactions are never restored. A project file cannot opt in. When `restore_in_responses` is set explicitly by `policy.toml` or a managed policy file, the API reports the effective value, its source and `editable: false`, the switch is disabled and writes return 409. The fail-closed row is shown locked on. Below it, the **policy** section merges the layers for an optional project path (project `.veilbridge.toml` < user `<home>/policy.toml` < managed `/etc/veilbridge/policy.d/*.toml`) and shows each entry's value, source and lock state, with layer errors in a danger alert ("This policy has errors and must not be trusted"). Every policy key (`egress_allow`, `providers_allow`, `classes`, `mode`, `strict`, `restore_in_responses`) is enforced from the user and managed layers (fail closed; the project file never is). The effective-configuration card repeats the fail-closed and display-policy values.
- **Agents** - one row per agent: hook layer (system-wide / user-level / not installed), the problems the daemon reports, and actions - install hooks when none are installed, repair or uninstall (with a confirm) when they are user-level. Managed hooks are root-owned, take precedence over user-level hooks, and the row explains that user-level install/repair/uninstall cannot override them (with the root update and remove commands); user-level hook mutations through the API return 409 while managed hooks are active.
- **Activity** - recent refusals as sanitized `<unix> <agent> <event> <reason>` lines, newest first, at most 200. Refreshes every 5s while the tab is visible, with a text filter.
- **Sessions** - agent sessions the daemon has served: session id, project, first seen, last seen and request count, newest first, refreshed every 5s while the tab is visible. The daemon keeps these in memory only, bounded and never persisted. Metadata only: no conversation reveal from stored sessions (the Playground's display-only reveal is separate).
- **Approvals** - `human_only` restoration requests from the broker: id, status (pending, approved, denied, expired), command as submitted (normally placeholders), session, environment variable names (never values) and created time, refreshed every 3s while the tab is visible. Pending rows have Approve and Deny actions that post `{id, approve}` to `POST /api/approvals/decide`. No secret value is ever shown; requests survive a daemon restart in a private file (TTL 600 s, max 64, single-use, bound to the exact project/session/cwd/argv/env).
- **Playground** - paste text, choose Scan or Sanitize, and run (Ctrl/Cmd+Enter). Scan lists detections (kind, detail, region, confidence), never values; Sanitize shows the masked output with a copy button and the replacement count. On a sanitize result, "Show reversible values" posts the sanitized text and session to `POST /api/display` (`{text, session}` -> `{text, restored}`) and shows the returned text on screen only under the effective display policy; it honors policy class overrides and never restores secrets or redactions. Everything is checked locally by the daemon.
- **Audit** - auth events and refusals, newest first (200), refreshed every 10s while the tab is visible, with a text filter.
- **Status** - daemon metrics as they arrive: uptime and version, requests and failures, latency percentiles with a chart, memory, vault size, project/secret/token counts, and a per-agent hooks/MCP table.
- **Doctor** - the same checks as `veilbridge doctor`, with a fix for each problem, run again on demand.
- **Settings** - the local account (name, email), change-password (with the current password; ends every session), the daemon's home folder, the daemon version, and the boot service switch. The password is never shown back.

Every list has loading, empty and error states. Errors are named honestly: a 401 is "Unauthorized (token missing or wrong)", a 403 is "Forbidden" (the cross-origin Host guard), a 503 is "Daemon not running", and a network failure is "Dashboard unreachable" - never the other way around.

## API used

`GET /api/status`, `GET /api/secrets`, `GET /api/tokens`, `GET /api/policy?project=<path>`, `GET /api/sessions`, `GET /api/agents`, `GET /api/activity`, `GET /api/audit?limit=200`, `GET /api/doctor`, `GET /api/settings`, `GET /api/session`, `GET /api/discover?dir=<path>&include_home=<bool>`, `GET /api/display-policy`, `GET /api/approvals`; `POST /api/secrets/add`, `POST /api/secrets/remove`, `POST /api/secrets/import`, `POST /api/secrets/import-content`, `POST /api/scan`, `POST /api/sanitize`, `POST /api/display` (JSON `{text, session}` -> `{text, restored}`, daemon project `dashboard`, same auth/same-origin/CSRF rules as other writes), `POST /api/hooks/install`, `POST /api/hooks/uninstall`, `POST /api/hooks/repair`, `POST /api/service/install`, `POST /api/service/uninstall`, `POST /api/session/exchange`, `POST /api/setup`, `POST /api/login`, `POST /api/logout`, `POST /api/approvals/decide` (JSON `{id, approve}`); `PUT /api/display-policy`, `PUT /api/account/password`. `POST /api/approvals/decide` uses the same auth, same-origin and CSRF rules as the other dashboard writes.

## Build

npm runs in Docker from the repo root:

```sh
docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD/web:/app" -v vb-web-node-modules:/app/node_modules -v vb-site-npm-cache:/tmp/.npm -w /app node:22-bookworm-slim bash -c 'npm install'
docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD/web:/app" -v vb-web-node-modules:/app/node_modules -v vb-site-npm-cache:/tmp/.npm -w /app node:22-bookworm-slim bash -c 'npm run build'
```

The build writes `web/dist`, which `crates/veilbridge/build.rs` embeds in the binary; the Rust daemon serves it at `127.0.0.1:8666`. `npm run typecheck` checks types and `npm test` runs the unit tests.

`npm run dev` runs the Vite dev server with `/api` proxied to the daemon on `127.0.0.1:8666`.
