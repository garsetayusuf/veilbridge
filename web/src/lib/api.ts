export interface Status {
  version: string
  uptime_secs: number
  secrets: number
  tokens: number
  requests: number
  /** Optional: newer daemons report these. */
  memory_rss_bytes?: number
  requests_failed?: number
  latency_ms_p50?: number
  latency_ms_p99?: number
  projects?: number
  vault_bytes?: number
}

export type DoctorLevel = 'ok' | 'warn' | 'problem' | 'info'

export interface DoctorLine {
  level: DoctorLevel
  what: string
  detail: string
  fix: string
}

export interface DoctorResponse {
  lines: DoctorLine[]
}

export interface SecretEntry {
  name: string
  class: string
  verdict: string
  reason: string
  sources: string[]
}

export interface SecretsResponse {
  secrets: SecretEntry[]
}

/** Metadata for a value the daemon holds - never the value itself. */
export interface TokenEntry {
  project: string
  entity_type: string
  class: string
  /** UNIX seconds, not a date string. */
  created_at: number
  revoked: boolean
}

export interface TokensResponse {
  tokens: TokenEntry[]
}

export type SecretClass = 'use_only' | 'reversible' | 'redact'

export interface AddSecretInput {
  name: string
  class: SecretClass
  value: string
}

export interface AddSecretResponse {
  name: string
  indexed: boolean
}

export interface RemoveSecretResponse {
  name: string
  removed: boolean
}

/** Counts keyed by the daemon's own field names - rendered as key/value rows. */
export type ImportSummary = Record<string, number | string>

export interface DiscoverCandidate {
  path: string
  kind: string
}

export interface DiscoverResponse {
  candidates: DiscoverCandidate[]
}

export type RestoreInResponses = 'never' | 'display_only'

export interface DisplayPolicy {
  restore_in_responses: RestoreInResponses
  /** default, display_file, user, managed or error */
  source: string
  /** False when a policy layer sets the key or the policy has errors. */
  editable: boolean
}

export interface Detection {
  start: number
  end: number
  /** known, pattern, high_entropy or pii. */
  kind: string
  /** The secret's name, the pattern id or the entropy rule - never a value. */
  detail: string
  confidence: number
  /** ISO 3166-1 alpha-2 for national personal data, "--" otherwise. */
  region: string
}

export interface ScanResponse {
  detections: Detection[]
}

export interface Replacement {
  start: number
  end: number
  placeholder: string
}

export interface SanitizeResponse {
  text: string
  replacements: Replacement[]
}

export interface DisplayResponse {
  text: string
  restored: number
}

export interface HookInstallResponse {
  /** Whether hooks were written; the row refreshes /api/agents for the real state. */
  hooked: boolean
}

export interface HookUninstallResponse {
  removed: boolean
}

/** One folder or file an agent uses, and where its location came from. */
export interface AgentPath {
  /** Absolute path; absent when the helper could not resolve it. */
  path?: string
  /** default, or env:<VARIABLE> when an environment variable moved it. */
  source?: string
  /** Why the path could not be resolved. */
  error?: string
}

export interface AgentEntry {
  agent: string
  layer: 'managed' | 'user' | null
  problems: string[]
  /** Whether the agent's MCP server entry is registered; newer daemons report it. */
  mcp?: boolean
  /** Whether the agent's instructions are in place; newer daemons report it. */
  instructions?: boolean
  /** The folders and files it uses, by kind: config, settings, mcp, instructions. */
  paths?: Record<string, AgentPath>
}

export interface AgentsResponse {
  agents: AgentEntry[]
}

/** Sanitized log lines, newest first: refusals, or audit events. */
export interface LinesResponse {
  lines: string[]
}

export interface Session {
  registered: boolean
  authenticated: boolean
  name: string | null
  /** Present when cookie-authenticated: kept in the CSRF singleton for writes. */
  csrf?: string
  /** Sent by newer daemons; the card shows an honest dash when absent. */
  email?: string | null
}

export interface SetupInput {
  name: string
  email: string
  password: string
}

export interface LoginInput {
  email: string
  password: string
}

export type ApiFailure = 'unauthorized' | 'forbidden' | 'offline' | 'unreachable' | 'error'

export class ApiError extends Error {
  readonly status: number

  constructor(status: number, message: string) {
    super(message)
    this.name = 'ApiError'
    this.status = status
  }
}

export function classifyError(error: unknown): ApiFailure {
  if (error instanceof ApiError) {
    if (error.status === 401) return 'unauthorized'
    // The dashboard's Host guard answers 403: a page on another origin tried the API.
    if (error.status === 403) return 'forbidden'
    if (error.status === 503) return 'offline'
    return 'error'
  }
  // fetch rejects with a TypeError when the dashboard itself cannot be reached
  if (error instanceof TypeError) return 'unreachable'
  return 'error'
}

/**
 * The fragment token, read once from the URL when this module loads. It is exchanged for
 * a session cookie at startup (see initSession) and never read from the hash again.
 */
let token: string | null =
  typeof window === 'undefined' ? null : new URLSearchParams(window.location.hash.slice(1)).get('token') || null

/** The CSRF token for cookie-authenticated writes; replaced whenever a response carries a new one. */
let csrf: string | null = null

/** Setup, login and the exchange each start a session with its own CSRF token. */
function rememberCsrf(value: unknown): void {
  if (typeof value !== 'object' || value === null || !('csrf' in value)) return
  const candidate = (value as { csrf?: unknown }).csrf
  if (typeof candidate === 'string' && candidate) csrf = candidate
}

/** Forget the credentials: the session cookie is the only one left. */
export function clearToken(): void {
  token = null
  csrf = null
}

let unauthorizedHandler: (() => void) | null = null

/** The app registers what to do when a session-authenticated call answers 401. */
export function setUnauthorizedHandler(handler: (() => void) | null): void {
  unauthorizedHandler = handler
}

/** Paths whose 401 means "wrong credentials", not "session expired". */
const credentialPaths = new Set(['/api/session/exchange', '/api/setup', '/api/login', '/api/account/password'])

/**
 * Exchange the fragment token for a session cookie and a CSRF token, once, before the app
 * renders. The fragment is removed from the address bar and the token stops being used as
 * a bearer. If the exchange is unavailable, the bearer fallback is kept.
 */
export async function initSession(): Promise<void> {
  if (!token) return
  const fragmentToken = token
  // The exchange itself must not present the fragment token as a bearer.
  token = null
  try {
    await request<{ csrf: string }>('/api/session/exchange', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ token: fragmentToken }),
    })
    removeFragment()
  } catch (error) {
    const unavailable =
      error instanceof TypeError ||
      (error instanceof ApiError && (error.status === 404 || error.status === 405 || error.status >= 500))
    if (unavailable) {
      // The server has no exchange (yet): keep the old bearer path working.
      token = fragmentToken
      return
    }
    // The token is spent or invalid; drop it and let the app ask for a sign-in.
    removeFragment()
  }
}

function removeFragment(): void {
  try {
    window.history.replaceState(window.history.state, '', window.location.pathname + window.location.search)
  } catch {
    // The address bar is cosmetic: a failed rewrite must not stop the app.
  }
}

async function request<T>(
  path: string,
  init?: { method?: string; body?: string; headers?: Record<string, string> },
): Promise<T> {
  const method = (init?.method ?? 'GET').toUpperCase()
  const response = await fetch(path, {
    ...init,
    headers: {
      ...(token ? { authorization: `Bearer ${token}` } : {}),
      ...(csrf && method !== 'GET' && method !== 'HEAD' ? { 'x-vb-csrf': csrf } : {}),
      ...init?.headers,
    },
  })

  const body = await response.text()

  if (!response.ok) {
    if (response.status === 401 && !credentialPaths.has(path)) unauthorizedHandler?.()
    let message = response.statusText || `Request failed with ${response.status}`
    if (body) {
      try {
        const parsed = JSON.parse(body) as { error?: string }
        if (parsed.error) message = parsed.error
      } catch {
        // not a JSON error body - keep the status text
      }
    }
    throw new ApiError(response.status, message)
  }

  if (!body) return undefined as T
  try {
    const parsed: unknown = JSON.parse(body)
    // One place for the CSRF token: exchange, setup and login all hand out a fresh one.
    rememberCsrf(parsed)
    return parsed as T
  } catch {
    throw new Error('The daemon returned a response that is not JSON.')
  }
}

const getJson = <T>(path: string): Promise<T> => request<T>(path)

const writeJson = <T>(method: 'POST' | 'PUT', path: string, body?: unknown): Promise<T> =>
  request<T>(path, {
    method,
    ...(body === undefined ? {} : { headers: { 'content-type': 'application/json' }, body: JSON.stringify(body) }),
  })

export const getStatus = (): Promise<Status> => getJson<Status>('/api/status')
export const getSecrets = (): Promise<SecretsResponse> => getJson<SecretsResponse>('/api/secrets')
export const getTokens = (project?: string): Promise<TokensResponse> =>
  getJson<TokensResponse>(`/api/tokens${project ? `?project=${encodeURIComponent(project)}` : ''}`)
export const getAgents = (): Promise<AgentsResponse> => getJson<AgentsResponse>('/api/agents')
/** Moves whenever something a page shows was changed, here or from the terminal. */
export const getChanges = (): Promise<{ revision: string }> => getJson<{ revision: string }>('/api/changes')
export const setMcp = (agent: string, on: boolean): Promise<{ changed: boolean }> =>
  writeJson<{ changed: boolean }>('POST', `/api/mcp/${on ? 'install' : 'uninstall'}`, { agent })
export const setInstructions = (agent: string, on: boolean): Promise<{ changed: boolean }> =>
  writeJson<{ changed: boolean }>('POST', `/api/instructions/${on ? 'install' : 'uninstall'}`, { agent })
export const getActivity = (): Promise<LinesResponse> => getJson<LinesResponse>('/api/activity')
export const getAudit = (): Promise<LinesResponse> => getJson<LinesResponse>('/api/audit?limit=200')
export const getDoctor = (): Promise<DoctorResponse> => getJson<DoctorResponse>('/api/doctor')

export const installHooks = (agent: string): Promise<HookInstallResponse> =>
  writeJson<HookInstallResponse>('POST', '/api/hooks/install', { agent })
export const uninstallHooks = (agent: string): Promise<HookUninstallResponse> =>
  writeJson<HookUninstallResponse>('POST', '/api/hooks/uninstall', { agent })
export const repairHooks = (agent: string): Promise<HookInstallResponse> =>
  writeJson<HookInstallResponse>('POST', '/api/hooks/repair', { agent })

export const addSecret = (input: AddSecretInput): Promise<AddSecretResponse> =>
  writeJson<AddSecretResponse>('POST', '/api/secrets/add', input)
export const removeSecret = (name: string): Promise<RemoveSecretResponse> =>
  writeJson<RemoveSecretResponse>('POST', '/api/secrets/remove', { name })
export const importSecrets = (path: string): Promise<ImportSummary> =>
  writeJson<ImportSummary>('POST', '/api/secrets/import', { path })
export const importSecretsContent = (name: string, content: string): Promise<ImportSummary> =>
  writeJson<ImportSummary>('POST', '/api/secrets/import-content', { name, content })
export const discoverCandidates = (dir: string, includeHome: boolean): Promise<DiscoverResponse> =>
  getJson<DiscoverResponse>(`/api/discover?dir=${encodeURIComponent(dir)}&include_home=${includeHome}`)

export type PolicySource = 'project' | 'user' | 'managed' | 'default'

export interface PolicyEntry {
  key: string
  /** A JSON value: string, number, boolean, array or object. */
  value: unknown
  source: PolicySource
  locked: boolean
}

export interface PolicyResponse {
  entries: PolicyEntry[]
  errors: string[]
}

export interface SessionEntry {
  session: string
  project: string
  /** UNIX seconds (a number); a date string is tolerated. */
  first_seen: number | string
  last_seen: number | string
  requests: number
}

export interface SessionsResponse {
  sessions: SessionEntry[]
}

export interface ApprovalView {
  id: number
  project: string
  session: string
  command: string
  /** Environment variable names only - never values. */
  env: string[]
  status: 'pending' | 'approved' | 'denied' | 'expired'
  /** UNIX seconds, not a date string. */
  created_at: number
}

export interface ApprovalsResponse {
  approvals: ApprovalView[]
}

export interface ApprovalData {
  id: number
  status: string
}

export const getPolicy = (project?: string): Promise<PolicyResponse> =>
  getJson<PolicyResponse>(`/api/policy${project ? `?project=${encodeURIComponent(project)}` : ''}`)
export const getSessions = (): Promise<SessionsResponse> => getJson<SessionsResponse>('/api/sessions')

export const getApprovals = (): Promise<ApprovalsResponse> => getJson<ApprovalsResponse>('/api/approvals')
export const decideApproval = (id: number, approve: boolean): Promise<ApprovalData> =>
  writeJson<ApprovalData>('POST', '/api/approvals/decide', { id, approve })

export const getDisplayPolicy = (): Promise<DisplayPolicy> => getJson<DisplayPolicy>('/api/display-policy')
export const updateDisplayPolicy = (restore: RestoreInResponses): Promise<void> =>
  writeJson<void>('PUT', '/api/display-policy', { restore_in_responses: restore })

export type StrictMode = 'off' | 'preferred' | 'required'

/** One editable policy key: its effective value, where it came from and whether it may be changed here. */
export interface PolicyKeyView<T> {
  value: T
  /** default, user or managed */
  source: string
  /** False when a managed layer sets the key or the policy has errors. */
  editable: boolean
}

export interface PolicySettings {
  strict: PolicyKeyView<StrictMode>
  egress_allow: PolicyKeyView<string[]>
  errors: string[]
}

export interface PolicySettingsInput {
  strict?: StrictMode
  egress_allow?: string[]
  /** A fresh confirmation of the account's password: every policy write needs one. */
  password: string
}

export const getPolicySettings = (): Promise<PolicySettings> => getJson<PolicySettings>('/api/policy-settings')
export const updatePolicySettings = (input: PolicySettingsInput): Promise<PolicySettings> =>
  writeJson<PolicySettings>('PUT', '/api/policy-settings', input)

export const scanText = (text: string): Promise<ScanResponse> => writeJson<ScanResponse>('POST', '/api/scan', { text })
export const sanitizeText = (text: string, session?: string): Promise<SanitizeResponse> =>
  writeJson<SanitizeResponse>('POST', '/api/sanitize', { text, ...(session ? { session } : {}) })
export const displayText = (text: string, session?: string): Promise<DisplayResponse> =>
  writeJson<DisplayResponse>('POST', '/api/display', { text, ...(session ? { session } : {}) })
export const changePassword = (current: string, next: string): Promise<void> =>
  writeJson<void>('PUT', '/api/account/password', { current, new: next })

export interface ServiceState {
  installed: boolean
  /** null or absent when the daemon cannot tell. */
  active?: boolean | null
  manager: string
}

export interface SettingsResponse {
  home: string
  version: string
  service: ServiceState
}

export const getSettings = (): Promise<SettingsResponse> => getJson<SettingsResponse>('/api/settings')
export const installService = (): Promise<void> => writeJson<void>('POST', '/api/service/install')
export const uninstallService = (): Promise<void> => writeJson<void>('POST', '/api/service/uninstall')

export const getSession = (): Promise<Session> => getJson<Session>('/api/session')
export const setupAccount = (input: SetupInput): Promise<void> => writeJson<void>('POST', '/api/setup', input)
export const loginAccount = (input: LoginInput): Promise<void> => writeJson<void>('POST', '/api/login', input)
export const logoutAccount = (): Promise<void> => writeJson<void>('POST', '/api/logout')
