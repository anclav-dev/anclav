/* 1-click discovery of running local VPN / proxy clients on 127.0.0.1 (ADR 0039).
   Shared by `ProxyPicker` (local profiles / entry hops) and `ProxyLibrarySection`. */
import { useEffect, useRef, useState } from 'react'
import { CheckIcon, RadarIcon } from 'lucide-react'

import { api, errorMessage, type DetectedLocalProxyView, type SavedProxyView } from './api'
import { t } from './i18n'
import { cn } from './lib/cn'
import { Badge } from './ui/badge'
import { Button } from './ui/button'
import { Spinner } from './ui/spinner'
import { VisibleText } from './ui/visible-text'

function findMatchingSaved(
  item: DetectedLocalProxyView,
  savedProxies?: readonly SavedProxyView[] | null,
): SavedProxyView | undefined {
  if (!savedProxies) return undefined
  if (item.savedProxyId) {
    const byId = savedProxies.find(p => p.id === item.savedProxyId)
    if (byId) return byId
  }
  return savedProxies.find(p =>
    p.kind === item.kind && p.endpoint === item.endpoint && (!item.requiresAuth || p.hasPassword),
  )
}

const rowKey = (item: DetectedLocalProxyView) => `${item.kind}:${item.port}`

function DetectedProxyRow({
  item, mode, saved, alreadySavedInLibrary, connecting, disabled, onSelect, onRequireAuth,
}: {
  item: DetectedLocalProxyView
  mode: 'pick' | 'library'
  saved: SavedProxyView | undefined
  alreadySavedInLibrary: boolean
  connecting: boolean
  disabled?: boolean
  onSelect: () => void
  onRequireAuth?: (item: DetectedLocalProxyView) => void
}) {
  const kindLabel = item.kind === 'socks5' ? 'SOCKS5' : 'HTTP'
  const needsAuth = item.requiresAuth && !saved?.hasPassword
  const label = `${item.appHint} · ${item.endpoint} · ${kindLabel}`

  return (
    <div className="flex items-center justify-between gap-2 px-2.5 py-1.5">
      <div className="flex min-w-0 items-center gap-1.5">
        <span className="truncate text-xs text-foreground"><VisibleText text={label} /></span>
        {needsAuth ? <Badge size="sm" variant="warning">{t('Auth required')}</Badge> : null}
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        {needsAuth ? (
          onRequireAuth ? (
            <Button size="xs" variant="outline" disabled={disabled || connecting} onClick={() => onRequireAuth(item)}>
              {t('Enter credentials')}
            </Button>
          ) : null
        ) : mode === 'library' && alreadySavedInLibrary ? (
          <Badge size="sm" variant="quiet"><CheckIcon aria-hidden />{t('Saved')}</Badge>
        ) : (
          <Button size="xs" variant="outline" disabled={disabled || connecting} onClick={onSelect}>
            {connecting ? <Spinner size="xs" /> : null}
            {mode === 'library' ? t('Add') : t('Connect')}
          </Button>
        )}
      </div>
    </div>
  )
}

function LocalVpnDetectResults({
  showEmpty, items, mode, savedProxies, savedKeys, connectingKey, disabled, onConnect, onRequireAuth,
}: {
  showEmpty: boolean
  items: DetectedLocalProxyView[]
  mode: 'pick' | 'library'
  savedProxies?: readonly SavedProxyView[] | null
  savedKeys: ReadonlySet<string>
  connectingKey: string | null
  disabled?: boolean
  onConnect: (item: DetectedLocalProxyView) => void
  onRequireAuth?: (item: DetectedLocalProxyView) => void
}) {
  const showPanel = showEmpty || items.length > 0
  return (
    <div
      aria-hidden={!showPanel || undefined}
      className={cn(
        'grid transition-[grid-template-rows,opacity] duration-popup ease-out motion-reduce:transition-none',
        showPanel ? 'grid-rows-[1fr] opacity-100' : 'pointer-events-none grid-rows-[0fr] opacity-0',
      )}
    >
      <div className="min-h-0 overflow-hidden">
        {showEmpty ? (
          <p className="pt-1.5 text-2xs text-muted-foreground">
            {t('No local VPN proxy found on 127.0.0.1. Enable the local SOCKS5/HTTP port in your VPN app (Clash, v2rayN, Hiddify, Amnezia, Nekoray) and scan again.')}
          </p>
        ) : items.length > 0 ? (
          <div className="pt-1.5">
            <div className="flex flex-col divide-y divide-border/60 rounded-md border border-border/60 bg-field">
              {items.map(item => {
                const key = rowKey(item)
                const matched = findMatchingSaved(item, savedProxies)
                const alreadySavedInLibrary = savedProxies != null
                  ? Boolean(matched)
                  : (Boolean(item.savedProxyId) || savedKeys.has(key))
                return (
                  <DetectedProxyRow
                    key={key} item={item} mode={mode} saved={matched}
                    alreadySavedInLibrary={alreadySavedInLibrary}
                    connecting={connectingKey === key} disabled={disabled || connectingKey !== null}
                    onSelect={() => { onConnect(item) }} onRequireAuth={onRequireAuth}
                  />
                )
              })}
            </div>
          </div>
        ) : null}
      </div>
    </div>
  )
}

export function LocalVpnDetect({
  mode = 'pick', savedProxies, disabled, onPick, onRequireAuth, className,
}: {
  /** `pick` connects/binds in one click; `library` saves into the shared proxy library. */
  mode?: 'pick' | 'library'
  savedProxies?: readonly SavedProxyView[] | null
  disabled?: boolean
  onPick: (proxy: SavedProxyView) => void
  /** Invoked for auth-required proxies so callers can pre-fill `NewProxyLine` for credentials. */
  onRequireAuth?: (item: DetectedLocalProxyView) => void
  className?: string
}) {
  const [scanning, setScanning] = useState(false)
  const [scanned, setScanned] = useState(false)
  const [items, setItems] = useState<DetectedLocalProxyView[]>([])
  const [connectingKey, setConnectingKey] = useState<string | null>(null)
  const [savedKeys, setSavedKeys] = useState<Set<string>>(() => new Set())
  const [failure, setFailure] = useState('')
  const mountedRef = useRef(true)
  const scanIdRef = useRef(0)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false; scanIdRef.current += 1 }
  }, [])

  const scan = async () => {
    if (disabled || scanning) return
    const id = ++scanIdRef.current
    setScanning(true)
    setFailure('')
    setSavedKeys(new Set())
    try {
      const detected = await api.detectLocalProxies()
      if (!mountedRef.current || scanIdRef.current !== id) return
      setItems(detected)
      setScanned(true)
    } catch (e: unknown) {
      if (mountedRef.current && scanIdRef.current === id) setFailure(errorMessage(e))
    } finally {
      if (mountedRef.current && scanIdRef.current === id) setScanning(false)
    }
  }

  const connect = async (item: DetectedLocalProxyView) => {
    if (disabled || connectingKey !== null) return
    const existing = findMatchingSaved(item, savedProxies)
    if (item.requiresAuth && !existing?.hasPassword) { onRequireAuth?.(item); return }
    if (existing) { onPick(existing); return }
    const key = rowKey(item)
    setConnectingKey(key)
    setFailure('')
    try {
      const saved = await api.saveProxy({ name: item.appHint, kind: item.kind, endpoint: item.endpoint, names: 'proxy' })
      if (!mountedRef.current) return
      setSavedKeys(prev => new Set([...prev, key]))
      onPick(saved)
    } catch (e: unknown) {
      if (mountedRef.current) setFailure(errorMessage(e))
    } finally {
      if (mountedRef.current) setConnectingKey(null)
    }
  }

  const showEmpty = scanned && items.length === 0 && !failure

  return (
    <div className={cn('flex flex-col', className)}>
      <div className="flex flex-wrap items-center gap-2">
        <Button size="xs" variant="outline" disabled={disabled || scanning || connectingKey !== null} onClick={() => { void scan() }}>
          <span className="inline-flex size-3.5 shrink-0 items-center justify-center">
            {scanning ? <Spinner size="xs" /> : <RadarIcon aria-hidden />}
          </span>
          <span className="inline-grid text-start">
            <span className={cn('col-start-1 row-start-1 transition-opacity duration-hover ease-out motion-reduce:transition-none', scanning ? 'opacity-0' : 'opacity-100')}>
              {t('Detect local VPN')}
            </span>
            <span aria-hidden={!scanning || undefined} className={cn('col-start-1 row-start-1 transition-opacity duration-hover ease-out motion-reduce:transition-none', scanning ? 'opacity-100' : 'opacity-0')}>
              {t('Scanning…')}
            </span>
          </span>
        </Button>
        {failure ? <span className="animate-fade-in text-2xs text-destructive-foreground motion-reduce:animate-none"><VisibleText text={failure} /></span> : null}
      </div>
      <LocalVpnDetectResults
        showEmpty={showEmpty} items={items} mode={mode} savedProxies={savedProxies}
        savedKeys={savedKeys} connectingKey={connectingKey} disabled={disabled}
        onConnect={item => { void connect(item) }} onRequireAuth={onRequireAuth}
      />
    </div>
  )
}
