import { useState, type FormEvent } from 'react'

import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query'
import { FileUp, KeyRound, Plus } from 'lucide-react'
import { toast } from 'sonner'

import { ErrorState, FailureAlert, LoadingRows } from '@/components/query-states'
import { StatusBadge, type Tone } from '@/components/status-badge'
import { Alert } from '@/components/ui/alert'
import { Button } from '@/components/ui/button'
import { Card } from '@/components/ui/card'
import { Dialog } from '@/components/ui/dialog'
import { Field } from '@/components/ui/field'
import { Label } from '@/components/ui/label'
import { Select } from '@/components/ui/select'
import { Switch } from '@/components/ui/switch'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '@/components/ui/table'
import {
  addSecret,
  discoverCandidates,
  getSecrets,
  importSecrets,
  type AddSecretInput,
  type SecretClass,
} from '@/lib/api'
import { toastError } from '@/lib/toast'

const headClass = 'px-4 text-xs font-medium tracking-[0.04em] text-muted-foreground uppercase'

const verdictTones: Record<string, Tone> = {
  protected: 'success',
  blocked: 'danger',
  withheld: 'warning',
}

function SecretsPage() {
  const [addOpen, setAddOpen] = useState(false)
  const [importOpen, setImportOpen] = useState(false)

  const query = useQuery({
    queryKey: ['secrets'],
    queryFn: getSecrets,
    retry: false,
    refetchInterval: 15_000,
  })

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-end gap-2">
        <Button variant="outline" onClick={() => setImportOpen(true)}>
          <FileUp aria-hidden="true" />
          Import from file
        </Button>
        <Button onClick={() => setAddOpen(true)}>
          <Plus aria-hidden="true" />
          Add secret
        </Button>
      </div>

      <Card className="overflow-hidden">
        {query.isPending ? (
          <LoadingRows label="secrets" />
        ) : query.isError ? (
          <ErrorState error={query.error} subject="secrets" onRetry={() => void query.refetch()} />
        ) : query.data.secrets.length === 0 ? (
          <EmptyState onAdd={() => setAddOpen(true)} />
        ) : (
          <Table className="min-w-[720px]">
            <TableHeader>
              <TableRow className="hover:bg-transparent">
                <TableHead className={`${headClass} sticky left-0 z-20 bg-card`}>Name</TableHead>
                <TableHead className={headClass}>Class</TableHead>
                <TableHead className={headClass}>Verdict</TableHead>
                <TableHead className={headClass}>Reason</TableHead>
                <TableHead className={headClass}>Sources</TableHead>
              </TableRow>
            </TableHeader>
            <TableBody>
              {query.data.secrets.map((secret) => (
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
        )}
      </Card>

      <AddSecretDialog open={addOpen} onClose={() => setAddOpen(false)} />
      <ImportDialog open={importOpen} onClose={() => setImportOpen(false)} />
    </div>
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
      toast.success('Secret added.')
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
      title="Add secret"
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
          <Label htmlFor="secret-class">Class</Label>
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
          placeholder="Paste the value"
          autoComplete="off"
          value={value}
          onChange={(event) => setValue(event.target.value)}
          hint="Read once and stored encrypted. It is never shown again."
          error={submitted ? errors.value : ''}
        />
        {add.isError ? <FailureAlert error={add.error} /> : null}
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
  })

  const importFile = useMutation({
    mutationFn: (path: string) => importSecrets(path),
    onSuccess: () => {
      toast.success('Import finished.')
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
      title="Import from file"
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
              <Label htmlFor="include-home">Include home folder</Label>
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

          {discover.isError ? <FailureAlert error={discover.error} /> : null}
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

        {importFile.isError ? <FailureAlert error={importFile.error} /> : null}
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
    <Alert tone="success" title="Import finished">
      {entries.length === 0 ? (
        <p>The daemon imported the file.</p>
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

function EmptyState({ onAdd }: { onAdd: () => void }) {
  return (
    <div className="flex flex-col items-center px-6 py-16 text-center">
      <KeyRound className="size-5 text-muted-foreground" aria-hidden="true" />
      <p className="mt-3 text-base font-semibold">No secrets yet</p>
      <p className="mt-1 max-w-sm text-[13px] text-muted-foreground">
        Add one above or import a .env file - secrets appear here by name, never by value.
      </p>
      <Button variant="outline" size="sm" className="mt-4" onClick={onAdd}>
        Add secret
      </Button>
    </div>
  )
}

export { SecretsPage }
