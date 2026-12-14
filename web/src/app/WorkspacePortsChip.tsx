/* Compact top-bar Ports chip + popover for an active profile: shows live
   listening / forwarded ports (`:3000` or `{n} ports`) and lets the user
   Open (`api.openForwardedPort`) or Copy URL without leaving Terminal. */
import { useEffect, useState } from 'react'
import { CopyIcon, ExternalLinkIcon, GlobeIcon } from 'lucide-react'

import { api, type PortView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useProfileState } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { Popover, PopoverPopup, PopoverTrigger } from '~/shared/ui/popover'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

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

export function WorkspacePortsChip({ profileId }: { profileId: string }) {
  const profileState = useProfileState(profileId)
  const running = profileState === undefined || profileState === 'running'
  const ports = useProfilePorts(profileId, running)
  const [busyKey, setBusyKey] = useState<string | null>(null)

  if (ports.length === 0) return null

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
    <Popover>
      <PopoverTrigger
        render={
          <Button
            size="xs"
            variant="outline"
            aria-label={t('Forwarded ports')}
            className="shrink-0 @max-[560px]/topbar:hidden"
          />
        }
      >
        <Dot tone="ok" aria-hidden />
        <GlobeIcon aria-hidden />
        {ports.length === 1 ? (
          <span className="font-mono tabular-nums">{label}</span>
        ) : (
          <>
            <span className="tabular-nums @max-[680px]/topbar:hidden">{label}</span>
            <span className="hidden tabular-nums @max-[680px]/topbar:inline">{ports.length}</span>
          </>
        )}
      </PopoverTrigger>
      <PopoverPopup align="end" width="md" padding="none">
        <div className="flex flex-col">
          <div className="border-b border-border/60 px-3 py-2 text-xs font-medium text-foreground">
            {t('Forwarded ports')}
          </div>
          <div className="divide-y divide-border/60">
            {ports.map(row => {
              const opening = busyKey === `open:${row.guestPort}`
              const copying = busyKey === `copy:${row.guestPort}`
              return (
                <div key={row.guestPort} className="flex items-center justify-between gap-2 px-3 py-2 text-xs">
                  <div className="flex min-w-0 flex-1 flex-col">
                    <span className="flex items-center gap-1.5 font-mono text-foreground tabular-nums">
                      <span>:{row.guestPort}</span>
                      {row.process ? (
                        <span className="truncate font-sans text-muted-foreground">
                          <VisibleText text={row.process} />
                        </span>
                      ) : null}
                    </span>
                    {row.hostPort !== undefined ? (
                      <span className="font-mono text-2xs text-muted-foreground tabular-nums">
                        127.0.0.1:{row.hostPort}
                      </span>
                    ) : null}
                  </div>
                  <div className="flex shrink-0 items-center gap-1">
                    <Button
                      size="micro"
                      variant="outline"
                      disabled={busyKey !== null}
                      onClick={() => openPort(row.guestPort)}
                    >
                      {opening ? <Spinner size="xs" /> : <ExternalLinkIcon aria-hidden />}
                      {t('Open')}
                    </Button>
                    <Button
                      size="micro"
                      variant="ghost"
                      disabled={busyKey !== null}
                      onClick={() => { void copyPortUrl(row) }}
                    >
                      {copying ? <Spinner size="xs" /> : <CopyIcon aria-hidden />}
                      {t('Copy URL')}
                    </Button>
                  </div>
                </div>
              )
            })}
          </div>
        </div>
      </PopoverPopup>
    </Popover>
  )
}
