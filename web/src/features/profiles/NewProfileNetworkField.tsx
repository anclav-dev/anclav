/* Unified Network exit selector for «New profile» (`NewProfileDialog.tsx`):
   `ExitSelect` stays concise with the 5 core exit modes (Offline, Tor network,
   This computer's network, Proxy, WireGuard). Picking Proxy shows the app's one
   proxy picker (the saved list, «Add new…» saved to it); picking WireGuard
   reveals an inline `.conf` picker whose keys never cross IPC. */
import { type Dispatch, type SetStateAction, useState } from 'react'
import { FileKey2Icon, GlobeIcon, ShieldIcon, ShieldOffIcon, TerminalIcon, WaypointsIcon } from 'lucide-react'

import {
  api, errorMessage, type PickedWireGuardView, type ProxyProtocolChoice, type SavedProxyView, type ServerView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { ProxyPicker } from '~/shared/proxy-pick'
import { TorExitWarning } from '~/shared/tor-exit-warning'
import { emptySshExitForm, type SshExitFormState } from '~/shared/ssh-exit-form'
import { Button } from '~/shared/ui/button'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { PasteWireGuardButton } from '~/shared/wireguard-paste'

import { NewProfileSshBox } from './NewProfileSshBox'
import type { ExitChoice } from './new-profile-model'

/** A proxy for the new profile, with the app's one proxy picker. A pasted line
 *  not added yet is kept by the dialog and saved when the profile is created. */
function ProxyInlineBox({
  proxies,
  selectedId,
  disabled,
  allowLocalDetect,
  line,
  onLine,
  protocol,
  onProtocol,
  error,
  onError,
  onSelect,
  onAdded,
}: {
  proxies: readonly SavedProxyView[]
  selectedId: string | null
  disabled?: boolean
  allowLocalDetect?: boolean
  line: string
  onLine: (next: string) => void
  protocol: ProxyProtocolChoice
  onProtocol?: (next: ProxyProtocolChoice) => void
  error: string
  onError: (msg: string) => void
  onSelect: (next: ExitChoice) => void
  onAdded: (proxy: SavedProxyView) => void
}) {
  return (
    <ProxyPicker proxies={proxies} value={selectedId} disabled={disabled} allowLocalDetect={allowLocalDetect} error={error}
      line={line} onLine={next => { onLine(next); if (error) onError('') }}
      protocol={protocol} onProtocol={onProtocol ? next => { onProtocol(next); if (error) onError('') } : undefined}
      onStartAdd={() => { onSelect('new-proxy'); if (error) onError('') }}
      onPick={p => { onSelect(`proxy:${p.id}`); if (error) onError('') }} onAdded={onAdded} />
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
      {error ? <span className="text-xs text-destructive-foreground"><VisibleText text={error} /></span> : null}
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
  // Changing the exit to Tor asks first (TorExitWarning).
  const [askTor, setAskTor] = useState(false)
  const isSavedProxy = value.startsWith('proxy:')
  const selectedProxy = isSavedProxy ? proxies.find(p => p.id === value.slice(6)) : undefined
  const modeValue: CoreExitMode = isSavedProxy ? 'new-proxy' : value as CoreExitMode

  const options: SelectOption<CoreExitMode>[] = [
    { value: 'none', label: t('Offline'), icon: <ShieldOffIcon aria-hidden />, tip: t('No internet at all inside the machine') },
    { value: 'tor', label: t('Tor network'), icon: <ShieldIcon aria-hidden />, tip: t('Hides where you are; slower, and some sites block it') },
    { value: 'system', label: t("This computer's network"), icon: <GlobeIcon aria-hidden />, tip: t('Goes out like your own computer: sites see your address') },
    {
      value: 'new-proxy',
      label: t('Proxy (HTTP / SOCKS5)'),
      triggerLabel: selectedProxy ? (selectedProxy.name || selectedProxy.endpoint) : undefined,
      icon: <WaypointsIcon aria-hidden />,
      tip: t('Goes out through a proxy server you have'),
    },
    { value: 'ssh', label: t('SSH Proxy'), icon: <TerminalIcon aria-hidden />, tip: t('Goes out through your own server, over SSH') },
    { value: 'wireguard', label: t('WireGuard'), icon: <ShieldIcon aria-hidden />, tip: t('Goes out through a WireGuard VPN, from its config file') },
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
          if (next === 'tor' && value !== 'tor') setAskTor(true)
          else onChange(next)
        }}
      />
      <TorExitWarning open={askTor} onClose={() => setAskTor(false)} onConfirm={() => onChange('tor')} />
    </SettingsField>
  )
}

export function ExitInlineDetails({
  value,
  disabled,
  proxies = [],
  servers = [],
  proxyLine,
  onProxyLine,
  proxyProtocol = 'auto',
  onProxyProtocol,
  proxyError,
  onProxyError,
  pickedWg,
  onPickedWg,
  sshForm,
  onSshForm,
  onChange,
  onProxyAdded,
  placedOn,
  allowLocalDetect,
}: {
  value: ExitChoice
  disabled?: boolean
  proxies?: readonly SavedProxyView[]
  servers?: readonly ServerView[]
  proxyLine: string
  onProxyLine: (next: string) => void
  proxyProtocol?: ProxyProtocolChoice
  onProxyProtocol?: (next: ProxyProtocolChoice) => void
  proxyError: string
  onProxyError: (msg: string) => void
  pickedWg: PickedWireGuardView | null
  onPickedWg: (next: PickedWireGuardView | null) => void
  sshForm?: SshExitFormState
  onSshForm?: Dispatch<SetStateAction<SshExitFormState>>
  onChange: (next: ExitChoice) => void
  onProxyAdded: (proxy: SavedProxyView) => void
  /** The server the new profile goes on, if any. */
  placedOn?: string
  /** Explicit local-profile flag (preferred over `placedOn` when servers are loading/empty). */
  allowLocalDetect?: boolean
}) {
  if (value === 'new-proxy' || value.startsWith('proxy:')) {
    return (
      <ProxyInlineBox
        proxies={proxies}
        selectedId={value.startsWith('proxy:') ? value.slice(6) : null}
        disabled={disabled}
        allowLocalDetect={allowLocalDetect ?? !placedOn}
        line={proxyLine}
        onLine={onProxyLine}
        protocol={proxyProtocol}
        onProtocol={onProxyProtocol}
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
    if (placedOn === '') {
      return (
        <p className="text-xs text-muted-foreground">
          {t('Choose a server first to configure the SSH Proxy exit.')}
        </p>
      )
    }
    return (
      <NewProfileSshBox
        servers={servers}
        form={sshForm ?? emptySshExitForm()}
        error={proxyError}
        onChange={onSshForm ?? (() => {})}
        onError={onProxyError}
        placedOn={placedOn}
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
