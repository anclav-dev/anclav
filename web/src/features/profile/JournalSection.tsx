/* The profile's «Journal» (ADR 0025): what its agents asked the model APIs,
   newest first, read every 2 s while the machine runs, the section is shown
   and the window is seen; a stopped machine's kept journal is read once. Two settings (read, keep on disk) and «Clear»
   above the list; filters by tool, provider and status, and a search; a row
   opens its request and answer. */
import { useEffect, useMemo, useState } from 'react'
import { EyeIcon, HardDriveIcon, ListIcon, ScrollTextIcon, Trash2Icon } from 'lucide-react'

import { api, errorMessage, type JournalRow, type JournalView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { FULL_PAGE_SIZE, clampPage, slicePage } from '~/shared/lib/pagination'
import { Button, InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Dialog } from '~/shared/ui/dialog'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { SearchInput } from '~/shared/ui/input-group'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { TableRowsSkeleton } from '~/shared/ui/skeleton'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'
import { clockText, spanText } from '~/shared/format'

import { JournalEntryDialog } from './JournalEntryDialog'
import { matches, statusOf, statusWord, tokenWords, tone, type StatusFilter } from './journal-words'

/** How often the open section asks for new rows. */
const EVERY_MS = 2000
/** Rows held, as many as the machine keeps (`JOURNAL_ROWS`). */
const KEPT = 500
const SKELETON_ROWS = 6
const ALL = '*'

type State = { key: string; view: JournalView; rows: JournalRow[] } | { key: string; error: string } | null

/** The journal, kept fresh while mounted, the machine runs and the window is
 *  seen; a stopped machine's is read once (again after «Clear» or a start). A
 *  machine that starts again numbers its rows anew, so a start reads them all. */
function useJournal(profileId: string, running: boolean): [State, () => void] {
  const [state, setState] = useState<State>(null)
  const [epoch, setEpoch] = useState(0)
  const key = `${profileId}:${running ? '1' : '0'}:${epoch}`
  useEffect(() => {
    let live = true
    let timer: ReturnType<typeof setTimeout> | null = null
    let busy = false
    let loaded = false
    let again = running
    let rows: JournalRow[] = []
    const next = () => { if (live && again && timer === null && !document.hidden) timer = setTimeout(read, EVERY_MS) }
    const read = () => {
      timer = null
      if (!live || busy || document.hidden) return
      busy = true
      const after = rows.at(-1)?.id ?? 0
      api.journalRows(profileId, after)
        .then(view => {
          if (!live) return
          loaded = true
          rows = view.rows.length ? [...rows, ...view.rows].slice(-KEPT) : rows
          again = view.running
          setState({ key, view, rows })
        }, (e: unknown) => {
          if (!live) return
          loaded = true
          setState({ key, error: errorMessage(e) })
        })
        .finally(() => { busy = false; next() })
    }
    const onVisibility = () => { if (!document.hidden && timer === null && (again || !loaded)) read() }
    document.addEventListener('visibilitychange', onVisibility)
    read()
    return () => {
      live = false
      if (timer !== null) clearTimeout(timer)
      document.removeEventListener('visibilitychange', onVisibility)
    }
  }, [profileId, running, epoch, key])
  const current = state?.key === key ? state : null
  return [current, () => { setState(null); setEpoch(e => e + 1) }]
}

function options(values: string[], all: string): SelectOption<string>[] {
  return [{ value: ALL, label: all }, ...[...new Set(values)].sort().map(v => ({ value: v, label: v }))]
}

const STATUS: SelectOption<StatusFilter>[] = [
  { value: 'all', label: t('Any status') },
  { value: 'ok', label: t('Answered') },
  { value: 'failed', label: t('Failed') },
  { value: 'unread', label: t('Not read') },
]

export function JournalSection({ profileId, running, onRestart }: {
  profileId: string
  running: boolean
  onRestart?: () => void
}) {
  const [state, reload] = useJournal(profileId, running)
  const [tool, setTool] = useState(ALL)
  const [provider, setProvider] = useState(ALL)
  const [status, setStatus] = useState<StatusFilter>('all')
  const [search, setSearch] = useState('')
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [page, setPage] = useState(1)
  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setPage(1)
  }
  const [open, setOpen] = useState<number | null>(null)
  const [clearing, setClearing] = useState(false)
  const [confirmEnable, setConfirmEnable] = useState(false)
  const view = state && 'view' in state ? state.view : null
  const rows = useMemo(() => (state && 'rows' in state ? [...state.rows].reverse() : []), [state])
  const filtered = rows.filter(r => (tool === ALL || r.tool === tool) && (provider === ALL || r.provider === provider)
    && (status === 'all' || statusOf(r) === status) && matches(r, search))
  const sliced = slicePage(filtered, page, FULL_PAGE_SIZE)
  if (state !== null && 'rows' in state && page !== sliced.page) {
    setPage(sliced.page)
  }
  const save = (next: { on: boolean; keep: boolean }) => {
    api.setJournal(profileId, next).then(reload, showError)
  }
  const clear = () => {
    setPage(1)
    api.journalClear(profileId).then(reload, showError)
  }
  return (
    <>
      <SettingsSection title={t('Journal')} icon={<ScrollTextIcon aria-hidden />}>
        <SettingsRow title={t('Read the agents’ requests')} icon={<EyeIcon />}
          description={t('Requests to the model APIs, read on this computer as they pass. From the next start.')}
          control={<Switch aria-label={t('Read the agents’ requests')} checked={view?.settings.on ?? false} disabled={!view}
            onCheckedChange={on => {
              if (on && !(view?.settings.on ?? false)) {
                setConfirmEnable(true)
              } else {
                save({ on: false, keep: false })
              }
            }} />} />
        <SettingsRow title={t('Keep the journal')} icon={<HardDriveIcon />}
          description={t('Also on this computer after the machine stops, keys taken out. From the next start.')}
          control={<Switch aria-label={t('Keep the journal')} checked={view?.settings.keep ?? false} disabled={!view || !view.settings.on}
            onCheckedChange={keep => save({ on: view?.settings.on ?? false, keep })} />} />
        <SettingsRow title={t('Clear the journal')} icon={<Trash2Icon />}
          control={<Button size="xs" variant="outline" disabled={!rows.length} onClick={() => setClearing(true)}>
            {t('Clear')}
          </Button>} />
      </SettingsSection>
      <SettingsSection title={t('Requests')} icon={<ListIcon aria-hidden />}>
        <div className="flex flex-wrap items-center gap-2 px-3 py-2.5 sm:px-4">
          <SearchInput className="min-w-44 flex-1" placeholder={t('Search')} value={search}
            onChange={e => { setSearch(e.target.value); setPage(1) }} aria-label={t('Search the journal')} />
          <OptionSelect className="w-auto min-w-32" label={t('Tool')} value={tool} onChange={v => { setTool(v); setPage(1) }}
            options={options(rows.map(r => r.tool), t('Any tool'))} />
          <OptionSelect className="w-auto min-w-36" label={t('Provider')} value={provider} onChange={v => { setProvider(v); setPage(1) }}
            options={options(rows.map(r => r.provider), t('Any provider'))} />
          <OptionSelect className="w-auto min-w-32" label={t('Status')} value={status} onChange={v => { setStatus(v); setPage(1) }} options={STATUS} />
        </div>
        {view ? <Notice view={view} onRestart={onRestart} /> : null}
        {state && 'error' in state ? (
          <SettingsNote>
            <div className="flex flex-wrap items-center justify-between gap-2">
              <span role="alert" className="text-xs text-destructive-foreground"><VisibleText text={state.error} /></span>
              <Button size="xs" variant="outline" onClick={reload}>{t('Retry')}</Button>
            </div>
          </SettingsNote>
        ) : !view ? <TableRowsSkeleton rows={SKELETON_ROWS} columns={3} label={t('Loading the journal')} />
            : filtered.length === 0 ? (
              <SettingsNote>{rows.length ? t('Nothing matches.') : t('No requests yet.')}</SettingsNote>
            ) : (
              <>
                <PaginatedBody
                  className="flex flex-col"
                  active={sliced.totalPages > 1}
                  isFullPage={sliced.items.length === FULL_PAGE_SIZE}
                  page={sliced.page}
                  resetKey={`${profileId}:${tool}:${provider}:${status}:${search}`}
                >
                  {sliced.items.map(r => <Row key={r.id} row={r} onOpen={() => setOpen(r.id)} />)}
                </PaginatedBody>
                <PaginationBar
                  page={sliced.page}
                  totalPages={sliced.totalPages}
                  from={sliced.from}
                  to={sliced.to}
                  total={filtered.length}
                  label={t('Journal pages')}
                  onPage={next => setPage(clampPage(next, sliced.totalPages))}
                />
              </>
            )}
      </SettingsSection>
      <Dialog open={open !== null} onOpenChange={o => { if (!o) setOpen(null) }}>
        {open !== null ? <JournalEntryDialog profileId={profileId} row={open} /> : null}
      </Dialog>
      <ConfirmDialog open={confirmEnable} onClose={() => setConfirmEnable(false)} title={t('Turn on the request journal?')}
        action={t('Turn on')} onConfirm={() => { setConfirmEnable(false); save({ on: true, keep: view?.settings.keep ?? false }) }}>
        {t('On the next start, the machine trusts a local per-boot CA on this computer to inspect TLS traffic to model API hosts. Traffic stays local and can be turned off anytime.')}
      </ConfirmDialog>
      <ConfirmDialog open={clearing} onClose={() => setClearing(false)} title={t('Clear the journal?')}
        action={t('Clear the journal')} destructive onConfirm={() => { setClearing(false); clear() }}>
        {t('Every request listed here goes, in the machine and on this computer.')}
      </ConfirmDialog>
    </>
  )
}

/** Why the list may say less than the person expects, when it does. */
function Notice({ view, onRestart }: { view: JournalView; onRestart?: () => void }) {
  if (view.tunnel) {
    return <SettingsNote>{t('With a WireGuard exit no connection ends on this computer: nothing is read.')}</SettingsNote>
  }
  if (!view.settings.on) {
    return (
      <SettingsNote>
        {t('Off by default to keep native TLS fingerprints untouched. Turning this on inspects agent model API TLS traffic locally on this computer.')}
      </SettingsNote>
    )
  }
  if (view.running && !view.reading) {
    return (
      <SettingsNote>
        <span className="flex flex-wrap items-center gap-x-2">
          <span>{t('Reading starts when the machine starts again')}</span>
          {onRestart ? <InlineButton onClick={onRestart}>{t('Restart now')}</InlineButton> : null}
        </span>
      </SettingsNote>
    )
  }
  return null
}

function Row({ row, onOpen }: { row: JournalRow; onOpen: () => void }) {
  const summary = [row.tool, row.provider, tokenWords(row), spanText(row.durationMs), statusWord(row)]
    .filter(Boolean).join(' · ')
  return (
    <ListRowButton size="dense" flush onClick={onOpen}
      leading={<Dot tone={tone(row)} aria-label={statusWord(row)} />}
      label={<span className="font-medium"><VisibleText text={row.model ?? row.host} /></span>}
      note={<span className="truncate"><VisibleText text={summary} /></span>}
      trailing={<span className="font-mono text-muted-foreground tabular-nums">{clockText(row.atMs, { seconds: true })}</span>} />
  )
}
