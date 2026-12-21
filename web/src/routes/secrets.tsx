import { useRef, useState, type DragEvent, type FormEvent } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { FileUp, KeyRound, MoreHorizontal, Plus, Search, Trash2 } from 'lucide-react'
import { toast } from 'sonner'

import { PageHeader } from '@/components/page-header'
import { PaginationBar } from '@/components/pagination-bar'
import { ErrorState, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button, buttonVariants } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { EmptyState } from '@/components/ui/empty-state'
import { Dialog } from '@/components/ui/dialog'
import { DropdownMenu, DropdownMenuContent, DropdownMenuItem, DropdownMenuTrigger } from '@/components/ui/dropdown-menu'
import { Field } from '@/components/ui/field'
import { Label } from '@/components/ui/label'
import { Select, SelectContent, SelectItem, SelectTrigger, SelectValue } from '@/components/ui/select'
import { SearchInput } from '@/components/ui/search-input'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import {
  addSecret,
  discoverCandidates,
  getSecrets,
  getTokens,
  importSecrets,
  importSecretsContent,
  removeSecret,
  type AddSecretInput,
  type SecretClass,
  type SecretEntry,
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
                {i18n.t('secrets.importTitle')}
              </Button>
              <Button onClick={() => setAddOpen(true)}>
                <Plus aria-hidden="true" />
                {i18n.t('secrets.addSecret')}
              </Button>
            </>
          ) : undefined
        }
      />

      <div className="space-y-3">
        <TabList
          label={i18n.t('secrets.listsLabel')}
          value={tab}
          onChange={setTab}
          tabs={[
            { value: 'registered', label: i18n.t('secrets.registered') },
            { value: 'stored', label: i18n.t('secrets.stored') },
          ]}
        />
        <p className="text-xs text-muted-foreground">{i18n.t('secrets.valuesNote')}</p>
      </div>

      <div role="tabpanel" id="panel-registered" aria-labelledby="tab-registered" hidden={tab !== 'registered'} tabIndex={0}>
        <RegisteredPanel onAdd={() => setAddOpen(true)} />
      </div>
      <div role="tabpanel" id="panel-stored" aria-labelledby="tab-stored" hidden={tab !== 'stored'} tabIndex={0}>
        <StoredPanel />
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
    <div role="tablist" aria-label={label} className="inline-flex rounded-md bg-surface-raised p-1">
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
            if (!['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(event.key)) return
            event.preventDefault()
            const index = tabs.findIndex((item) => item.value === value)
            const next =
              event.key === 'Home'
                ? 0
                : event.key === 'End'
                  ? tabs.length - 1
                  : (index + (event.key === 'ArrowRight' ? 1 : tabs.length - 1)) % tabs.length
            onChange(tabs[next].value)
            document.getElementById(`tab-${tabs[next].value}`)?.focus()
          }}
          className={cn(
            'h-8 rounded-sm border border-transparent px-3 text-[13px] font-medium transition-colors duration-[120ms]',
            value === tab.value
              ? 'border-border bg-surface text-foreground'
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
  const [removeTarget, setRemoveTarget] = useState<SecretEntry | null>(null)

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
        <LoadingRows label={i18n.t('secrets.subject')} />
      ) : !query.data ? (
        <ErrorState error={query.error} subject={i18n.t('secrets.subject')} onRetry={() => void query.refetch()} />
      ) : secrets.length === 0 ? (
        <EmptyState
          icon={<KeyRound className="size-5 text-muted-foreground" aria-hidden="true" />}
          title={i18n.t('secrets.emptyTitle')}
          body={i18n.t('secrets.emptyBody')}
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
              <Select value={secretClass} onValueChange={setSecretClass}>
                <SelectTrigger aria-label={i18n.t('common.filterByClass')} className="w-40">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="all">{i18n.t('secrets.allClasses')}</SelectItem>
                  {classes.map((value) => (
                    <SelectItem key={value} value={value}>
                      {value}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            ) : null}
            <p className="text-[13px] text-muted-foreground">
              {i18n.t('common.countOf', { shown: shown.length, total: secrets.length })}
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
                    <TableHead className={`${headClass} w-px`}>{i18n.t('secrets.actions')}</TableHead>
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
                        {secret.sources.length > 0 ? secret.sources.join(', ') : i18n.t('common.none')}
                      </TableCell>
                      <TableCell className="px-4">
                        <DropdownMenu>
                          <DropdownMenuTrigger asChild>
                            <Button
                              variant="ghost"
                              size="icon"
                              aria-label={i18n.t('secrets.removeSecretNamed', { name: secret.name })}
                            >
                              <MoreHorizontal aria-hidden="true" />
                            </Button>
                          </DropdownMenuTrigger>
                          <DropdownMenuContent align="end">
                            <DropdownMenuItem
                              className="text-danger focus:text-danger"
                              onSelect={() => setRemoveTarget(secret)}
                            >
                              <Trash2 aria-hidden="true" />
                              {i18n.t('secrets.remove')}
                            </DropdownMenuItem>
                          </DropdownMenuContent>
                        </DropdownMenu>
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
      <RemoveSecretDialog secret={removeTarget} onClose={() => setRemoveTarget(null)} />
    </Card>
  )
}

function RemoveSecretDialog({ secret, onClose }: { secret: SecretEntry | null; onClose: () => void }) {
  const client = useQueryClient()

  const remove = useMutation({
    mutationFn: (name: string) => removeSecret(name),
    onSuccess: () => {
      toast.success(i18n.t('toast.secretRemoved'))
      onClose()
      return client.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (error) => toastError(error),
  })

  const close = () => {
    if (!remove.isPending) remove.reset()
    onClose()
  }

  return (
    <Dialog
      open={secret !== null}
      onClose={close}
      title={i18n.t('secrets.removeTitle', { name: secret?.name ?? '' })}
      description={i18n.t('secrets.removeBody')}
    >
      <div className="flex flex-col-reverse gap-2 sm:flex-row sm:justify-end">
        {/* data-autofocus: a destructive confirm starts on cancel (DESIGN.md 5.7). */}
        <Button type="button" variant="outline" data-autofocus disabled={remove.isPending} onClick={close}>
          {i18n.t('common.cancel')}
        </Button>
        <Button
          variant="destructive"
          loading={remove.isPending}
          onClick={() => (secret ? remove.mutate(secret.name) : undefined)}
        >
          {remove.isPending ? i18n.t('secrets.removing') : i18n.t('secrets.remove')}
        </Button>
      </div>
    </Dialog>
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
        <LoadingRows label={i18n.t('secrets.tokensSubject')} />
      ) : !query.data ? (
        <ErrorState error={query.error} subject={i18n.t('secrets.tokensSubject')} onRetry={() => void query.refetch()} />
      ) : tokens.length === 0 ? (
        <EmptyState
          icon={<KeyRound className="size-5 text-muted-foreground" aria-hidden="true" />}
          title={i18n.t('secrets.noTokensTitle')}
          body={i18n.t('secrets.tokensEmptyBody')}
          action={
            <Button variant="outline" size="sm" onClick={() => void query.refetch()}>
              {i18n.t('common.refresh')}
            </Button>
          }
        />
      ) : (
        <>
          <div className="flex flex-wrap items-center gap-2 border-b border-border px-4 py-3">
            <SearchInput value={search} onChange={setSearch} label={i18n.t('secrets.searchTokens')} placeholder={i18n.t('secrets.searchTokensPlaceholder')} />
            {projects.length > 0 ? (
              <Select value={project} onValueChange={setProject}>
                <SelectTrigger aria-label={i18n.t('common.filterByProject')} className="w-40">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="all">{i18n.t('secrets.allProjects')}</SelectItem>
                  {projects.map((value) => (
                    <SelectItem key={value} value={value}>
                      {value}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            ) : null}
            {classes.length > 0 ? (
              <Select value={tokenClass} onValueChange={setTokenClass}>
                <SelectTrigger aria-label={i18n.t('common.filterByClass')} className="w-40">
                  <SelectValue />
                </SelectTrigger>
                <SelectContent>
                  <SelectItem value="all">{i18n.t('secrets.allClasses')}</SelectItem>
                  {classes.map((value) => (
                    <SelectItem key={value} value={value}>
                      {value}
                    </SelectItem>
                  ))}
                </SelectContent>
              </Select>
            ) : null}
            <Select value={status} onValueChange={setStatus}>
              <SelectTrigger aria-label={i18n.t('common.filterByStatus')} className="w-40">
                <SelectValue />
              </SelectTrigger>
              <SelectContent>
                <SelectItem value="all">{i18n.t('secrets.allStatuses')}</SelectItem>
                <SelectItem value="live">{i18n.t('secrets.live')}</SelectItem>
                <SelectItem value="revoked">{i18n.t('secrets.revoked')}</SelectItem>
              </SelectContent>
            </Select>
            <p className="text-[13px] text-muted-foreground">
              {i18n.t('common.countOf', { shown: shown.length, total: tokens.length })}
            </p>
          </div>

              {shown.length === 0 ? (
                <PanelNoMatch onClear={clear} />
              ) : (
                <>
                  <p className="border-b border-border px-4 py-2 text-xs text-muted-foreground">
                    {i18n.t('secrets.tokensLimitNote')}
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
                          {token.revoked ? i18n.t('secrets.revoked') : i18n.t('secrets.live')}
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

function CreatedAt({ unix }: { unix: number }) {
  const when = new Date(unix * 1000)

  return (
    <div className="leading-tight">
      <p className="font-mono text-xs text-muted-foreground">{when.toLocaleString()}</p>
      <p className="text-xs text-faint">{relativeTime(when, i18n.language, i18n.t('common.now'))}</p>
    </div>
  )
}

function relativeTime(when: Date, language: string, now: string): string {
  const seconds = Math.round((when.getTime() - Date.now()) / 1000)
  if (Math.abs(seconds) < 45) return now
  const formatter = new Intl.RelativeTimeFormat(language, { numeric: 'auto' })
  const minutes = Math.round(seconds / 60)
  if (Math.abs(minutes) < 60) return formatter.format(minutes, 'minute')
  const hours = Math.round(minutes / 60)
  if (Math.abs(hours) < 24) return formatter.format(hours, 'hour')
  return formatter.format(Math.round(hours / 24), 'day')
}

function PanelNoMatch({ onClear }: { onClear: () => void }) {
  return (
    <EmptyState
      icon={<Search className="size-5 text-muted-foreground" aria-hidden="true" />}
      title={i18n.t('common.noMatches')}
      body={i18n.t('common.noMatchBody')}
      action={
        <Button variant="outline" size="sm" onClick={onClear}>
          {i18n.t('common.clearFilters')}
        </Button>
      }
    />
  )
}

const secretClasses: Record<SecretClass, { labelKey: string; explanationKey: string }> = {
  use_only: {
    labelKey: 'secrets.classes.useOnly.label',
    explanationKey: 'secrets.classes.useOnly.explanation',
  },
  reversible: {
    labelKey: 'secrets.classes.reversible.label',
    explanationKey: 'secrets.classes.reversible.explanation',
  },
  redact: { labelKey: 'secrets.classes.redact.label', explanationKey: 'secrets.classes.redact.explanation' },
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
    name: name.trim() ? '' : i18n.t('secrets.nameRequired'),
    value: value ? '' : i18n.t('secrets.valueRequired'),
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
      description={i18n.t('secrets.addDescription')}
    >
      <form className="space-y-4" onSubmit={submit} noValidate>
        <Field
          id="secret-name"
          label={i18n.t('secrets.name')}
          data-autofocus
          className="font-mono"
          placeholder="OPENAI_API_KEY"
          autoComplete="off"
          value={name}
          onChange={(event) => setName(event.target.value)}
          error={submitted ? errors.name : ''}
        />
        <div className="space-y-1.5">
          <Label htmlFor="secret-class">{i18n.t('secrets.class')}</Label>
          <Select value={secretClass} onValueChange={(value) => setSecretClass(value as SecretClass)}>
            <SelectTrigger id="secret-class" aria-label={i18n.t('secrets.class')} className="w-full">
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {(Object.keys(secretClasses) as SecretClass[]).map((key) => (
                <SelectItem key={key} value={key}>
                  {i18n.t(secretClasses[key].labelKey)}
                </SelectItem>
              ))}
            </SelectContent>
          </Select>
          <p className="text-xs text-muted-foreground">{i18n.t(secretClasses[secretClass].explanationKey)}</p>
        </div>
        <Field
          id="secret-value"
          label={i18n.t('secrets.value')}
          type="password"
          placeholder={i18n.t('secrets.valuePlaceholder')}
          autoComplete="off"
          value={value}
          onChange={(event) => setValue(event.target.value)}
          hint={i18n.t('secrets.valueHint')}
          error={submitted ? errors.value : ''}
        />
        <div className="flex flex-col-reverse gap-2 pt-2 sm:flex-row sm:justify-end">
          <Button type="button" variant="outline" onClick={close}>
            {i18n.t('common.cancel')}
          </Button>
          <Button type="submit" loading={add.isPending}>
            {add.isPending ? i18n.t('secrets.adding') : i18n.t('secrets.addSecret')}
          </Button>
        </div>
      </form>
    </Dialog>
  )
}

function ImportDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const client = useQueryClient()
  const fileInput = useRef<HTMLInputElement>(null)
  // The content lives in a ref, never in render state, and is cleared after submit.
  const content = useRef<string | null>(null)
  const [picked, setPicked] = useState<{ name: string; size: number } | null>(null)
  const [fileError, setFileError] = useState('')
  const [dragging, setDragging] = useState(false)
  const [path, setPath] = useState('')
  const [dir, setDir] = useState('')
  const [includeHome, setIncludeHome] = useState(false)

  const discover = useMutation({
    mutationFn: ({ dir, includeHome }: { dir: string; includeHome: boolean }) => discoverCandidates(dir, includeHome),
    onError: (error) => toastError(error),
  })

  const importPath = useMutation({
    mutationFn: (path: string) => importSecrets(path),
    onSuccess: () => {
      toast.success(i18n.t('toast.importFinished'))
      return client.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (error) => toastError(error),
  })

  const importContent = useMutation({
    mutationFn: () => importSecretsContent(picked?.name ?? 'credential-file', content.current ?? ''),
    onSuccess: () => {
      toast.success(i18n.t('toast.importFinished'))
      clearFile()
      return client.invalidateQueries({ queryKey: ['secrets'] })
    },
    onError: (error) => toastError(error),
  })

  const clearFile = () => {
    content.current = null
    setPicked(null)
    setFileError('')
    if (fileInput.current) fileInput.current.value = ''
  }

  const close = () => {
    clearFile()
    setPath('')
    setDir('')
    setIncludeHome(false)
    discover.reset()
    importPath.reset()
    importContent.reset()
    onClose()
  }

  const readFile = (file: File) => {
    setFileError('')
    const reader = new FileReader()
    reader.onload = () => {
      content.current = typeof reader.result === 'string' ? reader.result : ''
      setPicked({ name: file.name, size: file.size })
    }
    reader.onerror = () => setFileError('secrets.fileReadError')
    reader.readAsText(file)
  }

  const onDrop = (event: DragEvent<HTMLDivElement>) => {
    event.preventDefault()
    setDragging(false)
    const file = event.dataTransfer.files?.[0]
    if (file) readFile(file)
  }

  const submit = (event: FormEvent) => {
    event.preventDefault()
    if (!picked || content.current === null) {
      setFileError('secrets.fileRequired')
      return
    }
    importContent.mutate()
  }

  const summary = importContent.data ?? importPath.data

  return (
    <Dialog
      open={open}
      onClose={close}
      title={i18n.t('secrets.importTitle')}
      description={i18n.t('secrets.importDescription')}
      className="max-w-[640px]"
    >
      <form className="space-y-4" onSubmit={submit} noValidate>
        <div
          onDragOver={(event) => {
            event.preventDefault()
            setDragging(true)
          }}
          onDragLeave={() => setDragging(false)}
          onDrop={onDrop}
          className={cn(
            'flex flex-col items-center gap-2 rounded-md border border-dashed border-border px-4 py-8 text-center transition-colors duration-[120ms]',
            dragging && 'border-primary bg-accent-subtle',
          )}
        >
          <FileUp className="size-5 text-muted-foreground" aria-hidden="true" />
          <p className="text-[13px] text-muted-foreground">{i18n.t('secrets.dropZone')}</p>
          <button
            type="button"
            data-autofocus
            className={buttonVariants({ variant: 'outline', size: 'sm' })}
            onClick={() => fileInput.current?.click()}
          >
            {i18n.t('secrets.chooseFile')}
          </button>
          <input
            ref={fileInput}
            type="file"
            aria-label={i18n.t('secrets.chooseFile')}
            className="sr-only"
            accept=".env,.npmrc,.pypirc,.git-credentials,.tfvars,.pem,text/plain"
            onChange={(event) => {
              const file = event.target.files?.[0]
              if (file) readFile(file)
            }}
          />
          <p className="font-mono text-xs text-faint">.env · .npmrc · .pypirc · .git-credentials · .tfvars · .pem · .txt</p>
        </div>

        {picked ? (
          <div className="flex items-center justify-between gap-3 rounded-sm border border-border bg-surface-raised px-3 py-2 text-[13px]">
            <span className="truncate font-mono">{picked.name}</span>
            <span className="shrink-0 text-xs text-muted-foreground">{formatBytes(picked.size)}</span>
          </div>
        ) : null}
        {fileError ? <p className="text-xs text-danger">{i18n.t(fileError)}</p> : null}

        <details className="rounded-md border border-border p-3">
          <summary className="cursor-pointer text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
            {i18n.t('secrets.advancedPath')}
          </summary>
          <div className="mt-3 space-y-3">
            <Field
              id="import-path"
              label={i18n.t('secrets.path')}
              className="font-mono"
              placeholder="~/project/.env"
              autoComplete="off"
              value={path}
              onChange={(event) => setPath(event.target.value)}
            />

            <div className="space-y-3 rounded-md border border-border p-3">
              <p className="text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase">
                {i18n.t('secrets.discoverHeading')}
              </p>
              <Field
                id="discover-dir"
                label={i18n.t('secrets.directory')}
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
                  {discover.isPending ? i18n.t('secrets.discovering') : i18n.t('secrets.discover')}
                </Button>
              </div>

              {discover.data ? (
                discover.data.candidates.length === 0 ? (
                  <p className="text-[13px] text-muted-foreground">
                    {i18n.t('secrets.noCandidates', { dir: discover.variables?.dir })}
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

            <Button
              type="button"
              variant="outline"
              size="sm"
              onClick={() => importPath.mutate(path.trim())}
              disabled={!path.trim()}
              loading={importPath.isPending}
            >
              {importPath.isPending ? i18n.t('secrets.importing') : i18n.t('secrets.importPath')}
            </Button>
          </div>
        </details>

        {summary ? <ImportSummaryAlert summary={summary} /> : null}

        <div className="flex flex-col-reverse gap-2 pt-2 sm:flex-row sm:justify-end">
          <Button type="button" variant="outline" onClick={close}>
            {summary ? i18n.t('common.close') : i18n.t('common.cancel')}
          </Button>
          <Button type="submit" loading={importContent.isPending}>
            {importContent.isPending ? i18n.t('secrets.importing') : i18n.t('common.import')}
          </Button>
        </div>
      </form>
    </Dialog>
  )
}

function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KB`
  return `${(bytes / (1024 * 1024)).toFixed(1)} MB`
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
