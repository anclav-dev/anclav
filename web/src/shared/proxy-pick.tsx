/* The one proxy picker of the app: wherever a proxy is chosen (a profile's
   exit, a new profile, an entry hop, a server's route, «Add server»), the
   person picks one from their saved proxy list, or «Add new…» at its end: a
   pasted line is read by the core, auto-detected through the effective entry
   hop when no scheme is given (never silently defaulting to SOCKS5), saved to
   the list, then picked. A proxy kept from before shows as «typed in». */
import { useEffect, useRef, useState } from 'react'
import { PlusIcon, WaypointsIcon } from 'lucide-react'

import {
  api, errorMessage, type ProxyProtocolChoice, type SavedProxyView,
} from './api'
import { hasFlag } from './flag-svgs'
import { t } from './i18n'
import { cn } from './lib/cn'
import { LocalVpnDetect } from './local-vpn-detect'
import { explicitProxyScheme, resolveProxyLine } from './proxy-protocol'
import { Button } from './ui/button'
import { Flag } from './ui/flag'
import { Input } from './ui/input'
import { OptionSelect, type SelectOption } from './ui/option-select'
import { Spinner } from './ui/spinner'
import { Toggle, ToggleGroup } from './ui/toggle-group'
import { VisibleText } from './ui/visible-text'

const ADD_NEW = '\u0000add'
const TYPED = '\u0000typed'

function kindWord(p: SavedProxyView): string {
  return p.kind === 'socks5' ? 'SOCKS5' : 'HTTP'
}

function isProtocolChoice(v: string | undefined): v is ProxyProtocolChoice {
  return v === 'auto' || v === 'socks5' || v === 'http'
}

export function ProxyPicker({
  proxies, value, typed, disabled, profileId, forEntryHop, allowLocalDetect = true, protocol, onProtocol, onPick, onAdded, onStartAdd, line, onLine, error,
}: {
  /** The saved proxies; null while they load. */
  proxies: readonly SavedProxyView[] | null
  /** The picked proxy's id; null when none is. */
  value: string | null
  /** A proxy kept from before (typed by hand) that is not in the list. */
  typed?: string | null
  disabled?: boolean
  /** Profile whose effective entry hop is used when auto-detecting a new proxy. */
  profileId?: string
  /** True when picking an entry hop or server route (skips remote probing of local hosts). */
  forEntryHop?: boolean
  /** Show 1-click local VPN/proxy discovery on 127.0.0.1 (false for remote server profiles). */
  allowLocalDetect?: boolean
  /** Selected protocol for schemeless lines (`auto` by default). */
  protocol?: ProxyProtocolChoice
  onProtocol?: (next: ProxyProtocolChoice) => void
  onPick: (proxy: SavedProxyView) => void
  /** A proxy «Add new…» saved to the list (it is then picked too). */
  onAdded?: (proxy: SavedProxyView) => void
  /** Called when the person switches to «Add new…» so callers can clear a prior selection. */
  onStartAdd?: () => void
  /** The pasted line, when the place keeps it itself. */
  line?: string
  onLine?: (line: string) => void
  /** What the place said of the pasted line. */
  error?: string
}) {
  const [addingAsked, setAdding] = useState(false)
  const [ownLine, setOwnLine] = useState('')
  const [ownProtocol, setOwnProtocol] = useState<ProxyProtocolChoice>('auto')
  const [authNotice, setAuthNotice] = useState('')
  const activeLine = line ?? ownLine
  const setActiveLine = (next: string) => {
    setAuthNotice('')
    if (onLine) onLine(next)
    else setOwnLine(next)
  }
  const activeProtocol = protocol ?? ownProtocol
  const setActiveProtocol = (next: ProxyProtocolChoice) => {
    if (onProtocol) onProtocol(next)
    else setOwnProtocol(next)
  }
  // With nothing saved yet, adding one is the only way: its line shows at once.
  const adding = addingAsked || (proxies !== null && proxies.length === 0 && !value && !typed)
  const current = adding ? ADD_NEW : value ?? (typed ? TYPED : '')
  const options: SelectOption<string>[] = [
    ...(current === '' ? [{ value: '', label: proxies === null ? t('Loading…') : t('Choose a proxy'), disabled: true }] : []),
    ...(typed ? [{ value: TYPED, label: typed, detail: t('typed in'), icon: <WaypointsIcon aria-hidden /> }] : []),
    ...(proxies ?? []).map(p => ({
      value: p.id,
      label: p.name || p.endpoint,
      detail: p.name ? `${kindWord(p)} · ${p.endpoint}` : kindWord(p),
      // Where it last came out, as everywhere a country shows (one Flag).
      icon: hasFlag(p.lastCheck?.country) ? <Flag code={p.lastCheck?.country} /> : <WaypointsIcon aria-hidden />,
    })),
    { value: ADD_NEW, label: t('Add new…'), icon: <PlusIcon aria-hidden />, separatorBefore: Boolean(typed) || Boolean(proxies?.length) },
  ]
  const choose = (next: string) => {
    if (next === ADD_NEW) {
      setAdding(true)
      onStartAdd?.()
    } else {
      const picked = proxies?.find(p => p.id === next)
      if (picked) { setAdding(false); setAuthNotice(''); setOwnLine(''); setOwnProtocol('auto'); onPick(picked) }
    }
  }
  const lineError = error || authNotice || undefined
  return (
    <div className="flex w-full min-w-0 flex-col gap-1.5">
      <OptionSelect label={t('Proxy')} className="w-full max-w-sm" value={current} options={options}
        disabled={disabled || proxies === null} onChange={choose} />
      {adding ? (
        <NewProxyLine disabled={disabled} profileId={profileId} forEntryHop={forEntryHop}
          protocol={activeProtocol} onProtocol={setActiveProtocol} line={activeLine} onLine={setActiveLine} error={lineError}
          onSaved={saved => { setAdding(false); setAuthNotice(''); onAdded?.(saved); onPick(saved) }} />
      ) : error ? (
        <span className="text-2xs text-destructive-foreground"><VisibleText text={error} /></span>
      ) : null}
      {allowLocalDetect ? (
        <LocalVpnDetect
          mode="pick"
          className="max-w-sm"
          savedProxies={proxies}
          disabled={disabled || proxies === null}
          onPick={saved => { setAdding(false); setAuthNotice(''); onAdded?.(saved); onPick(saved) }}
          onRequireAuth={item => {
            setAdding(true)
            onStartAdd?.()
            setActiveLine(`${item.kind}://${item.endpoint}`)
            setActiveProtocol(item.kind)
            setAuthNotice(t('This local proxy requires authentication. Add user:pass@ before the address.'))
          }}
        />
      ) : null}
    </div>
  )
}

function ProtocolToggleRow({
  shownProtocol, explicit, disabled, onSelect,
}: {
  shownProtocol: ProxyProtocolChoice
  explicit: 'http' | 'socks5' | null
  disabled: boolean
  onSelect: (next: ProxyProtocolChoice) => void
}) {
  return (
    <div className="flex flex-wrap items-center gap-2">
      <ToggleGroup
        aria-label={t('Proxy protocol')}
        variant="segmented"
        value={[shownProtocol]}
        disabled={disabled || explicit !== null}
        onValueChange={next => {
          const picked = next[0]
          if (isProtocolChoice(picked)) onSelect(picked)
        }}
      >
        <Toggle value="auto" size="xs">{t('Auto')}</Toggle>
        <Toggle value="socks5" size="xs">SOCKS5</Toggle>
        <Toggle value="http" size="xs">HTTP</Toggle>
      </ToggleGroup>
      {explicit ? (
        <span className="text-2xs text-muted-foreground">
          {t('From URL ({kind})', { kind: explicit === 'http' ? 'HTTP' : 'SOCKS5' })}
        </span>
      ) : null}
    </div>
  )
}

/** A pasted proxy line, auto-detected (or explicitly typed) and saved to the proxy list. */
export function NewProxyLine({
  disabled, profileId, forEntryHop, protocol, onProtocol, onSaved, line, onLine, error, className,
}: {
  disabled?: boolean
  profileId?: string
  forEntryHop?: boolean
  protocol?: ProxyProtocolChoice
  onProtocol?: (next: ProxyProtocolChoice) => void
  onSaved: (proxy: SavedProxyView) => void
  line?: string
  onLine?: (line: string) => void
  error?: string
  className?: string
}) {
  const [ownLine, setOwnLine] = useState('')
  const [ownProtocol, setOwnProtocol] = useState<ProxyProtocolChoice>('auto')
  const text = line ?? ownLine
  const setText = (next: string) => (onLine ? onLine(next) : setOwnLine(next))
  const choice = protocol ?? ownProtocol
  const setChoice = (next: ProxyProtocolChoice) => (onProtocol ? onProtocol(next) : setOwnProtocol(next))
  const [busy, setBusy] = useState(false)
  const [detecting, setDetecting] = useState(false)
  const [failure, setFailure] = useState('')
  const mountedRef = useRef(true)
  const reqIdRef = useRef(0)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false; reqIdRef.current += 1 }
  }, [])
  useEffect(() => () => { reqIdRef.current += 1 }, [profileId])

  const cancelPending = () => {
    reqIdRef.current += 1
    if (busy) setBusy(false)
    if (detecting) setDetecting(false)
  }

  const said = failure || error || ''
  const explicit = explicitProxyScheme(text)
  const shownProtocol: ProxyProtocolChoice = explicit ?? choice

  const save = async () => {
    const trimmed = text.trim()
    if (!trimmed || busy || disabled) return
    const reqId = ++reqIdRef.current
    const isStale = () => !mountedRef.current || reqIdRef.current !== reqId
    setBusy(true)
    setFailure('')
    try {
      const resolved = await resolveProxyLine(trimmed, choice, {
        profileId, forEntryHop, onDetecting: d => { if (!isStale()) setDetecting(d) },
      })
      if (isStale()) return
      const saved = await api.saveProxy({
        kind: resolved.kind, endpoint: resolved.endpoint, user: resolved.user, password: resolved.password, names: 'proxy',
      })
      if (isStale()) return
      setText('')
      onSaved(saved)
    } catch (e: unknown) {
      if (!isStale()) setFailure(errorMessage(e))
    } finally {
      if (!isStale()) { setDetecting(false); setBusy(false) }
    }
  }

  return (
    <div className={cn('flex max-w-sm flex-col gap-1.5', className)}>
      <div className="flex items-center gap-2">
        <Input size="compact" type="password" font="mono" autoComplete="off" disabled={disabled || busy}
          aria-label={t('Paste a proxy line')} aria-invalid={said ? true : undefined}
          placeholder="socks5://user:pass@host:port" value={text}
          onChange={e => { cancelPending(); setText(e.currentTarget.value); setFailure('') }}
          onKeyDown={e => { if (e.key === 'Enter') { e.preventDefault(); void save() } }} />
        <Button size="xs" disabled={disabled || busy || !text.trim()} onClick={() => { void save() }}>
          {busy ? <Spinner size="xs" /> : null}
          {detecting ? t('Detecting…') : t('Add')}
        </Button>
      </div>
      <ProtocolToggleRow
        shownProtocol={shownProtocol} explicit={explicit} disabled={Boolean(disabled || busy)}
        onSelect={picked => { cancelPending(); setChoice(picked); setFailure('') }}
      />
      <span className="text-2xs text-muted-foreground">
        {said ? <span className="text-destructive-foreground"><VisibleText text={said} /></span>
          : t('A proxy URL or host:port:user:pass; it is saved to your proxy list.')}
      </span>
    </div>
  )
}
