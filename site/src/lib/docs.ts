export const DOCS_PAGES = [
  {
    to: '/docs',
    label: 'Overview',
    title: 'What Veilbridge is',
    group: 'Getting started',
    snippet: 'What Veilbridge is, quick start and common questions.',
    headings: ['Quick start', 'Questions', 'Where to go next'],
  },
  {
    to: '/docs/agents',
    label: 'Agents',
    title: 'Agents',
    group: 'Guides',
    snippet: 'The seven supported agents and their integrations.',
    headings: [
      'Claude Code',
      'Codex',
      'Gemini CLI',
      'Copilot CLI',
      'Cursor',
      'OpenCode',
      'oh-my-pi',
      'The measured baseline',
      'What was not measured',
    ],
  },
  {
    to: '/docs/security',
    label: 'Security',
    title: 'Security',
    group: 'Guides',
    snippet: 'How the boundary works and its honest limits.',
    headings: ['The boundary', 'What it does not cover', 'Measured, not claimed'],
  },
  {
    to: '/docs/configuration',
    label: 'Configuration',
    title: 'Configuration',
    group: 'Guides',
    snippet: 'Home directory, hooks, MCP and skills, environment, policy, approvals, updates and status.',
    headings: [
      'Home directory',
      'Hook installs: user-level and managed',
      'MCP and skill registration',
      'Environment the launcher handles',
      'Transcript scrubbing',
      'Display-only restoration',
      'Policy layers',
      'Approvals',
      'Updating',
      'Status and diagnostics',
    ],
  },
  {
    to: '/docs/cli',
    label: 'CLI reference',
    title: 'CLI reference',
    group: 'Reference',
    snippet: 'Every command, agent ids, aliases and exit codes.',
    headings: [
      'Daemon and status',
      'Secrets',
      'Scanning and sanitizing',
      'Agents, hooks and launching',
      'MCP and skills',
      'Gateway, broker and egress',
      'Service and diagnostics',
      'Supported agents and aliases',
      'Exit codes',
    ],
  },
  {
    to: '/changelog',
    label: 'Changelog',
    title: 'Changelog',
    group: 'Reference',
    snippet: 'What has changed so far.',
    headings: ['v0.8.6', 'v0.8.5', 'v0.8.4', 'v0.8.3', 'v0.8.2', 'v0.8.1', 'v0.8.0', 'v0.7.8', 'v0.7.7', 'v0.7.6', 'v0.7.5', 'v0.7.4', 'v0.7.3', 'v0.7.2', 'v0.7.1', 'v0.7.0', 'v0.6.0', 'v0.5.0', 'v0.4.0', 'v0.3.0', 'v0.2.2', 'v0.2.1', 'v0.2.0', 'v0.1.0', 'v0.1.0-beta.1', 'v0.1.0-alpha.2', 'v0.1.0-alpha.1'],
  },
] as const

export const DOCS_GROUPS = ['Getting started', 'Guides', 'Reference'] as const

export function slugify(value: string) {
  return value
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, '-')
    .replace(/^-+|-+$/g, '')
}

export const AGENT_SECTIONS = [
  { id: 'claude-code', label: 'Claude Code' },
  { id: 'codex', label: 'Codex' },
  { id: 'gemini-cli', label: 'Gemini CLI' },
  { id: 'copilot-cli', label: 'Copilot CLI' },
  { id: 'cursor', label: 'Cursor' },
  { id: 'opencode', label: 'OpenCode' },
  { id: 'oh-my-pi', label: 'oh-my-pi' },
] as const
