/* Unified Network exit selector for «New profile» (`NewProfileDialog.tsx`):
   `ExitSelect` stays concise with the 5 core exit modes (Offline, Tor network,
   This computer's network, Proxy, WireGuard). Picking Proxy reveals an inline
   box with a searchable, bounded-height saved-proxy list plus a compact line
   input to add a new proxy inline; picking WireGuard reveals an inline `.conf`
   picker whose keys never cross IPC. */
import { type Dispatch, type SetStateAction, useState } from 'react'
import { CheckIcon, FileKey2Icon, GlobeIcon, ShieldIcon, ShieldOffIcon, TerminalIcon, WaypointsIcon } from 'lucide-react'

import {
  api, errorMessage, type PickedWireGuardView, type SavedProxyView, type ServerView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { emptySshExitForm, type SshExitFormState } from '~/shared/ssh-exit-form'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import { NewProfileSshBox } from './NewProfileSshBox'
import type { ExitChoice } from './new-profile-model'

function SavedProxiesList({
  proxies,
  selectedId,
  onSelect,
}: {
  proxies: readonly SavedProxyView[]
  selectedId: string | null
  onSelect: (next: ExitChoice) => void
}) {
  const [query, setQuery] = useState('')
  const needle = query.trim().toLowerCase()
  const filtered = needle
    ? proxies.filter(p =>
      (p.name ?? '').toLowerCase().includes(needle)
      || p.endpoint.toLowerCase().includes(needle)
      || p.kind.toLowerCase().includes(needle),
    )
    : proxies

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-muted-foreground">{t('Saved proxies')}</span>
        {proxies.length > 4 ? (
          <div className="w-48">
            <Input
              size="compact"
              spellCheck={false}
              aria-label={t('Search saved proxies…')}
              placeholder={t('Search saved proxies…')}
              value={query}
              onChange={e => setQuery(e.currentTarget.value)}
            />
          </div>
        ) : null}
      </div>
      <div
        role="group"
        aria-label={t('Saved proxies')}
        className="max-h-44 overflow-y-auto divide-y divide-border/60 rounded-md border border-border/60 bg-field"
      >
        {filtered.length === 0 ? (
          <div className="px-2.5 py-2 text-xs text-muted-foreground">{t('No matching proxies')}</div>
        ) : (
          filtered.map(p => {
            const chosen = selectedId === p.id
            const label = p.name || p.kind.toUpperCase()
            return (
              <Button
                key={p.id}
                variant="ghost"
                size="compact"
                aria-pressed={chosen}
                className={cn(
                  'h-auto w-full justify-between gap-2 rounded-none px-2.5 py-1.5 font-normal',
                  chosen && 'bg-accent/60 text-foreground',
                )}
                onClick={() => onSelect(chosen ? 'new-proxy' : `proxy:${p.id}`)}
              >
                <span className="flex min-w-0 items-center gap-2">
                  <WaypointsIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
                  <span className="min-w-0 truncate text-xs text-foreground">
                    <VisibleText text={label} />
                  </span>
                  <span className="min-w-0 shrink truncate font-mono text-2xs text-muted-foreground">
                    <VisibleText text={p.endpoint} />
                  </span>
                </span>
                <CheckIcon
                  aria-hidden
                  className={cn('size-3.5 shrink-0 text-foreground', chosen ? 'opacity-100' : 'opacity-0')}
                />
              </Button>
            )
          })
        )}
      </div>
    </div>
  )
}

function ProxyInlineBox({
  proxies,
  selectedId,
  line,
  onLine,
  error,
  onError,
  onSelect,
  onAdded,
}: {
  proxies: readonly SavedProxyView[]
  selectedId: string | null
  line: string
  onLine: (next: string) => void
  error: string
  onError: (msg: string) => void
  onSelect: (next: ExitChoice) => void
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
    <div className="flex flex-col gap-2.5 rounded-md border border-border/60 bg-card p-2.5">
      {proxies.length > 0 ? (
        <SavedProxiesList proxies={proxies} selectedId={selectedId} onSelect={onSelect} />
      ) : null}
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

type CoreExitMode = 'none' | 'tor' | 'system' | 'new-proxy' | 'ssh' | 'wireguard'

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
  const isSavedProxy = value.startsWith('proxy:')
  const selectedProxy = isSavedProxy ? proxies.find(p => p.id === value.slice(6)) : undefined
  const modeValue: CoreExitMode = isSavedProxy ? 'new-proxy' : value as CoreExitMode

  const options: SelectOption<CoreExitMode>[] = [
    { value: 'none', label: t('Offline'), icon: <ShieldOffIcon aria-hidden /> },
    { value: 'tor', label: t('Tor network'), icon: <ShieldIcon aria-hidden /> },
    { value: 'system', label: t("This computer's network"), icon: <GlobeIcon aria-hidden /> },
    {
      value: 'new-proxy',
      label: t('Proxy (HTTP / SOCKS5)'),
      triggerLabel: selectedProxy ? (selectedProxy.name || selectedProxy.endpoint) : undefined,
      icon: <WaypointsIcon aria-hidden />,
    },
    { value: 'ssh', label: t('SSH Proxy'), icon: <TerminalIcon aria-hidden /> },
    { value: 'wireguard', label: t('WireGuard'), icon: <ShieldIcon aria-hidden /> },
  ]

  return (
    <SettingsField label={t('Network')}>
      <OptionSelect
        label={t('Network')}
        value={modeValue}
        options={options}
        onChange={next => {
          onClearError()
          if (next === 'new-proxy' && isSavedProxy) return
          onChange(next)
        }}
      />
    </SettingsField>
  )
}

export function ExitInlineDetails({
  value,
  proxies = [],
  servers = [],
  proxyLine,
  onProxyLine,
  proxyError,
  onProxyError,
  pickedWg,
  onPickedWg,
  sshForm,
  onSshForm,
  onChange,
  onProxyAdded,
}: {
  value: ExitChoice
  proxies?: readonly SavedProxyView[]
  servers?: readonly ServerView[]
  proxyLine: string
  onProxyLine: (next: string) => void
  proxyError: string
  onProxyError: (msg: string) => void
  pickedWg: PickedWireGuardView | null
  onPickedWg: (next: PickedWireGuardView | null) => void
  sshForm?: SshExitFormState
  onSshForm?: Dispatch<SetStateAction<SshExitFormState>>
  onChange: (next: ExitChoice) => void
  onProxyAdded: (proxy: SavedProxyView) => void
}) {
  if (value === 'new-proxy' || value.startsWith('proxy:')) {
    return (
      <ProxyInlineBox
        proxies={proxies}
        selectedId={value.startsWith('proxy:') ? value.slice(6) : null}
        line={proxyLine}
        onLine={onProxyLine}
        error={proxyError}
        onError={onProxyError}
        onSelect={onChange}
        onAdded={saved => {
          onProxyAdded(saved)
          onChange(`proxy:${saved.id}`)
        }}
      />
    )
  }
  if (value === 'ssh') {
    return (
      <NewProfileSshBox
        servers={servers}
        form={sshForm ?? emptySshExitForm()}
        error={proxyError}
        onChange={onSshForm ?? (() => {})}
        onError={onProxyError}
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
