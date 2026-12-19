/* Profile «Network» section: renders the exit, a collapsible «Advanced routing»
   block for Entry hop (hidden entirely for Offline, Tor, and WireGuard exits
   where entry hops do not apply), Agent access, blocked hosts, and Connection
   log, drilling into full-workspace filtered views for «Agent access» and
   «Connection log». */
import { useEffect, useState } from 'react'
import { CableIcon, ChevronRightIcon, GlobeIcon, KeyRoundIcon, ServerIcon } from 'lucide-react'

import { api, type ExitAddress, type ExitKind, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { peekSpotlight, subscribeSpotlight } from '~/shared/lib/spotlight'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { Dot } from '~/shared/ui/dot'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spotlight } from '~/shared/ui/spotlight'
import { VisibleText } from '~/shared/ui/visible-text'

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
  return exitKind !== 'none' && exitKind !== 'tor' && exitKind !== 'wireguard' && exitKind !== 'ssh'
}

/** True when the exit takes no entry hop yet one still applies to this profile
 *  (its own or an inherited default): the machine will not start until it is
 *  turned off here, so the control must stay reachable. */
function useEntryHopBlocksExit(profileId: string, exitKind: ExitKind): boolean {
  const [blocks, setBlocks] = useState<{ key: string; value: boolean } | null>(null)
  const key = `${profileId}:${exitKind}`
  const check = exitKind !== 'none' && !entryHopApplies(exitKind)
  useEffect(() => {
    if (!check) return
    let active = true
    api.getProfileEntry(profileId).then(
      view => { if (active) setBlocks({ key, value: view.effective.kind !== 'off' }) },
      () => {},
    )
    return () => { active = false }
  }, [check, key, profileId])
  return check && blocks?.key === key && blocks.value
}

function DirectVpsNetworkView({
  profile,
  onOpenPorts,
}: {
  profile: ProfileDetail
  onOpenPorts?: () => void
}) {
  const [addr, setAddr] = useState<ExitAddress | null>(null)
  const running = profile.state === 'running'
  useEffect(() => {
    if (!running) return
    let active = true
    api.exitAddress(profile.id, false).then(
      found => { if (active) setAddr(found) },
      () => {},
    )
    return () => { active = false }
  }, [profile.id, running])

  const ipText = running && addr?.ip
    ? addr.ip
    : (profile.serverName ?? t('Direct VPS'))

  return (
    <SettingsSection title={t('Direct VPS network')} icon={<ServerIcon aria-hidden />}>
      <SettingsRow
        title={t('VPS address')}
        icon={<GlobeIcon />}
        description={t('Outbound traffic uses the VPS network directly (no smoltcp fail-closed virtual NIC).')}
        control={(
          <span className="inline-flex items-center gap-1.5 font-mono text-xs text-foreground">
            <Dot tone={running ? 'ok' : 'off'} />
            <VisibleText text={ipText} />
          </span>
        )}
      />
      <SettingsRow
        title={t('Vault proxy on this computer')}
        icon={<KeyRoundIcon />}
        description={t('API keys stay only in this computer’s memory and are passed in over an authenticated SSH reverse tunnel.')}
      />
      {onOpenPorts ? (
        <SettingsRow
          title={t('Forwarded ports')}
          icon={<CableIcon />}
          description={t('Bridge listening TCP servers on the VPS to 127.0.0.1 on this computer over SSH.')}
          control={(
            <Button size="xs" variant="outline" onClick={onOpenPorts}>
              {t('Open Ports')}
              <ChevronRightIcon aria-hidden />
            </Button>
          )}
        />
      ) : null}
      <SettingsNote>
        <p className="text-xs text-muted-foreground">
          {t('Per-VM WireGuard, SOCKS5, and Tor fail-closed exits require a KVM microVM.')}
        </p>
      </SettingsNote>
    </SettingsSection>
  )
}

export function NetworkSection({ profile, agentsEnabled, onChange, onRestart, onOpenPorts }: {
  profile: ProfileDetail
  agentsEnabled: boolean
  onChange: (next: ProfileDetail) => void
  onRestart?: () => void
  onOpenPorts?: () => void
}) {
  const [subview, setSubview] = useState<NetworkSubview>(null)
  const [advancedOpen, setAdvancedOpen] = useState(false)
  const [prevProfileId, setPrevProfileId] = useState(profile.id)
  const entryBlocksExit = useEntryHopBlocksExit(profile.id, profile.exitView?.kind ?? profile.exit)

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

  if (profile.runtimeMode === 'direct_host') {
    return <DirectVpsNetworkView profile={profile} onOpenPorts={onOpenPorts} />
  }

  const activeSubview: NetworkSubview = !agentsEnabled && subview === 'agent-access' ? null : subview

  const blockedHosts = profile.privacy.blocked.map(b => b.name)
  if (activeSubview === 'agent-access') {
    return (
      <div className="animate-section-in motion-reduce:animate-none">
        <AgentAccessFullView profile={profile} onClose={() => setSubview(null)} />
      </div>
    )
  }
  if (activeSubview === 'connections') {
    return (
      <div className="animate-section-in motion-reduce:animate-none">
        <ConnectionsFullView
          profileId={profile.id}
          blockedHosts={blockedHosts}
          onProfileChange={onChange}
          onClose={() => setSubview(null)}
        />
      </div>
    )
  }

  const exitKind = profile.exitView?.kind ?? profile.exit
  const showAdvancedRouting = entryHopApplies(exitKind) || entryBlocksExit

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
              className="size-3.5 shrink-0 transition-transform duration-hover ease-out motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
            <span>{t('Advanced routing')}</span>
          </CollapsibleTrigger>
          <CollapsiblePanel>
            <div className="pt-3">
              <EntryHopSection key={`entry-${profile.id}`} profile={profile} />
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
