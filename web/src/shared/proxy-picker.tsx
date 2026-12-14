/* Smart quick-paste + saved-proxy picker placed AT THE VERY TOP of a profile's
   Network exit card, before choosing proxy type:
   - Focusing empty input shows saved proxies (country flag, host:port, RTT,
     profile count) plus «Import list…».
   - Pasting 1 line auto-detects scheme/host/port/user/pass, shows check
     animation, and saves to library + binds Saved(id).
   - Pasting 2+ lines automatically opens the compact Bulk Import dialog. */
import { useEffect, useRef, useState } from 'react'
import { CheckIcon, ClipboardPasteIcon, GlobeIcon, ListPlusIcon } from 'lucide-react'

import { api, type ProxyLineParts, type SavedProxyView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { countryFlag, countryName } from '~/shared/profile-words'
import { Dot, type DotTone } from '~/shared/ui/dot'
import { FailureNote } from '~/shared/ui/failure-note'
import { FieldFeedback, useFieldFeedback } from '~/shared/ui/field-feedback'
import { Input } from '~/shared/ui/input'
import { ListRowButton } from '~/shared/ui/list-row'
import { Popover, PopoverPopup } from '~/shared/ui/popover'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { VisibleText } from '~/shared/ui/visible-text'

function activeLines(text: string): string[] {
  return text
    .split(/\r?\n/)
    .map(l => l.trim())
    .filter(l => l.length > 0 && !l.startsWith('#'))
}

function statusTone(proxy: SavedProxyView): DotTone {
  if (!proxy.lastCheck) return 'off'
  return proxy.lastCheck.ok ? 'ok' : 'broken'
}

function looksLikeProxyLine(text: string): boolean {
  return text.includes('://') || /:\d+/.test(text) || text.includes('@')
}

function matchesProxyQuery(p: SavedProxyView, needle: string): boolean {
  const code = p.lastCheck?.country
  const countryLabel = code ? countryName(code).toLowerCase() : ''
  return p.endpoint.toLowerCase().includes(needle)
    || (p.name?.toLowerCase().includes(needle) ?? false)
    || (code?.toLowerCase().includes(needle) ?? false)
    || countryLabel.includes(needle)
    || (p.lastCheck?.ip?.toLowerCase().includes(needle) ?? false)
    || p.kind.toLowerCase().includes(needle)
}

function SavedProxyOption({ proxy, active, highlighted, onPick, onHover }: {
  proxy: SavedProxyView
  active: boolean
  highlighted: boolean
  onPick: (proxy: SavedProxyView) => void
  onHover: () => void
}) {
  const ref = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    if (highlighted && typeof ref.current?.scrollIntoView === 'function') {
      ref.current.scrollIntoView({ block: 'nearest' })
    }
  }, [highlighted])
  const flag = countryFlag(proxy.lastCheck?.country)
  const facts = [
    proxy.kind === 'socks5' ? 'SOCKS5' : 'HTTP',
    proxy.lastCheck?.ok ? `${proxy.lastCheck.rttMs} ms` : undefined,
    proxy.profileCount > 0 ? tn(proxy.profileCount, { one: '{n} profile', other: '{n} profiles' }) : undefined,
  ].filter(Boolean).join(' · ')
  return (
    <ListRowButton ref={ref} size="picker" selected={highlighted}
      onMouseDown={e => e.preventDefault()}
      onMouseEnter={onHover}
      onClick={() => onPick(proxy)}
      leading={
        <span className="relative flex size-5 items-center justify-center">
          {flag ? <span className="text-sm leading-none">{flag}</span> : <GlobeIcon className="size-4 text-muted-foreground" aria-hidden />}
          <Dot tone={statusTone(proxy)} className="absolute -right-0.5 -bottom-0.5 ring-2 ring-popover" />
        </span>
      }
      label={proxy.name ? (
        <span className="text-xs">
          <VisibleText text={proxy.name} />
          <span className="text-muted-foreground"> · </span>
          <span className="font-mono"><VisibleText text={proxy.endpoint} /></span>
        </span>
      ) : (
        <span className="font-mono text-xs"><VisibleText text={proxy.endpoint} /></span>
      )}
      description={<span className="tabular-nums">{facts}</span>}
      trailing={
        <span className="flex w-4 items-center justify-center">
          {active ? <CheckIcon className="size-3.5 text-foreground" aria-hidden /> : null}
        </span>
      } />
  )
}

function ProxyQuickList({ filtered, totalCount, activeId, activeIdx, onHover, onPick, onOpenImport }: {
  filtered: SavedProxyView[]
  totalCount: number
  activeId?: string
  activeIdx: number
  onHover: (index: number) => void
  onPick: (proxy: SavedProxyView) => void
  onOpenImport: () => void
}) {
  return (
    <div className="flex max-h-72 flex-col overflow-y-auto p-1">
      {filtered.length > 0 ? (
        filtered.map((proxy, i) => (
          <SavedProxyOption key={proxy.id} proxy={proxy}
            active={proxy.id === activeId}
            highlighted={i === activeIdx}
            onHover={() => onHover(i)}
            onPick={onPick} />
        ))
      ) : (
        <p className="px-2.5 py-2 text-xs text-muted-foreground">
          {totalCount === 0 ? t('No saved proxies yet') : t('No matching saved proxies')}
        </p>
      )}
      <div className="my-1 border-t border-border/60" />
      <ListRowButton size="dense"
        onMouseDown={e => e.preventDefault()}
        onClick={onOpenImport}
        leading={<ListPlusIcon className="size-3.5 text-muted-foreground" aria-hidden />}
        label={t('Import list…')} />
    </div>
  )
}

export function ProxyQuickBar({ proxies, activeId, disabled, onPickSaved, onPasteSingle, onPasteBulk, onOpenImport }: {
  proxies: SavedProxyView[]
  activeId?: string
  disabled?: boolean
  onPickSaved: (proxy: SavedProxyView) => void
  /** Returns true when the pasted proxy was saved and bound; false when waiting for manual input (e.g. password). */
  onPasteSingle: (parts: ProxyLineParts) => Promise<boolean>
  onPasteBulk: (text: string) => void
  onOpenImport: () => void
}) {
  const [query, setQuery] = useState('')
  const [open, setOpen] = useState(false)
  const [highlight, setHighlight] = useState(0)
  const [failure, setFailure] = useState<unknown>(null)
  const anchorRef = useRef<HTMLDivElement>(null)
  const feedback = useFieldFeedback()

  const trimmed = query.trim().toLowerCase()
  const filtered = trimmed ? proxies.filter(p => matchesProxyQuery(p, trimmed)) : proxies
  const activeIdx = filtered.length > 0 ? Math.min(highlight, filtered.length - 1) : -1

  const pickSaved = (proxy: SavedProxyView) => {
    setOpen(false)
    setQuery('')
    setFailure(null)
    onPickSaved(proxy)
  }

  const handleSingle = (line: string) => {
    setFailure(null)
    api.parseProxyLine(line)
      .then(parts => onPasteSingle(parts))
      .then(saved => {
        setQuery('')
        setOpen(false)
        if (saved) feedback.done()
      }, (e: unknown) => {
        setFailure(e)
        feedback.failed()
      })
  }

  const handlePaste = (text: string) => {
    const lines = activeLines(text)
    if (lines.length >= 2) {
      setQuery('')
      setOpen(false)
      setFailure(null)
      onPasteBulk(text)
      return
    }
    if (lines.length === 1) {
      setQuery(lines[0])
      handleSingle(lines[0])
    }
  }

  return (
    <SettingsRow title={t('Quick proxy')} icon={<ClipboardPasteIcon />}
      description={t('Paste one line to apply immediately, paste a list to bulk import, or pick a saved proxy.')}
      status={failure === null ? undefined : <FailureNote error={failure} />}
      control={
        <div ref={anchorRef} className="w-72">
          <Popover open={open} onOpenChange={setOpen}>
            <FieldFeedback state={feedback.state} doneLabel={t('Proxy saved')} className="w-full">
              <Input aria-label={t('Paste a proxy or pick from saved…')}
                placeholder={t('Paste a proxy or pick from saved…')}
                value={query} disabled={disabled} autoComplete="off"
                aria-invalid={failure === null ? undefined : true}
                onFocus={() => setOpen(true)}
                onClick={() => setOpen(true)}
                onChange={e => { setQuery(e.currentTarget.value); setHighlight(0); setOpen(true) }}
                onPaste={e => {
                  const text = e.clipboardData.getData('text')
                  const lines = activeLines(text)
                  if (lines.length === 0) return
                  if (lines.length >= 2 || looksLikeProxyLine(lines[0])) {
                    e.preventDefault()
                    handlePaste(text)
                  }
                }}
                onKeyDown={e => {
                  if (e.key === 'Escape' || e.key === 'Tab') { setOpen(false); return }
                  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                    e.preventDefault()
                    setOpen(true)
                    const n = filtered.length
                    if (n > 0) setHighlight((Math.max(activeIdx, 0) + (e.key === 'ArrowDown' ? 1 : n - 1)) % n)
                    return
                  }
                  if (e.key === 'Enter') {
                    e.preventDefault()
                    const trimmedRaw = query.trim()
                    if (open && activeIdx >= 0 && (!trimmedRaw || !looksLikeProxyLine(trimmedRaw))) {
                      pickSaved(filtered[activeIdx])
                    } else if (trimmedRaw) {
                      handlePaste(query)
                    }
                  }
                }} />
            </FieldFeedback>
            <PopoverPopup anchor={anchorRef} align="end" padding="none" className="w-80"
              initialFocus={false} finalFocus={false}>
              <ProxyQuickList filtered={filtered} totalCount={proxies.length} activeId={activeId}
                activeIdx={activeIdx} onHover={setHighlight} onPick={pickSaved}
                onOpenImport={() => { setOpen(false); onOpenImport() }} />
            </PopoverPopup>
          </Popover>
        </div>
      } />
  )
}
