import { useState, type FormEvent } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { FileUp, KeyRound, Plus, Search } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { PaginationBar } from '@/components/pagination-bar'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { EmptyState } from '@/components/ui/empty-state'
import { Dialog } from '@/components/ui/dialog'
import { Field } from '@/components/ui/field'
import { Input } from '@/components/ui/input'
import { Label } from '@/components/ui/label'
import { Select } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import {
  addSecret,
  discoverCandidates,
  getSecrets,
  getTokens,
  importSecrets,
  type AddSecretInput,
  type SecretClass,
} from '@/lib/api'
import { usePagination } from '@/lib/pagination'
import { toastError } from '@/lib/toast'
import i18n from '@/lib/i18n'
import { cn } from '@/lib/utils'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const verdictTones: Record<string, Tone> = {
  protected: 'success',
  blocked: 'danger',
  withheld: 'warning',
}

type SecretsTab = 'registered' | 'stored'

function SecretsPage() {
  const [tab, setTab] = useState<SecretsTab>('registered')
  const [addOpen, setAddOpen] = useState(false)
  const [importOpen, setImportOpen] = useState(false)

  return (
    <div className="space-y-6">
      <PageHeader
        page="/secrets"
        actions={
          tab === 'registered' ? (
            <>
              <Button variant="outline" onClick={() => setImportOpen(true)}>
                <FileUp aria-hidden="true" />
                Import from file
              </Button>
              <Button onClick={() => setAddOpen(true)}>
                <Plus aria-hidden="true" />
                Add secret
              </Button>
            </>
          ) : undefined
        }
      />

      <div className="space-y-3">
        <TabList
          label="Secret lists"
          value={tab}
          onChange={setTab}
          tabs={[
            { value: 'registered', label: 'Registered' },
            { value: 'stored', label: 'Stored' },
          ]}
        />
        <p className="text-xs text-muted-foreground">
          Values are never shown - only names and metadata. The daemon has no endpoint that returns a value.
        </p>
      </div>

      <div role="tabpanel" id={`panel-${tab}`} aria-labelledby={`tab-${tab}`}>
        {tab === 'registered' ? <RegisteredPanel onAdd={() => setAddOpen(true)} /> : <StoredPanel />}
      </div>

      <AddSecretDialog open={addOpen} onClose={() => setAddOpen(false)} />
      <ImportDialog open={importOpen} onClose={() => setImportOpen(false)} />
    </div>
  )
}

function TabList<T extends string>({
  label,
  value,
  tabs,
  onChange,
}: {
  label: string
  value: T
  tabs: Array<{ value: T; label: string }>
  onChange: (value: T) => void
}) {
  return (
    <div role="tablist" aria-label={label} className="flex gap-1 border-b border-border">
      {tabs.map((tab) => (
        <button
          key={tab.value}
          type="button"
          role="tab"
          id={`tab-${tab.value}`}
          aria-selected={value === tab.value}
          aria-controls={`panel-${tab.value}`}
          tabIndex={value === tab.value ? 0 : -1}
          onClick={() => onChange(tab.value)}
          onKeyDown={(event) => {
            if (event.key !== 'ArrowRight' && event.key !== 'ArrowLeft') return
            event.preventDefault()
            const index = tabs.findIndex((item) => item.value === value)
            const next = (index + (event.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length
            onChange(tabs[next].value)
            document.getElementById(`tab-${tabs[next].value}`)?.focus()
          }}
          className={cn(
            '-mb-px h-9 border-b-2 px-3 text-sm font-medium transition-colors duration-150',
            value === tab.value
              ? 'border-primary text-foreground'
              : 'border-transparent text-muted-foreground hover:text-foreground',
          )}
        >
          {tab.label}
        </button>
      ))}
    </div>
  )
}

function RegisteredPanel({ onAdd }: { onAdd: () => void }) {
  const [search, setSearch] = useState('')
  const [secretClass, setSecretClass] = useState('all')
  const [pageSize, setPageSize] = useState(20)

  const query = useQuery({
    queryKey: ['secrets'],
    queryFn: getSecrets,
    retry: false,
    refetchInterval: 15_000,
  })

  const secrets = query.data?.secrets ?? []
  const classes = [...new Set(secrets.map((secret) => secret.class))].sort()
  const needle = search.trim().toLowerCase()
  const shown = secrets.filter((secret) => {
    if (secretClass !== 'all' && secret.class !== secretClass) return false
    if (!needle) return true
    return [secret.name, secret.class, secret.reason, ...secret.sources].join(' ').toLowerCase().includes(needle)
  })
  const pagination = usePagination(shown.length, pageSize, `${search}|${secretClass}`)
  const rows = shown.slice(pagination.start, pagination.end)

  return (
    <Card className="overflow-hidden">
      {query.isPending ? (
        <LoadingRows label="secrets" />
      ) : !query.data ? (
        <ErrorState error={query.error} subject="secrets" onRetry={() => void query.refetch()} />
      ) : secrets.length === 0 ? (
        <EmptyState
          icon={<KeyRound className="size-5 text-muted-foreground" aria-hidden="true" />}
          title={i18n.t('secrets.emptyTitle')}
          body="Add one or import a .env file - secrets appear here by name, never by value."
          action={<Button onClick={onAdd}>{i18n.t('secrets.addSecret')}</Button>}
        />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2 border-b border-border px-4 py-3">
            <SearchInput
              value={search}
              onChange={setSearch}
              label={i18n.t('secrets.searchRegistered')}
              placeholder={i18n.t('secrets.searchPlaceholder')}
            />
            {classes.length > 0 ? (
              <Select
                aria-label={i18n.t('common.filterByClass')}
                className="h-9 w-auto min-w-32"
                value={secretClass}
                onChange={(event) => setSecretClass(event.target.value)}
              >
                <option value="all">{i18n.t('secrets.allClasses')}</option>
                {classes.map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </Select>
            ) : null}
            <p className="text-[13px] text-muted-foreground">
              {shown.length} of {secrets.length}
            </p>
          </div>

          {shown.length === 0 ? (
            <PanelNoMatch
              onClear={() => {
                setSearch('')
                setSecretClass('all')
              }}
            />
          ) : (
            <>
              <Table className="min-w-[720px]">
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{i18n.t('secrets.name')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.class')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.verdict')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.reason')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.sources')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {rows.map((secret) => (
                    <TableRow key={secret.name} className="group h-12 hover:bg-surface-raised">
                      <TableCell className="sticky left-0 z-10 bg-card px-4 font-mono text-[13px] group-hover:bg-surface-raised">
                        {secret.name}
                      </TableCell>
                      <TableCell className="px-4 font-mono text-[13px] text-muted-foreground">{secret.class}</TableCell>
                      <TableCell className="px-4">
                        <StatusBadge tone={verdictTones[secret.verdict.toLowerCase()] ?? 'neutral'}>
                          {secret.verdict}
                        </StatusBadge>
                      </TableCell>
                      <TableCell className="max-w-72 px-4 text-[13px] whitespace-normal text-muted-foreground">
                        {secret.reason}
                      </TableCell>
                      <TableCell className="px-4 font-mono text-[13px] text-muted-foreground">
                        {secret.sources.length > 0 ? secret.sources.join(', ') : 'none'}
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
              <PaginationBar
                total={shown.length}
                pagination={pagination}
                pageSize={pageSize}
                onPageSizeChange={setPageSize}
              />
            </>
          )}
        </>
      )}
    </Card>
  )
}

function StoredPanel() {
  const [project, setProject] = useState('all')
  const [search, setSearch] = useState('')
  const [tokenClass, setTokenClass] = useState('all')
  const [status, setStatus] = useState('all')
  const [pageSize, setPageSize] = useState(20)

  const query = useQuery({
    queryKey: ['tokens'],
    queryFn: () => getTokens(),
    retry: false,
    refetchInterval: 15_000,
  })

  const tokens = query.data?.tokens ?? []
  const projects = [...new Set(tokens.map((token) => token.project))].sort()
  const classes = [...new Set(tokens.map((token) => token.class))].sort()
  const needle = search.trim().toLowerCase()
  const shown = tokens.filter((token) => {
    if (project !== 'all' && token.project !== project) return false
    if (tokenClass !== 'all' && token.class !== tokenClass) return false
    if (status !== 'all' && (status === 'revoked') !== token.revoked) return false
    if (!needle) return true
    return [token.project, token.entity_type, token.class].join(' ').toLowerCase().includes(needle)
  })
  const pagination = usePagination(shown.length, pageSize, `${project}|${search}|${tokenClass}|${status}`)
  const rows = shown.slice(pagination.start, pagination.end)

  const clear = () => {
    setProject('all')
    setSearch('')
    setTokenClass('all')
    setStatus('all')
  }

  return (
    <Card className="overflow-hidden">
      {query.isPending ? (
        <LoadingRows label="stored tokens" />
      ) : !query.data ? (
        <ErrorState error={query.error} subject="stored tokens" onRetry={() => void query.refetch()} />
      ) : tokens.length === 0 ? (
        <EmptyState
          icon={<KeyRound className="size-5 text-muted-foreground" aria-hidden="true" />}
          title={i18n.t('secrets.noTokensTitle')}
          body="Tokens appear here after an agent runs through Veilbridge - metadata only, never a value."
          action={
            <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
              Refresh
            </Button>
          }
        />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2 border-b border-border px-4 py-3">
            <SearchInput value={search} onChange={setSearch} label={i18n.t('secrets.searchTokens')} placeholder={i18n.t('secrets.searchTokensPlaceholder')} />
            {projects.length > 0 ? (
              <Select
                aria-label={i18n.t('common.filterByProject')}
                className="h-9 w-auto min-w-32"
                value={project}
                onChange={(event) => setProject(event.target.value)}
              >
                <option value="all">{i18n.t('secrets.allProjects')}</option>
                {projects.map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </Select>
            ) : null}
            {classes.length > 0 ? (
              <Select
                aria-label={i18n.t('common.filterByClass')}
                className="h-9 w-auto min-w-32"
                value={tokenClass}
                onChange={(event) => setTokenClass(event.target.value)}
              >
                <option value="all">{i18n.t('secrets.allClasses')}</option>
                {classes.map((value) => (
                  <option key={value} value={value}>
                    {value}
                  </option>
                ))}
              </Select>
            ) : null}
            <Select
              aria-label={i18n.t('common.filterByStatus')}
              className="h-9 w-auto min-w-28"
              value={status}
              onChange={(event) => setStatus(event.target.value)}
            >
              <option value="all">{i18n.t('secrets.allStatuses')}</option>
              <option value="live">{i18n.t('secrets.live')}</option>
              <option value="revoked">{i18n.t('secrets.revoked')}</option>
            </Select>
            <p className="text-[13px] text-muted-foreground">
              {shown.length} of {tokens.length}
            </p>
          </div>

              {shown.length === 0 ? (
                <PanelNoMatch onClear={clear} />
              ) : (
                <>
                  <p className="border-b border-border px-4 py-2 text-xs text-muted-foreground">
                    The daemon keeps the 10,000 newest rows. Use the project filter to narrow the list.
                  </p>
                  <Table className="min-w-[720px]">
                <TableHeader>
                  <TableRow className="hover:bg-transparent">
                    <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>{i18n.t('secrets.project')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.entity')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.class')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.created')}</TableHead>
                    <TableHead className={headClass}>{i18n.t('secrets.status')}</TableHead>
                  </TableRow>
                </TableHeader>
                <TableBody>
                  {rows.map((token, index) => (
                    <TableRow key={`${token.project}-${token.entity_type}-${index}`} className="h-12 hover:bg-surface-raised">
                      <TableCell className="px-4">
                        {index === 0 || rows[index - 1]?.project !== token.project ? (
                          <span className="rounded-sm border border-border bg-surface-raised px-1.5 py-0.5 font-mono text-xs">
                            {token.project}
                          </span>
                        ) : null}
                      </TableCell>
                      <TableCell className="px-4 font-mono text-[13px]">{token.entity_type}</TableCell>
                      <TableCell className="px-4 font-mono text-[13px] text-muted-foreground">{token.class}</TableCell>
                      <TableCell className="px-4">
                        <CreatedAt unix={token.created_at} />
                      </TableCell>
                      <TableCell className="px-4">
                        <StatusBadge tone={token.revoked ? 'danger' : 'success'}>
                          {token.revoked ? 'revoked' : 'live'}
                        </StatusBadge>
                      </TableCell>
                    </TableRow>
                  ))}
                </TableBody>
              </Table>
              <PaginationBar
                total={shown.length}
                pagination={pagination}
                pageSize={pageSize}
                onPageSizeChange={setPageSize}
              />
            </>
          )}
        </>
      )}
    </Card>
  )
}

function SearchInput({
  value,
  onChange,
  label,
  placeholder,
}: {
  value: string
  onChange: (value: string) => void
  label: string
  placeholder: string
}) {
  return (
    <div className="relative w-full max-w-sm">
      <Search
        aria-hidden="true"
        className="pointer-events-none absolute top-1/2 left-3 size-4 -translate-y-1/2 text-faint"
      />
      <Input
        aria-label={label}
        placeholder={placeholder}
        className="pl-9"
        value={value}
        onChange={(event) => onChange(event.target.value)}
      />
    </div>
  )
}

function CreatedAt({ unix }: { unix: number }) {
  const when = new Date(unix * 1000)

  return (
    <div className="leading-tight">
      <p className="font-mono text-xs text-muted-foreground">{when.toLocaleString()}</p>
      <p className="text-xs text-faint">{relativeTime(when)}</p>
    </div>
  )
}

function relativeTime(when: Date): string {
  const seconds = Math.round((Date.now() - when.getTime()) / 1000)
  if (seconds < 60) return 'just now'
  const minutes = Math.round(seconds / 60)
  if (minutes < 60) return `${minutes} min ago`
  const hours = Math.round(minutes / 60)
  if (hours < 24) return `${hours} h ago`
  return `${Math.round(hours / 24)} d ago`
}

function PanelNoMatch({ onClear }: { onClear: () => void }) {
  return (
    <EmptyState
      icon={<Search className="size-5 text-muted-foreground" aria-hidden="true" />}
      title={i18n.t('common.noMatches')}
      body="Nothing here matches the current filters."
      action={
        <Button variant="outline" size="sm" onClick={onClear}>
          Clear filters
        </Button>
      }
    />
  )
}

const secretClasses: Record<SecretClass, { label: string; explanation: string }> = {
  use_only: { label: 'use only', explanation: 'The agent can use it, but it is never put back into a response.' },
  reversible: {
    label: 'reversible',
    explanation: 'Can be restored on screen when the display policy allows it - never into the agent context.',
  },
  redact: { label: 'redact', explanation: 'Always removed from responses and never restored.' },
}

function AddSecretDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const client = useQueryClient()
  const [name, setName] = useState('')
  const [secretClass, setSecretClass] = useState<SecretClass>('use_only')
  const [value, setValue] = useState('')
  const [submitted, setSubmitted] = useState(false)

  const clear = () => {
    setName('')
    setSecretClass('use_only')
    setValue('')
    setSubmitted(false)
  }

  const add = useMutation({
    mutationFn: (input: AddSecretInput) => addSecret(input),
    // The value must not outlive this dialog in the mutation cache either.
    gcTime: 0,
    onSuccess: () => {
      toast.success(i18n.t('toast.secretAdded'))
      clear()
      onClose()
      return client.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (error) => toastError(error),
  })

  const close = () => {
    clear()
    add.reset()
    onClose()
  }

  const errors = {
    name: name.trim() ? '' : 'Name is required.',
    value: value ? '' : 'Value is required.',
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (errors.name || errors.value) return
    add.mutate({ name: name.trim(), class: secretClass, value })
  }

  return (
    <Dialog
      open={open}
      onClose={close}
      title={i18n.t('secrets.addSecret')}
      description="The value goes to the local vault and is never shown again."
    >
      <form className="space-y-4" onSubmit={submit} noValidate>
        <Field
          id="secret-name"
          label="Name"
          className="font-mono"
          placeholder="OPENAI_API_KEY"
          autoComplete="off"
          value={name}
          onChange={(event) => setName(event.target.value)}
          error={submitted ? errors.name : ''}
        />
        <div className="space-y-1.5">
          <Label htmlFor="secret-class">{i18n.t('secrets.class')}</Label>
          <Select
            id="secret-class"
            value={secretClass}
            onChange={(event) => setSecretClass(event.target.value as SecretClass)}
          >
            {(Object.keys(secretClasses) as SecretClass[]).map((key) => (
              <option key={key} value={key}>
                {secretClasses[key].label}
              </option>
            ))}
          </Select>
          <p className="text-xs text-muted-foreground">{secretClasses[secretClass].explanation}</p>
        </div>
        <Field
          id="secret-value"
          label="Value"
          type="password"
          placeholder={i18n.t('secrets.valuePlaceholder')}
          autoComplete="off"
          value={value}
          onChange={(event) => setValue(event.target.value)}
          hint="Read once and stored encrypted. It is never shown again."
          error={submitted ? errors.value : ''}
        />
        <div className="flex justify-end gap-2 pt-2">
          <Button type="button" variant="outline" onClick={close}>
            Cancel
          </Button>
          <Button type="submit" loading={add.isPending}>
            {add.isPending ? 'Adding...' : 'Add secret'}
          </Button>
        </div>
      </form>
    </Dialog>
  )
}

function ImportDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const client = useQueryClient()
  const [path, setPath] = useState('')
  const [dir, setDir] = useState('')
  const [includeHome, setIncludeHome] = useState(false)
  const [submitted, setSubmitted] = useState(false)

  const discover = useMutation({
    mutationFn: ({ dir, includeHome }: { dir: string; includeHome: boolean }) => discoverCandidates(dir, includeHome),
    onError: (error) => toastError(error),
  })

  const importFile = useMutation({
    mutationFn: (path: string) => importSecrets(path),
    onSuccess: () => {
      toast.success(i18n.t('toast.importFinished'))
      return client.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (error) => toastError(error),
  })

  const clear = () => {
    setPath('')
    setDir('')
    setIncludeHome(false)
    setSubmitted(false)
  }

  const close = () => {
    clear()
    discover.reset()
    importFile.reset()
    onClose()
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    setSubmitted(true)
    if (!path.trim()) return
    importFile.mutate(path.trim())
  }

  return (
    <Dialog
      open={open}
      onClose={close}
      title={i18n.t('secrets.importTitle')}
      description="Read a .env or credential file into the vault. Values are stored, never displayed."
      className="max-w-[640px]"
    >
      <form className="space-y-4" onSubmit={submit} noValidate>
        <Field
          id="import-path"
          label="Path"
          className="font-mono"
          placeholder="~/project/.env"
          autoComplete="off"
          value={path}
          onChange={(event) => setPath(event.target.value)}
          error={submitted && !path.trim() ? 'Path is required.' : ''}
        />

        <div className="space-y-3 rounded-md border border-border p-3">
          <p className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
            Discover credential files
          </p>
          <Field
            id="discover-dir"
            label="Directory"
            className="font-mono"
            placeholder="~/project"
            autoComplete="off"
            value={dir}
            onChange={(event) => setDir(event.target.value)}
          />
          <div className="flex flex-wrap items-center justify-between gap-3">
            <div className="flex items-center gap-2">
              <Switch id="include-home" checked={includeHome} onCheckedChange={setIncludeHome} />
              <Label htmlFor="include-home">{i18n.t('secrets.includeHome')}</Label>
            </div>
            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => discover.mutate({ dir: dir.trim(), includeHome })}
              disabled={!dir.trim()}
              loading={discover.isPending}
            >
              {discover.isPending ? 'Discovering...' : 'Discover'}
            </Button>
          </div>

          {discover.data ? (
            discover.data.candidates.length === 0 ? (
              <p className="text-[13px] text-muted-foreground">
                No candidate credential files under {discover.variables?.dir}.
              </p>
            ) : (
              <ul className="max-h-52 space-y-1 overflow-y-auto rounded-md border border-border bg-background p-1">
                {discover.data.candidates.map((candidate) => (
                  <li key={`${candidate.path}-${candidate.kind}`}>
                    <button
                      type="button"
                      title={candidate.path}
                      onClick={() => setPath(candidate.path)}
                      className="flex w-full items-center justify-between gap-3 rounded-sm px-2 py-1.5 text-left transition-colors hover:bg-surface-hover"
                    >
                      <span className="truncate font-mono text-xs text-foreground">{candidate.path}</span>
                      <StatusBadge tone="neutral">{candidate.kind}</StatusBadge>
                    </button>
                  </li>
                ))}
              </ul>
            )
          ) : null}
        </div>

        {importFile.data ? <ImportSummaryAlert summary={importFile.data} /> : null}

        <div className="flex justify-end gap-2 pt-2">
          <Button type="button" variant="outline" onClick={close}>
            {importFile.isSuccess ? 'Done' : 'Cancel'}
          </Button>
          {importFile.isSuccess ? null : (
            <Button type="submit" loading={importFile.isPending}>
              {importFile.isPending ? 'Importing...' : 'Import'}
            </Button>
          )}
        </div>
      </form>
    </Dialog>
  )
}

function ImportSummaryAlert({ summary }: { summary: Record<string, number | string> }) {
  const entries = Object.entries(summary)

  return (
    <Alert tone="success" title={i18n.t('toast.importFinished')}>
      {entries.length === 0 ? (
        <p>{i18n.t('secrets.importedFile')}</p>
      ) : (
        <dl className="space-y-0.5 font-mono text-xs">
          {entries.map(([key, count]) => (
            <div key={key} className="flex justify-between gap-6">
              <dt className="text-muted-foreground">{key}</dt>
              <dd className="tabular-nums">{String(count)}</dd>
            </div>
          ))}
        </dl>
      )}
    </Alert>
  )
}

export { SecretsPage }
