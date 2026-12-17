# Veilbridge web dashboard

The local console served by the Veilbridge daemon. Vite + React + TypeScript, Tailwind v4, shadcn/ui-style primitives, TanStack Router and TanStack Query.

## Auth

One local account protects the console. The server sets an HttpOnly session cookie; the SPA just calls `fetch` (same-origin by default) and re-checks `GET /api/session` -> `{registered, authenticated, name}`.

- `registered: false` - the app shows `/setup` (name, email, password, confirm; validated inline) and posts `POST /api/setup`.
- `registered && !authenticated` - the app shows `/login` and posts `POST /api/login`; a 401 is reported generically ("Email or password is incorrect") because there is only one local account.
- Otherwise the console renders, with the account name and a log-out action (`POST /api/logout`) in the header.

The bearer token path still works: `veilbridge run` opens `http://127.0.0.1:<port>/#token=<hex>`. At startup the SPA POSTs that fragment token once to `/api/session/exchange`; the server sets the session cookie and returns a CSRF token, which the SPA keeps in memory and sends as `X-VB-CSRF` on every POST/PUT/DELETE. The fragment is then removed from the address bar and the token is never sent as a bearer again. If the exchange endpoint is unavailable, the old bearer path is kept as a fallback. No password or token is ever logged or persisted by the app.

Sessions expire (15 minutes idle, 8 hours absolute). Any 401 from a session-authenticated call shows "Your session expired. Sign in again." and routes to `/login`; a 401 from the login, setup or change-password forms stays on the form with its own message.

## Pages

- **Overview** - daemon status at a glance: version, uptime, secrets, tokens, requests.
- **Secrets** - names, classes, verdicts, reasons and sources. Never a value. "Add secret" (name, class, value; the value is cleared from state once submitted) and "Import from file" (path, plus discovery of candidate credential files under a directory with an optional home-folder scan).
- **Policies** - the display policy: whether reversible values are restored in responses (`never` / `display only`). Display-only restoration only puts reversible values on screen, never into the agent's context. The switch updates after the server answers, not optimistically.
- **Agents** - one row per agent: hook layer (system-wide / user-level / not installed), the problems the daemon reports, and actions - install hooks when none are installed, repair or uninstall (with a confirm) when they are user-level. Managed hooks are root-owned and only hint at the CLI command.
- **Audit** - auth events and refusals, newest first (200), refreshed every 10s while the tab is visible, with a text filter.
- **Activity** - recent refusals as sanitized `<unix> <agent> <event> <reason>` lines, newest first, at most 200. Refreshes every 5s while the tab is visible, with a text filter.
- **Playground** - paste text, choose Scan or Sanitize, and run (Ctrl/Cmd+Enter). Scan lists detections (kind, detail, region, confidence), never values; Sanitize shows the masked output with a copy button and the replacement count. Everything is checked locally by the daemon.
- **Settings** - the local account (name, email when the daemon reports it), the dashboard version, and a change-password card. A password change ends every session and sends you back to `/login`.

Every list has loading, empty and error states. Errors are named honestly: a 401 is "Unauthorized (token missing or wrong)", a 403 is "Forbidden" (the cross-origin Host guard), a 503 is "Daemon not running", and a network failure is "Dashboard unreachable" - never the other way around.

## API used

`GET /api/status`, `GET /api/secrets`, `GET /api/agents`, `GET /api/activity`, `GET /api/audit?limit=200`, `GET /api/session`, `GET /api/discover?dir=<path>&include_home=<bool>`, `GET /api/display-policy`; `POST /api/secrets/add`, `POST /api/secrets/import`, `POST /api/scan`, `POST /api/sanitize`, `POST /api/hooks/install`, `POST /api/hooks/uninstall`, `POST /api/hooks/repair`, `POST /api/session/exchange`, `POST /api/setup`, `POST /api/login`, `POST /api/logout`; `PUT /api/display-policy`, `PUT /api/account/password`.

## Build

npm runs in Docker from the repo root:

```sh
docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD/web:/app" -v vb-web-node-modules:/app/node_modules -v vb-site-npm-cache:/tmp/.npm -w /app node:22-bookworm-slim bash -c 'npm install'
docker run --rm -u "$(id -u):$(id -g)" -e HOME=/tmp -v "$PWD/web:/app" -v vb-web-node-modules:/app/node_modules -v vb-site-npm-cache:/tmp/.npm -w /app node:22-bookworm-slim bash -c 'npm run build'
```

The build writes `web/dist`, which the Rust daemon serves at `127.0.0.1:8666`. `npm run typecheck` checks types and `npm test` runs the unit tests.

`npm run dev` runs the Vite dev server with `/api` proxied to the daemon on `127.0.0.1:8666`.
