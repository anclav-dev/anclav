/* Unified Network exit selector for «New profile» (`NewProfileDialog.tsx`):
   one clean dropdown containing Offline, Direct, Proxy (HTTP / SOCKS5),
   WireGuard, and any already-saved proxies from the Proxy Library. Picking
   Proxy reveals an inline paste box (can save right away or apply on Create);
   picking WireGuard reveals an inline `.conf` picker whose keys never cross IPC. */
import { useState } from 'react'
import { FileKey2Icon, GlobeIcon, ShieldIcon, ShieldOffIcon, WaypointsIcon } from 'lucide-react'

import {
  api, errorMessage, type PickedWireGuardView, type SavedProxyView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import type { ExitChoice } from './new-profile-model'

function ProxyInlineBox({
  line,
  onLine,
  error,
  onError,
  onAdded,
}: {
  line: string
  onLine: (next: string) => void
  error: string
  onError: (msg: string) => void
  onAdded: (proxy: SavedProxyView) => void
}) {
  const [parsing, setParsing] = useState(false)

  const saveProxyLine = async (raw: string) => {
    const text = raw.trim()
    if (!text || parsing) return
    setParsing(true)
    onError('')
    try {
      const parts = await api.parseProxyLine(text)
      const saved = await api.saveProxy({
        kind: parts.kind ?? 'socks5',
        endpoint: parts.endpoint,
        user: parts.user,
        password: parts.password,
        names: 'proxy',
      })
      onAdded(saved)
      onLine('')
    } catch (e: unknown) {
      onError(errorMessage(e))
    } finally {
      setParsing(false)
    }
  }

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center gap-2">
        <Input
          size="compact"
          type="password"
          font="mono"
          autoComplete="off"
          aria-label={t('Paste a proxy line')}
          aria-invalid={error ? true : undefined}
          placeholder="socks5://user:pass@host:port"
          value={line}
          onChange={e => {
            onLine(e.currentTarget.value)
            if (error) onError('')
          }}
          onKeyDown={e => {
            if (e.key === 'Enter') {
              e.preventDefault()
              void saveProxyLine(line)
            }
          }}
        />
        <Button size="xs" disabled={!line.trim() || parsing} onClick={() => { void saveProxyLine(line) }}>
          {parsing ? <Spinner size="xs" /> : null}
          {t('Add')}
        </Button>
      </div>
      {error ? (
        <span className="text-xs text-destructive-foreground">{error}</span>
      ) : (
        <span className="text-2xs text-muted-foreground">
          {t('Paste a proxy URL or host:port:user:pass; saved automatically when you create the profile.')}
        </span>
      )}
    </div>
  )
}

function WireGuardInlineBox({
  picked,
  onPicked,
  error,
  onError,
}: {
  picked: PickedWireGuardView | null
  onPicked: (next: PickedWireGuardView | null) => void
  error: string
  onError: (msg: string) => void
}) {
  const [picking, setPicking] = useState(false)

  const choose = async () => {
    if (picking) return
    setPicking(true)
    onError('')
    try {
      const next = await api.pickServerWireguard()
      if (next) onPicked(next)
    } catch (e: unknown) {
      onError(errorMessage(e))
    } finally {
      setPicking(false)
    }
  }

  const paste = async (text: string) => {
    onError('')
    try {
      const next = await api.parseWireguardText(text)
      onPicked(next)
    } catch (e: unknown) {
      onError(errorMessage(e))
      throw e
    }
  }

  return (
    <div className="flex flex-col gap-1.5 rounded-md border border-input bg-field px-3 py-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <FileKey2Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
          {picked ? (
            <div className="flex min-w-0 flex-col font-mono">
              <span className="truncate text-xs text-foreground"><VisibleText text={picked.endpoint} /></span>
              <span className="truncate text-2xs text-muted-foreground"><VisibleText text={picked.address} /></span>
            </div>
          ) : (
            <span className="truncate text-xs text-muted-foreground">
              {t('Choose a WireGuard .conf file')}
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          <PasteWireGuardButton disabled={picking} onApply={paste} />
          <Button size="xs" variant="outline" disabled={picking} onClick={() => { void choose() }}>
            {picking ? <Spinner size="xs" /> : null}
            {picked ? t('Change…') : t('Choose .conf…')}
          </Button>
        </div>
      </div>
      {error ? <span className="text-xs text-destructive-foreground">{error}</span> : null}
    </div>
  )
}

export function ExitSelect({
  value,
  proxies,
  onChange,
  onClearError,
}: {
  value: ExitChoice
  proxies: readonly SavedProxyView[]
  onChange: (next: ExitChoice) => void
  onClearError: () => void
}) {
  const options: SelectOption<ExitChoice>[] = [
    { value: 'none', label: t('Offline'), icon: <ShieldOffIcon aria-hidden /> },
    { value: 'tor', label: t('Tor network'), icon: <ShieldIcon aria-hidden /> },
    { value: 'system', label: t("This computer's network"), icon: <GlobeIcon aria-hidden /> },
    { value: 'new-proxy', label: t('Proxy (HTTP / SOCKS5)'), icon: <WaypointsIcon aria-hidden /> },
    { value: 'wireguard', label: t('WireGuard'), icon: <ShieldIcon aria-hidden /> },
    ...proxies.map((p): SelectOption<ExitChoice> => ({
      value: `proxy:${p.id}`,
      group: t('Saved proxies'),
      label: p.name || p.kind.toUpperCase(),
      detail: p.endpoint,
      icon: <WaypointsIcon aria-hidden />,
    })),
  ]

  return (
    <SettingsField label={t('Network')}>
      <OptionSelect
        label={t('Network')}
        value={value}
        options={options}
        onChange={next => {
          onClearError()
          onChange(next)
        }}
      />
    </SettingsField>
  )
}

export function ExitInlineDetails({
  value,
  proxyLine,
  onProxyLine,
  proxyError,
  onProxyError,
  pickedWg,
  onPickedWg,
  onChange,
  onProxyAdded,
}: {
  value: ExitChoice
  proxyLine: string
  onProxyLine: (next: string) => void
  proxyError: string
  onProxyError: (msg: string) => void
  pickedWg: PickedWireGuardView | null
  onPickedWg: (next: PickedWireGuardView | null) => void
  onChange: (next: ExitChoice) => void
  onProxyAdded: (proxy: SavedProxyView) => void
}) {
  if (value === 'new-proxy') {
    return (
      <ProxyInlineBox
        line={proxyLine}
        onLine={onProxyLine}
        error={proxyError}
        onError={onProxyError}
        onAdded={saved => {
          onProxyAdded(saved)
          onChange(`proxy:${saved.id}`)
        }}
      />
    )
  }
  if (value === 'wireguard') {
    return (
      <WireGuardInlineBox
        picked={pickedWg}
        onPicked={onPickedWg}
        error={proxyError}
        onError={onProxyError}
      />
    )
  }
  return null
}
