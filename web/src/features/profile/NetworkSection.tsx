/* Profile «Network» section: renders the exit, a collapsible «Advanced routing»
   block for Entry hop (hidden entirely for Offline, Tor, and WireGuard exits
   where entry hops do not apply), Agent access, blocked hosts, and Connection
   log, drilling into full-workspace filtered views for «Agent access» and
   «Connection log». */
import { useEffect, useState } from 'react'
import { ChevronRightIcon } from 'lucide-react'

import type { ExitKind, ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spotlight } from '~/shared/ui/spotlight'

import { AgentAccessFullView } from './AgentAccessFullView'
import { AgentAccessSection } from './AgentAccessSection'
import { BlockedHostsSection } from './BlockedHostsSection'
import { ConnectionLogSection } from './ConnectionLog'
import { ConnectionsFullView } from './ConnectionsFullView'
import { EntryHopSection } from './EntryHopSection'
import { ExitSection } from './ExitSection'
import { IpQualityRow } from './IpQualityRow'
import { ReadyCheckRow } from './ReadyCheckRow'

type NetworkSubview = null | 'agent-access' | 'connections'

function entryHopApplies(exitKind: ExitKind): boolean {
  return exitKind !== 'none' && exitKind !== 'tor' && exitKind !== 'wireguard'
}

export function NetworkSection({ profile, agentsEnabled, onChange, onRestart }: {
  profile: ProfileDetail
  agentsEnabled: boolean
  onChange: (next: ProfileDetail) => void
  onRestart?: () => void
}) {
  const [subview, setSubview] = useState<NetworkSubview>(null)
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const [prevProfileId, setPrevProfileId] = useState(profile.id)

  if (prevProfileId !== profile.id) {
    setPrevProfileId(profile.id)
    setSubview(null)
    setAdvancedOpen(false)
  }

  useEffect(() => {
    const exitIfNeeded = () => {
      if (peekSpotlight() === 'profile:exit') setSubview(null)
    }
    exitIfNeeded()
    return subscribeSpotlight(exitIfNeeded)
  }, [])

  const activeSubview: NetworkSubview = !agentsEnabled && subview === 'agent-access' ? null : subview

  const blockedHosts = profile.privacy.blocked.map(b => b.name)
  if (activeSubview === 'agent-access') {
    return <AgentAccessFullView profile={profile} onBack={() => setSubview(null)} />
  }
  if (activeSubview === 'connections') {
    return (
      <ConnectionsFullView
        profileId={profile.id}
        blockedHosts={blockedHosts}
        onProfileChange={onChange}
        onBack={() => setSubview(null)}
      />
    )
  }

  const exitKind = profile.exitView?.kind ?? profile.exit
  const showAdvancedRouting = entryHopApplies(exitKind)

  return (
    <>
      <Spotlight target="profile:exit">
        <ExitSection key={profile.id} profile={profile} onChange={onChange} onRestart={onRestart} />
      </Spotlight>
      <SettingsSection title={t('Checks')}>
        <ReadyCheckRow profile={profile} running={profile.state === 'running'} />
        <IpQualityRow profile={profile} />
      </SettingsSection>
      {showAdvancedRouting ? (
        <Collapsible open={advancedOpen} onOpenChange={setAdvancedOpen}>
          <CollapsibleTrigger className="group/fold flex items-center gap-1.5 rounded-md px-0.5 py-0.5 text-xs font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
            <ChevronRightIcon aria-hidden
              className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
            <span>{t('Advanced routing')}</span>
          </CollapsibleTrigger>
          <CollapsiblePanel>
            <div className="pt-3">
              {advancedOpen ? <EntryHopSection key={`entry-${profile.id}`} profile={profile} /> : null}
            </div>
          </CollapsiblePanel>
        </Collapsible>
      ) : null}
      {agentsEnabled ? (
        <AgentAccessSection profile={profile} onOpenAll={() => setSubview('agent-access')} />
      ) : null}
      <BlockedHostsSection profile={profile} onChange={onChange} />
      <ConnectionLogSection
        profileId={profile.id}
        blockedHosts={blockedHosts}
        onProfileChange={onChange}
        onOpenAll={() => setSubview('connections')}
      />
    </>
  )
}
