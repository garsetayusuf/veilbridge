export interface Status {
  version: string
  uptime_secs: number
  secrets: number
  tokens: number
  requests: number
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

export interface HookInstallResponse {
  /** Whether hooks were written; the row refreshes /api/agents for the real state. */
  hooked: boolean
}

export interface HookUninstallResponse {
  removed: boolean
}

export interface AgentEntry {
  agent: string
  layer: 'managed' | 'user' | null
  problems: string[]
}

export interface AgentsResponse {
  agents: AgentEntry[]
}

export interface ActivityResponse {
  /** Sanitized "<unix> <agent> <event> <reason>" lines, newest first, at most 200. */
  lines: string[]
}

export interface Session {
  registered: boolean
  authenticated: boolean
  name: string | null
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
 * The daemon token, read once from the URL fragment when this module loads and kept in
 * memory only. Navigating drops the fragment, so the hash is never read again.
 */
let token: string | null =
  typeof window === 'undefined' ? null : new URLSearchParams(window.location.hash.slice(1)).get('token') || null

/** Forget the fragment token: the session cookie is the only credential left. */
export function clearToken(): void {
  token = null
}

async function request<T>(
  path: string,
  init?: { method?: string; body?: string; headers?: Record<string, string> },
): Promise<T> {
  const response = await fetch(path, {
    ...init,
    headers: { ...(token ? { authorization: `Bearer ${token}` } : {}), ...init?.headers },
  })

  const body = await response.text()

  if (!response.ok) {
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
    return JSON.parse(body) as T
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
export const getAgents = (): Promise<AgentsResponse> => getJson<AgentsResponse>('/api/agents')
export const getActivity = (): Promise<ActivityResponse> => getJson<ActivityResponse>('/api/activity')

export const installHooks = (agent: string): Promise<HookInstallResponse> =>
  writeJson<HookInstallResponse>('POST', '/api/hooks/install', { agent })
export const uninstallHooks = (agent: string): Promise<HookUninstallResponse> =>
  writeJson<HookUninstallResponse>('POST', '/api/hooks/uninstall', { agent })

export const addSecret = (input: AddSecretInput): Promise<AddSecretResponse> =>
  writeJson<AddSecretResponse>('POST', '/api/secrets/add', input)
export const importSecrets = (path: string): Promise<ImportSummary> =>
  writeJson<ImportSummary>('POST', '/api/secrets/import', { path })
export const discoverCandidates = (dir: string, includeHome: boolean): Promise<DiscoverResponse> =>
  getJson<DiscoverResponse>(`/api/discover?dir=${encodeURIComponent(dir)}&include_home=${includeHome}`)

export const getDisplayPolicy = (): Promise<DisplayPolicy> => getJson<DisplayPolicy>('/api/display-policy')
export const updateDisplayPolicy = (restore: RestoreInResponses): Promise<void> =>
  writeJson<void>('PUT', '/api/display-policy', { restore_in_responses: restore })

export const scanText = (text: string): Promise<ScanResponse> => writeJson<ScanResponse>('POST', '/api/scan', { text })
export const sanitizeText = (text: string, session?: string): Promise<SanitizeResponse> =>
  writeJson<SanitizeResponse>('POST', '/api/sanitize', { text, ...(session ? { session } : {}) })
export const changePassword = (current: string, next: string): Promise<void> =>
  writeJson<void>('PUT', '/api/account/password', { current, new: next })

export const getSession = (): Promise<Session> => getJson<Session>('/api/session')
export const setupAccount = (input: SetupInput): Promise<void> => writeJson<void>('POST', '/api/setup', input)
export const loginAccount = (input: LoginInput): Promise<void> => writeJson<void>('POST', '/api/login', input)
export const logoutAccount = (): Promise<void> => writeJson<void>('POST', '/api/logout')
