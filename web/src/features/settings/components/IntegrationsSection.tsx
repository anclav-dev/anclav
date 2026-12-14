/* Settings → Integrations & Labs: SSH host config, MCP server, Browser
   extension (Preview), and Remote Servers (Beta) behind a clean opt-in toggle
   persisted in `STORAGE_KEYS.labsRemoteServers`. Existing server setups auto-
   enable the toggle on first visit, and `settings:servers` spotlight jumps
   expand Remote Servers automatically. */
import { useEffect, useState } from 'react'
import { FlaskConicalIcon, ServerIcon } from 'lucide-react'

import { api, type AppSettings } from '~/shared/api'
import { t } from '~/shared/i18n'
import { hasSpotlightFor, peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { readStored, STORAGE_KEYS, writeStored } from '~/shared/storage'
import { Badge } from '~/shared/ui/badge'
import { InlineButton } from '~/shared/ui/button'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Switch } from '~/shared/ui/switch'

import { BrowserExtensionSection } from './BrowserExtensionSection'
import { McpSection } from './McpSection'
import { SshSettings } from './ProfileSections'
import { ServerSettings } from './ServerSections'

function useRemoteServersLab(): [boolean, (next: boolean) => void] {
  const [enabled, setEnabled] = useState<boolean>(() => {
    if (hasSpotlightFor('settings:servers')) return true
    return readStored(STORAGE_KEYS.labsRemoteServers) === '1'
  })

  useEffect(() => {
    const onSpotlight = () => {
      if (peekSpotlight() === 'settings:servers') setEnabled(true)
    }
    onSpotlight()
    return subscribeSpotlight(onSpotlight)
  }, [])

  useEffect(() => {
    if (enabled || readStored(STORAGE_KEYS.labsRemoteServers) !== null) return
    let active = true
    void api.listServers().then(
      servers => {
        if (active && servers.length > 0) setEnabled(true)
      },
      () => {},
    )
    return () => { active = false }
  }, [enabled])

  const setLab = (next: boolean) => {
    writeStored(STORAGE_KEYS.labsRemoteServers, next ? '1' : '0')
    setEnabled(next)
  }

  return [enabled, setLab]
}

export function IntegrationsSection({ value, error, onRetry, onChange }: {
  value: AppSettings | null
  error: string | null
  onRetry: () => void
  onChange: (next: AppSettings) => void
}) {
  const [remoteServers, setRemoteServers] = useRemoteServersLab()
  const layoutReady = value !== null || error !== null

  return (
    <>
      {value ? (
        <>
          <SshSettings value={value.ssh} onChange={onChange} />
          <McpSection
            enabled={Boolean(value.mcpEnabled)}
            cliPath={value.mcpCliPath ?? 'anclav'}
            onChange={onChange}
          />
        </>
      ) : error ? (
        <div className="flex flex-col items-start gap-2 text-sm">
          <span className="text-foreground">{t("Couldn't load the settings")}</span>
          <span className="text-xs text-muted-foreground">{error}</span>
          <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton>
        </div>
      ) : (
        <div className="flex flex-col gap-2.5" aria-busy="true" aria-label={t('Loading the settings')}>
          <Skeleton className="ms-4 h-5 w-40" />
          <Skeleton shape="card" className="h-56 w-full" />
        </div>
      )}
      <BrowserExtensionSection layoutReady={layoutReady} />
      <SettingsSection title={t('Labs')} icon={<FlaskConicalIcon aria-hidden />}>
        <SettingsRow
          icon={<ServerIcon />}
          title={(
            <span className="inline-flex items-center gap-1.5">
              <span>{t('Remote Servers')}</span>
              <Badge size="sm" variant="secondary">{t('Beta')}</Badge>
            </span>
          )}
          description={t('Run profiles around the clock on remote Linux servers with KVM.')}
          control={(
            <Switch
              aria-label={t('Remote Servers')}
              checked={remoteServers}
              onCheckedChange={v => setRemoteServers(Boolean(v))}
            />
          )}
        />
      </SettingsSection>
      {remoteServers ? <ServerSettings layoutReady={layoutReady} /> : null}
    </>
  )
}
