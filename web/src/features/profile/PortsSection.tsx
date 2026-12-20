/* Servers listening inside a local machine, bridged one-way to 127.0.0.1
   on this computer (ADR 0023). Visible only on local profiles when at least
   one port is listening or pinned; updates live via `api.onPorts`. */
import { useEffect, useState } from 'react'
import { ExternalLinkIcon, GlobeIcon, PinIcon, XIcon } from 'lucide-react'

import { api, type PortView, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, clampPage, slicePage } from '~/shared/lib/pagination'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton } from '~/shared/ui/button'
import { clipboard } from '~/shared/ui/context-menu'
import { Empty, EmptyDescription, EmptyHeader, EmptyMedia, EmptyTitle } from '~/shared/ui/empty'
import { showError } from '~/shared/ui/error-toast'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { Panel } from '~/shared/ui/panel'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { Hint } from '~/shared/ui/hint'

export function PortsSection({ profile, running, showEmpty = false, hideTitle = false }: {
  profile: ProfileDetail
  running: boolean
  /** Show an empty state card instead of `null` when opened in the dedicated Ports drawer. */
  showEmpty?: boolean
  /** Omit the outer heading when rendered inside the Ports drawer. */
  hideTitle?: boolean
}) {
  const [live, setLive] = useState<{ id: string; ports: PortView[] } | null>(null)
  const [busyPort, setBusyPort] = useState<number | null>(null)
  const [prevProfileId, setPrevProfileId] = useState(profile.id)
  const [page, setPage] = useState(1)
  if (prevProfileId !== profile.id) {
    setPrevProfileId(profile.id)
    setPage(1)
  }

  useEffect(() => {
    return api.onPorts(change => {
      if (change.id === profile.id) setLive({ id: profile.id, ports: change.ports })
    })
  }, [profile.id])

  const ports = live?.id === profile.id ? live.ports : (profile.ports ?? [])
  const setPorts = (next: PortView[]) => setLive({ id: profile.id, ports: next })
  const sliced = slicePage(ports, page, INLINE_PAGE_SIZE)
  if (page !== sliced.page) {
    setPage(sliced.page)
  }

  if (profile.location !== 'local' && profile.runtimeMode !== 'direct_host') return null
  if (ports.length === 0) {
    if (!showEmpty) return null
    return (
      <Panel flush>
        <Empty size="compact">
          <EmptyHeader>
            <EmptyMedia variant="icon"><GlobeIcon /></EmptyMedia>
            <EmptyTitle>{t('No servers listening')}</EmptyTitle>
            <EmptyDescription>
              {t('Start a web server inside the machine and it appears here as a one-way 127.0.0.1 bridge.')}
            </EmptyDescription>
          </EmptyHeader>
        </Empty>
      </Panel>
    )
  }

  return (
    <SettingsSection title={hideTitle ? undefined : t('Servers in machine')} icon={hideTitle ? undefined : <GlobeIcon aria-hidden />}>
      <PaginatedBody
        divided
        active={sliced.totalPages > 1}
        isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
        page={sliced.page}
        resetKey={profile.id}
      >
        {sliced.items.map(row => (
          <PortRow
            key={row.guestPort}
            profileId={profile.id}
            row={row}
            running={running}
            busy={busyPort === row.guestPort}
            onBusy={setBusyPort}
            onPorts={setPorts}
          />
        ))}
      </PaginatedBody>
      <PaginationBar
        page={sliced.page}
        totalPages={sliced.totalPages}
        from={sliced.from}
        to={sliced.to}
        total={ports.length}
        label={t('Port pages')}
        onPage={next => setPage(clampPage(next, sliced.totalPages))}
      />
      <SettingsNote>
        <p className="text-xs text-muted-foreground">
          {profile.runtimeMode === 'direct_host'
            ? t('One-way SSH tunnel (this computer 127.0.0.1 → VPS loopback). The VPS still cannot reach this computer or its network.')
            : t('One-way bridge (this computer → machine on 127.0.0.1 only). The machine still cannot reach this computer or its network.')}
        </p>
      </SettingsNote>
    </SettingsSection>
  )
}

function PortRow({ profileId, row, running, busy, onBusy, onPorts }: {
  profileId: string
  row: PortView
  running: boolean
  busy: boolean
  onBusy: (port: number | null) => void
  onPorts: (ports: PortView[]) => void
}) {
  const listening = running && row.listening
  const address = running && row.hostPort !== undefined ? `127.0.0.1:${row.hostPort}` : null

  const openPort = () => {
    onBusy(row.guestPort)
    api.openForwardedPort(profileId, row.guestPort)
      .catch((e: unknown) => showError(e))
      .finally(() => onBusy(null))
  }

  const togglePin = () => {
    onBusy(row.guestPort)
    api.setPortPinned(profileId, row.guestPort, !row.pinned)
      .then(next => onPorts(next), (e: unknown) => showError(e))
      .finally(() => onBusy(null))
  }

  const closePort = () => {
    onBusy(row.guestPort)
    api.portClose(profileId, row.guestPort)
      .catch((e: unknown) => showError(e))
      .finally(() => onBusy(null))
  }

  const copyAddress = () => {
    if (!address) return
    const url = `http://${address}`
    void clipboard.write(url).then(
      () => showToast(t('Copied {address}', { address })),
      (e: unknown) => showError(e),
    )
  }

  return (
    <SettingsRow
      title={
        <span className="inline-flex flex-wrap items-center gap-2">
          <span className="font-mono tabular-nums">:{row.guestPort}</span>
          {row.process ? (
            <span className="font-normal text-muted-foreground">
              <VisibleText text={row.process} />
            </span>
          ) : !listening && !address ? (
            <span className="font-normal text-muted-foreground">{t('Not listening')}</span>
          ) : null}
          {address ? (
            <>
              <Hint text={t('Copy this address to open it in any browser on this computer')}>
                <Button
                  variant="outline"
                  size="micro"
                  onClick={copyAddress}
                  aria-label={t('Copy {address}', { address })}
                >
                  <span className="font-mono tabular-nums">{address}</span>
                </Button>
              </Hint>
              {listening ? (
                <Hint text={t('Answers at this address on this computer now')}>
                  <Badge variant="success" size="sm">{t('Active')}</Badge>
                </Hint>
              ) : (
                <Hint text={t('The address is kept; it works again once the program starts')}>
                  <Badge variant="secondary" size="sm">{t('Waiting for server…')}</Badge>
                </Hint>
              )}
            </>
          ) : null}
        </span>
      }
      control={
        <>
          <Hint wrap text={listening ? t('Open in your browser on this computer') : t('Nothing answers on this port yet')}>
            <Button size="xs" variant="outline" disabled={!listening || busy} onClick={openPort}>
              {busy ? <Spinner /> : <ExternalLinkIcon aria-hidden />}
              {t('Open')}
            </Button>
          </Hint>
          <IconButton
            label={row.pinned ? t('Unpin') : t('Pin')}
            hint={row.pinned ? t('Stop opening it here by itself') : t('Open it here whenever the program starts listening')}
            variant={row.pinned ? 'secondary' : 'ghost'}
            aria-pressed={row.pinned}
            disabled={busy}
            onClick={togglePin}
          >
            <PinIcon aria-hidden />
          </IconButton>
          {address && (!row.pinned || !listening) ? (
            <IconButton label={t('Close')} hint={t('Stop sharing this port with this computer')} disabled={busy} onClick={closePort}>
              <XIcon aria-hidden />
            </IconButton>
          ) : null}
        </>
      }
    />
  )
}
