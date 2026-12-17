/* Compact top-bar Ports item + popover for an active profile: shows live
   listening / forwarded ports (`:3000` or `{n} ports`) and lets the user
   Open (`api.openForwardedPort`) or copy its address without leaving Terminal; its
   foot opens the profile settings at Ports. */
import { useEffect, useRef, useState } from 'react'
import { CableIcon, CopyIcon, ExternalLinkIcon } from 'lucide-react'

import type { ProfileView } from '~/features/profile'
import { api, type PortView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useProfileState } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import { showError } from '~/shared/ui/error-toast'
import { Popover, PopoverPopup, PopoverTrigger } from '~/shared/ui/popover'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { FullText, Hint } from '~/shared/ui/hint'

import { OpenSettingsFoot, PopoverHead } from './TopBarFacts'

function useProfilePorts(profileId: string, running: boolean): PortView[] {
  const [state, setState] = useState<{ id: string; ports: PortView[] }>({ id: profileId, ports: [] })

  useEffect(() => {
    if (!running) return
    let active = true
    api.getProfile(profileId).then(
      detail => {
        if (active) setState({ id: profileId, ports: detail.ports ?? [] })
      },
      () => {},
    )
    const stop = api.onPorts(change => {
      if (change.id === profileId) setState({ id: profileId, ports: change.ports })
    })
    return () => {
      active = false
      stop()
    }
  }, [profileId, running])

  if (!running || state.id !== profileId) return []
  return state.ports.filter(p => p.listening || p.hostPort !== undefined)
}

/** One forwarded port in the popover: where it is, «Open» and «Copy address»
 *  (no hints on them: their words say it, and a hint opening on focus would
 *  take the popover's Esc). */
function PortRow({ row, busyKey, onOpen, onCopy }: {
  row: PortView
  busyKey: string | null
  onOpen: () => void
  onCopy: () => void
}) {
  const opening = busyKey === `open:${row.guestPort}`
  const copying = busyKey === `copy:${row.guestPort}`
  return (
    <div className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
      <div className="flex min-w-0 flex-1 flex-col">
        <span className="flex items-center gap-1.5 font-mono text-foreground tabular-nums">
          <span>:{row.guestPort}</span>
          {row.process ? (
            <FullText text={row.process} className="font-sans text-muted-foreground" />
          ) : null}
        </span>
        {row.hostPort !== undefined ? (
          <span className="font-mono text-2xs text-muted-foreground tabular-nums">
            127.0.0.1:{row.hostPort}
          </span>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-1">
        <Button size="micro" variant="outline" disabled={busyKey !== null} onClick={onOpen}>
          {opening ? <Spinner size="xs" /> : <ExternalLinkIcon aria-hidden />}
          {t('Open')}
        </Button>
        <Button size="micro" variant="ghost" disabled={busyKey !== null} onClick={onCopy}>
          {copying ? <Spinner size="xs" /> : <CopyIcon aria-hidden />}
          {t('Copy address')}
        </Button>
      </div>
    </div>
  )
}

export function WorkspacePortsChip({ profileId, onOpenSettings }: {
  profileId: string
  /** Opens the expanded profile settings at a section (here: Ports). */
  onOpenSettings?: (view: ProfileView) => void
}) {
  const profileState = useProfileState(profileId)
  const running = profileState === undefined || profileState === 'running'
  const ports = useProfilePorts(profileId, running)
  const [busyKey, setBusyKey] = useState<string | null>(null)
  const [open, setOpen] = useState(false)
  const body = useRef<HTMLDivElement>(null)

  if (ports.length === 0) {
    // Gone while open (a dev server restarting): it must not come back open
    // by itself, taking the focus, when a port shows again.
    if (open) setOpen(false)
    if (busyKey !== null) setBusyKey(null)
    return null
  }

  const label = ports.length === 1
    ? `:${ports[0].guestPort}`
    : tn(ports.length, { one: '{n} port', other: '{n} ports' })

  const openPort = (guestPort: number) => {
    const key = `open:${guestPort}`
    setBusyKey(key)
    api.openForwardedPort(profileId, guestPort)
      .catch((e: unknown) => showError(e))
      .finally(() => setBusyKey(null))
  }

  const copyPortUrl = async (row: PortView) => {
    const key = `copy:${row.guestPort}`
    setBusyKey(key)
    try {
      const hostPort = row.hostPort ?? await api.portOpen(profileId, row.guestPort)
      const address = `127.0.0.1:${hostPort}`
      await clipboard.write(`http://${address}`)
      showToast(t('Copied {address}', { address }))
    } catch (e: unknown) {
      showError(e)
    } finally {
      setBusyKey(null)
    }
  }

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <Hint side="bottom" text={open ? '' : t('Programs in this machine you can open from your computer')}>
      <PopoverTrigger
        render={
          <Button
            size="xs"
            variant="ghost-muted"
            aria-label={t('Forwarded ports: {label}', { label })}
            className="shrink-0 @max-[560px]/topbar:hidden"
          />
        }
      >
        <CableIcon aria-hidden />
        {ports.length === 1 ? (
          <span className="font-mono tabular-nums">{label}</span>
        ) : (
          <>
            <span className="tabular-nums @max-[680px]/topbar:hidden">{label}</span>
            <span className="hidden tabular-nums @max-[680px]/topbar:inline">{ports.length}</span>
          </>
        )}
      </PopoverTrigger>
      </Hint>
      <PopoverPopup align="start" width="lg" padding="none" aria-label={t('Open ports')} initialFocus={body}>
        <div ref={body} tabIndex={-1} data-topbar-popover="ports" className="flex flex-col outline-none">
          <PopoverHead icon={<CableIcon aria-hidden />} title={t('Open ports')} note={t('Visible from this computer')} />
          <div className="divide-y divide-border/60">
            {ports.map(row => (
              <PortRow key={row.guestPort} row={row} busyKey={busyKey}
                onOpen={() => openPort(row.guestPort)} onCopy={() => { void copyPortUrl(row) }} />
            ))}
          </div>
          {onOpenSettings ? (
            <OpenSettingsFoot icon={<CableIcon aria-hidden />} label={t('Open ports settings')}
              onOpen={() => { setOpen(false); onOpenSettings('ports') }} />
          ) : null}
        </div>
      </PopoverPopup>
    </Popover>
  )
}
