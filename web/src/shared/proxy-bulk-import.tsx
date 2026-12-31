/* Compact bulk proxy import dialog: parses up to 200 lines (skipping blank
   lines and `#` comments), runs live bounded-parallel country and connection checks,
   and lets the person add only working proxies or all parsed ones. */
import { useEffect, useRef, useState } from 'react'
import { GlobeIcon, RefreshCwIcon } from 'lucide-react'

import {
  api, type BulkEntryView, type BulkParseView, type ProxyCheckView, type ProxyKind, type SavedProxyView,
} from '~/shared/api'
import { hasFlag } from '~/shared/flag-svgs'
import { Flag } from '~/shared/ui/flag'
import { t, tn } from '~/shared/i18n'
import { whyWords } from '~/shared/network-words'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { FailureNote } from '~/shared/ui/failure-note'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Textarea } from '~/shared/ui/textarea'
import { VisibleText } from '~/shared/ui/visible-text'

const PARSE_DEBOUNCE_MS = 150
let nextRun = 0

const KIND_OPTIONS: SelectOption<ProxyKind>[] = [
  { value: 'socks5', label: 'SOCKS5' },
  { value: 'http', label: 'HTTP' },
]

function checkTone(check?: ProxyCheckView): DotTone {
  if (!check) return 'off'
  return check.ok ? 'ok' : 'broken'
}

function BulkEntryRow({ entry, check, checking }: {
  entry: BulkEntryView
  check?: ProxyCheckView
  checking: boolean
}) {
  const reason = check && !check.ok && check.why ? whyWords(check.why) : ''
  return (
    <div className="flex min-h-8 items-center gap-2 px-3 py-1.5 text-xs">
      <span className="flex w-4 shrink-0 items-center justify-center">
        {checking && !check ? <Spinner className="size-3" /> : <Dot tone={checkTone(check)} />}
      </span>
      <span className="flex min-w-5 shrink-0 items-center justify-center">
        {hasFlag(check?.country)
          ? <Flag code={check?.country} />
          : <GlobeIcon className="size-3.5 text-muted-foreground" aria-hidden />}
      </span>
      <span className="min-w-0 flex-1 truncate font-mono text-foreground"><VisibleText text={entry.endpoint} /></span>
      <Badge variant="outline" size="sm">{entry.kind === 'socks5' ? 'SOCKS5' : 'HTTP'}</Badge>
      {entry.alreadySaved ? <Badge variant="secondary" size="sm">{t('Saved')}</Badge> : null}
      <span className="shrink-0 text-right text-muted-foreground tabular-nums">
        {check?.ok
          ? `${check.ip ?? ''} · ${t('Check took {n} ms', { n: check.rttMs })}`
          : check
            ? (reason || t('Failed'))
            : checking
              ? t('Checking…')
              : '—'}
      </span>
    </div>
  )
}

function BulkSummary({ parsed, checks, checking }: {
  parsed: BulkParseView
  checks: Record<string, ProxyCheckView>
  checking: boolean
}) {
  const doneCount = parsed.entries.filter(e => e.key in checks).length
  const workingCount = parsed.entries.filter(e => !e.alreadySaved && checks[e.key]?.ok).length
  return (
    <div className="flex flex-wrap items-center gap-2 text-xs text-muted-foreground tabular-nums">
      <span className="font-medium text-foreground">
        {tn(parsed.entries.length, { one: '{n} parsed', other: '{n} parsed' })}
      </span>
      {parsed.duplicates > 0 ? <span>{t('· {n} duplicates', { n: parsed.duplicates })}</span> : null}
      {parsed.existingDuplicates > 0 ? <span>{t('· {n} already saved', { n: parsed.existingDuplicates })}</span> : null}
      {parsed.invalid.length > 0 ? <span>{t('· {n} invalid', { n: parsed.invalid.length })}</span> : null}
      {parsed.truncated > 0 ? <span>{t('· {n} skipped (200 max)', { n: parsed.truncated })}</span> : null}
      {checking ? (
        <span className="ms-auto flex items-center gap-1.5">
          <Spinner className="size-3" />
          {t('Checking {done} of {total}…', { done: doneCount, total: parsed.entries.length })}
        </span>
      ) : doneCount > 0 ? (
        <span className="ms-auto font-medium text-foreground">
          {t('{n} working', { n: workingCount })}
        </span>
      ) : null}
    </div>
  )
}

function BulkImportResults({ parsed, checks, checking }: {
  parsed: BulkParseView
  checks: Record<string, ProxyCheckView>
  checking: boolean
}) {
  return (
    <div className="flex flex-col gap-2">
      <BulkSummary parsed={parsed} checks={checks} checking={checking} />
      {parsed.entries.length > 0 ? (
        <div className="max-h-56 overflow-y-auto rounded-xl stage-panel stage-panel-divided">
          {parsed.entries.map(entry => (
            <BulkEntryRow key={entry.key} entry={entry} check={checks[entry.key]} checking={checking} />
          ))}
        </div>
      ) : null}
      {parsed.invalid.length > 0 ? (
        <p className="text-xs text-muted-foreground">
          {t('Invalid lines: {lines}', { lines: parsed.invalid.slice(0, 8).map(i => `#${i.lineNumber}`).join(', ') })}
        </p>
      ) : null}
    </div>
  )
}

function BulkImportFooter({ allCount, workingCount, saving, onAddAll, onAddWorking }: {
  allCount: number
  workingCount: number
  saving: boolean
  onAddAll: () => void
  onAddWorking: () => void
}) {
  return (
    <DialogFooter>
      <DialogClose disabled={saving} render={<Button size="sm" variant="ghost" />}>{t('Cancel')}</DialogClose>
      {allCount > 0 && allCount !== workingCount ? (
        <Button size="sm" variant="outline" disabled={saving || allCount === 0} onClick={onAddAll}>
          {saving ? <Spinner /> : null}
          {t('Add all ({n})', { n: allCount })}
        </Button>
      ) : null}
      <Button size="sm" variant="default" data-slot="dialog-action"
        disabled={saving || workingCount === 0} onClick={onAddWorking}>
        {saving ? <Spinner /> : null}
        {workingCount > 0 ? t('Add working ({n})', { n: workingCount }) : t('Add working')}
      </Button>
    </DialogFooter>
  )
}

function runParseAndCheck(
  source: string,
  fallbackKind: ProxyKind,
  autoCheck: boolean,
  token: number,
  isCurrent: () => boolean,
  callbacks: {
    onParsed: (res: BulkParseView | null) => void
    onChecking: (checking: boolean) => void
    onEvents: (events: { id: string; check: ProxyCheckView }[]) => void
    onError: (e: unknown) => void
  },
) {
  if (!source.trim()) {
    callbacks.onParsed(null)
    callbacks.onChecking(false)
    return
  }
  api.parseProxyList(source, fallbackKind).then(res => {
    if (!isCurrent()) return
    callbacks.onParsed(res)
    if (!autoCheck || res.entries.length === 0) { callbacks.onChecking(false); return }
    callbacks.onChecking(true)
    api.checkProxyList(source, fallbackKind, token)
      .then(events => { if (isCurrent()) callbacks.onEvents(events) }, e => { if (isCurrent()) callbacks.onError(e) })
      .finally(() => { if (isCurrent()) callbacks.onChecking(false) })
  }, e => {
    if (isCurrent()) { callbacks.onError(e); callbacks.onChecking(false) }
  })
}

function useBulkImport(open: boolean, initialText: string, defaultKind: ProxyKind) {
  const [text, setText] = useState(initialText)
  const [kind, setKind] = useState<ProxyKind>(defaultKind)
  const [parsed, setParsed] = useState<BulkParseView | null>(null)
  const [checks, setChecks] = useState<Record<string, ProxyCheckView>>({})
  const [checking, setChecking] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const runId = useRef(0)
  const activeKeys = useRef<Set<string>>(new Set())
  const debounceTimer = useRef<ReturnType<typeof setTimeout> | null>(null)

  const clearDebounce = () => {
    if (debounceTimer.current !== null) {
      clearTimeout(debounceTimer.current)
      debounceTimer.current = null
    }
  }

  const mergeEvents = (events: { id: string; check: ProxyCheckView }[]) => setChecks(prev => {
    const next = { ...prev }
    for (const ev of events) next[ev.id] = ev.check
    return next
  })

  const analyzeAndCheck = (source: string, fallbackKind: ProxyKind, autoCheck: boolean) => {
    clearDebounce()
    const token = ++nextRun
    runId.current = token
    activeKeys.current = new Set()
    setFailure(null)
    setParsed(null)
    setChecks({})
    runParseAndCheck(source, fallbackKind, autoCheck, token, () => runId.current === token, {
      onParsed: res => { activeKeys.current = new Set(res?.entries.map(e => e.key) ?? []); setParsed(res) },
      onChecking: setChecking,
      onEvents: mergeEvents,
      onError: setFailure,
    })
  }

  const scheduleParse = (source: string, fallbackKind: ProxyKind) => {
    clearDebounce()
    runId.current = 0
    activeKeys.current = new Set()
    setParsed(null)
    setChecks({})
    setChecking(false)
    if (!source.trim()) {
      analyzeAndCheck('', fallbackKind, false)
      return
    }
    debounceTimer.current = setTimeout(() => {
      debounceTimer.current = null
      analyzeAndCheck(source, fallbackKind, false)
    }, PARSE_DEBOUNCE_MS)
  }

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) {
      setText(initialText); setKind(defaultKind); setParsed(null); setChecks({}); setFailure(null); setChecking(false)
    } else {
      setText(''); setParsed(null); setChecks({}); setFailure(null); setChecking(false)
    }
  }

  useEffect(() => {
    if (!open) { runId.current = 0; clearDebounce(); activeKeys.current = new Set(); return }
    let cancelled = false
    const stop = api.onProxyCheck(ev => {
      if (!cancelled && ev.runId === runId.current && activeKeys.current.has(ev.id)) setChecks(prev => ({ ...prev, [ev.id]: ev.check }))
    })
    if (initialText.trim()) {
      const token = ++nextRun
      runId.current = token
      activeKeys.current = new Set()
      runParseAndCheck(initialText, defaultKind, true, token, () => !cancelled && runId.current === token, {
        onParsed: res => { activeKeys.current = new Set(res?.entries.map(e => e.key) ?? []); setParsed(res) },
        onChecking: setChecking,
        onEvents: mergeEvents,
        onError: setFailure,
      })
    }
    return () => { cancelled = true; runId.current = 0; clearDebounce(); activeKeys.current = new Set(); stop() }
  }, [open, initialText, defaultKind])

  return { text, setText, kind, setKind, parsed, checks, checking, failure, setFailure, analyzeAndCheck, scheduleParse }
}

export function BulkImportDialog({ open, onOpenChange, initialText = '', defaultKind = 'socks5', onImported }: {
  open: boolean
  onOpenChange: (open: boolean) => void
  initialText?: string
  defaultKind?: ProxyKind
  onImported: (added: SavedProxyView[]) => void
}) {
  const { text, setText, kind, setKind, parsed, checks, checking, failure, setFailure, analyzeAndCheck, scheduleParse } =
    useBulkImport(open, initialText, defaultKind)
  const [saving, setSaving] = useState(false)
  const savingRef = useRef(false)

  const freshEntries = parsed?.entries.filter(e => !e.alreadySaved) ?? []
  const workingKeys = freshEntries.filter(e => checks[e.key]?.ok).map(e => e.key)
  const allKeys = freshEntries.map(e => e.key)

  const replacements = parsed?.entries.filter(e => e.alreadySaved && e.hasPassword && checks[e.key]?.ok) ?? []
  const submit = (onlyKeys: string[], replacePasswords = false) => {
    if (saving || savingRef.current || onlyKeys.length === 0) return
    savingRef.current = true
    setSaving(true)
    setFailure(null)
    api.importProxyList(text, kind, onlyKeys, checks, replacePasswords).then(res => {
      onImported([...res.added, ...(res.updated ?? [])])
      onOpenChange(false)
    }, (e: unknown) => setFailure(e)).finally(() => {
      savingRef.current = false
      setSaving(false)
    })
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next && (saving || savingRef.current)) return; onOpenChange(next) }}>
      <DialogPopup className="max-w-dialog-lg dialog-h-lg">
        <DialogHeader>
          <DialogTitle>{t('Import proxies')}</DialogTitle>
          <DialogDescription>
            {t('One proxy per line (socks5://user:pass@host:port, host:port:user:pass, or host:port). Up to 200 lines.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel className="flex flex-col gap-4">
          <div className="flex items-end gap-3">
            <SettingsField label={t('Default type for lines without scheme')} className="w-60">
              <OptionSelect label={t('Default type')} value={kind} options={KIND_OPTIONS}
                onChange={next => { setKind(next); if (text.trim()) analyzeAndCheck(text, next, false) }} />
            </SettingsField>
            <Button size="xs" variant="outline" className="ms-auto" disabled={checking || !text.trim()}
              onClick={() => analyzeAndCheck(text, kind, true)}>
              {checking ? <Spinner /> : <RefreshCwIcon />}
              {t('Check all')}
            </Button>
          </div>
          <Textarea rows={5} value={text} aria-label={t('Proxy list')}
            placeholder={'socks5://user:pass@1.2.3.4:1080\n1.2.3.5:8080:user:pass\nhttp://1.2.3.6:3128'}
            className="font-mono text-xs"
            onChange={e => { const next = e.currentTarget.value; setText(next); scheduleParse(next, kind) }}
            onPaste={e => {
              const pasted = e.clipboardData.getData('text')
              if (!text.trim() && pasted.trim()) { e.preventDefault(); setText(pasted); analyzeAndCheck(pasted, kind, true) }
            }} />
          {replacements.length > 0 ? (
            <Button size="sm" variant="outline" disabled={saving || checking}
              onClick={() => submit(replacements.map(e => e.key), true)}>
              {t('Update saved passwords for working proxies ({n})', { n: replacements.length })}
            </Button>
          ) : null}
          {failure !== null ? <FailureNote error={failure} /> : null}
          {parsed ? <BulkImportResults parsed={parsed} checks={checks} checking={checking} /> : null}
        </DialogPanel>
        <BulkImportFooter allCount={allKeys.length} workingCount={workingKeys.length} saving={saving}
          onAddAll={() => submit(allKeys)} onAddWorking={() => submit(workingKeys)} />
      </DialogPopup>
    </Dialog>
  )
}
