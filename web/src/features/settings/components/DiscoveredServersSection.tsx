/* Discovered SSH servers from `~/.ssh/config`: quiet Geist Dark list shown in
   Settings → Servers with 1-click pre-filled Add and 5-row pagination. */
import { useState } from 'react'
import { RefreshCwIcon, ServerIcon } from 'lucide-react'

import { type DiscoveredSshHostView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { clampPage, slicePage } from '~/shared/lib/pagination'

const DISCOVERED_SERVER_PAGE_SIZE = 5
import { desktopPlatform } from '~/shared/lib/platform'
import { Button, IconButton } from '~/shared/ui/button'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

function formatTarget(host: DiscoveredSshHostView): string {
  return host.user ? `${host.user}@${host.host}:${host.port}` : `${host.host}:${host.port}`
}

export function DiscoveredServersSection({ hosts, refreshing, onRefresh, onAdd }: {
  hosts: DiscoveredSshHostView[]
  refreshing: boolean
  onRefresh: () => void
  onAdd: (host: DiscoveredSshHostView) => void
}) {
  const [page, setPage] = useState(1)
  if (hosts.length === 0) return null

  const sliced = slicePage(hosts, page, DISCOVERED_SERVER_PAGE_SIZE)
  if (page !== sliced.page) {
    setPage(sliced.page)
  }

  return (
    <SettingsSection
      title={t('Found on this computer')}
      icon={<ServerIcon aria-hidden />}
      titleAction={<span className="ms-1.5 font-mono text-xs text-muted-foreground">{desktopPlatform() === 'windows' ? '%USERPROFILE%\\.ssh\\config' : '~/.ssh/config'}</span>}
      headerAction={
        <IconButton label={t('Refresh discovered servers')} disabled={refreshing} onClick={onRefresh}>
          {refreshing ? <Spinner /> : <RefreshCwIcon aria-hidden />}
        </IconButton>
      }
    >
      <PaginatedBody
        divided
        active={sliced.totalPages > 1}
        isFullPage={sliced.items.length === DISCOVERED_SERVER_PAGE_SIZE}
        page={sliced.page}
      >
        {sliced.items.map(host => (
          <SettingsRow
            key={host.alias}
            title={<VisibleText text={host.alias} />}
            icon={<ServerIcon />}
            description={
              <span className="font-mono text-xs text-muted-foreground">
                <VisibleText text={formatTarget(host)} />
              </span>
            }
            control={
              <Button size="xs" variant="outline" onClick={() => onAdd(host)}>
                {t('Add')}
              </Button>
            }
          />
        ))}
      </PaginatedBody>
      <PaginationBar
        page={sliced.page}
        totalPages={sliced.totalPages}
        from={sliced.from}
        to={sliced.to}
        total={hosts.length}
        label={t('Discovered servers pages')}
        onPage={next => setPage(clampPage(next, sliced.totalPages))}
      />
    </SettingsSection>
  )
}
