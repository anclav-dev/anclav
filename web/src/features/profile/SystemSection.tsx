/* Profile «System» section: merges Resources (+ local Snapshots), Processes,
   and Events behind clean underlined Tabs so rare system screens stay out of
   the primary sidebar. Subscribes to `profile:resources` spotlight jumps so
   cross-section links always open the Resources tab. */
import { useEffect, useState } from 'react'

import type { ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { Tabs, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'

import { EventsSection } from './EventsSection'
import { ProcessesSection } from './ProcessesSection'
import { ResourcesSection } from './ResourcesSection'

export type SystemTab = 'resources' | 'processes' | 'events'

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
        <TabsTab value="resources">{t('Resources')}</TabsTab>
        <TabsTab value="processes">{t('Processes')}</TabsTab>
        <TabsTab value="events">{t('Events')}</TabsTab>
      </TabsList>

      <TabsPanel value="resources">
        <div className="flex flex-col gap-8 pt-5">
          {activeTab === 'resources' ? <ResourcesSection profile={profile} onChange={onChange} /> : null}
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
