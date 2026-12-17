/* Profile «System» section: merges Resources/Server (+ local Snapshots),
   Processes, and Events behind clean underlined Tabs. Direct VPS profiles show
   a Server summary card instead of microVM resource sizing while keeping live
   Processes and Events fully active. */
import { useEffect, useState } from 'react'
import { HardDriveIcon, ServerIcon } from 'lucide-react'

import { api, type ProfileDetail, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Tabs, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'
import { VisibleText } from '~/shared/ui/visible-text'
import { GIB, sizeText } from '~/shared/format'

import { EventsSection } from './EventsSection'
import { IdleStatusCard } from './IdleStatusCard'
import { ProcessesSection } from './ProcessesSection'
import { ResourcesSection } from './ResourcesSection'

export type SystemTab = 'resources' | 'processes' | 'events'

function DirectVpsServerCard({ profile }: { profile: ProfileDetail }) {
  const [server, setServer] = useState<ServerView | null>(null)
  useEffect(() => {
    let active = true
    api.listServers().then(
      all => {
        if (!active) return
        const found = all.find(s => s.name === profile.serverName) ?? null
        setServer(found)
      },
      () => {},
    )
    return () => { active = false }
  }, [profile.serverName])

  const facts = server?.health.facts
  const specs = facts
    ? `${facts.machine} · ${t('kernel {v}', { v: facts.kernel })}${facts.freeGib !== null ? ` · ${t('{size} free', { size: sizeText(facts.freeGib * GIB) })}` : ''}`
    : t('Direct VPS · 1 profile')

  return (
    <SettingsSection title={t('Direct VPS')} icon={<ServerIcon aria-hidden />}>
      <SettingsRow
        title={profile.serverName ? <VisibleText text={profile.serverName} /> : t('Direct VPS')}
        icon={<ServerIcon />}
        description={server ? <VisibleText text={`${server.user}@${server.host}:${server.port}`} /> : t('1 profile per VPS')}
      />
      <SettingsRow
        title={t('Server hardware')}
        icon={<HardDriveIcon />}
        description={<VisibleText text={specs} />}
      />
      <SettingsNote>
        <p className="text-xs text-muted-foreground">
          {t('Uses VPS CPU, RAM, and disk directly. MicroVM resource sizing and microVM disk encryption require KVM.')}
        </p>
        <p className="mt-1.5 text-xs text-muted-foreground">
          {t('Automatic stop does not apply to Direct VPS machines.')}
        </p>
      </SettingsNote>
    </SettingsSection>
  )
}

export function SystemSection({
  profile,
  onChange,
  initialTab = 'resources',
  tab: controlledTab,
  onTabChange,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  initialTab?: SystemTab
  tab?: SystemTab
  onTabChange?: (next: SystemTab) => void
}) {
  const isDirectHost = profile.runtimeMode === 'direct_host'
  const [innerTab, setInnerTab] = useState<SystemTab>(initialTab)
  const [prevInitial, setPrevInitial] = useState(initialTab)
  if (initialTab !== prevInitial) {
    setPrevInitial(initialTab)
    setInnerTab(initialTab)
  }

  const activeTab = controlledTab ?? innerTab
  const setTab = (next: SystemTab) => {
    setInnerTab(next)
    onTabChange?.(next)
  }

  useEffect(() => {
    const syncSpotlight = () => {
      if (peekSpotlight() === 'profile:resources') {
        setInnerTab('resources')
        onTabChange?.('resources')
      }
    }
    syncSpotlight()
    return subscribeSpotlight(syncSpotlight)
  }, [onTabChange])

  return (
    <Tabs value={activeTab} onValueChange={setTab}>
      <TabsList aria-label={t('System')}>
        <TabsTab value="resources">{isDirectHost ? t('Server') : t('Resources')}</TabsTab>
        <TabsTab value="processes">{t('Processes')}</TabsTab>
        <TabsTab value="events">{t('Events')}</TabsTab>
      </TabsList>

      <TabsPanel value="resources">
        <div className="flex flex-col gap-8 pt-5">
          {activeTab === 'resources'
            ? (isDirectHost
                ? <DirectVpsServerCard profile={profile} />
                : (
                  <>
                    <IdleStatusCard profile={profile} onChange={onChange} />
                    <ResourcesSection profile={profile} onChange={onChange} />
                  </>
                ))
            : null}
        </div>
      </TabsPanel>

      <TabsPanel value="processes">
        <div className="flex flex-col gap-8 pt-5">
          {activeTab === 'processes' ? <ProcessesSection profile={profile} /> : null}
        </div>
      </TabsPanel>

      <TabsPanel value="events">
        <div className="flex flex-col gap-8 pt-5">
          {activeTab === 'events' ? <EventsSection profileId={profile.id} /> : null}
        </div>
      </TabsPanel>
    </Tabs>
  )
}
