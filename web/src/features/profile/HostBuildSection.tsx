/* «Computer bridge» (ADR 0030) on a local profile: the
   machine runs Linux, so a program an agent needs that Linux lacks runs here and its
   result goes back. Off, Safe (an offline copy of the project, build scripts
   wait for a «yes») or Unrestricted (right in the project folder, after a
   confirmation); under the switch the live status (`HostBuildLiveStatus`). */
import { useState } from 'react'
import { HammerIcon, ShieldCheckIcon } from 'lucide-react'

import type { HostBuildMode, ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Hint } from '~/shared/ui/hint'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

import { hostBuildModeHint, hostBuildModeLabel, hostBuildModeTip } from './host-build-words'
import { HostBuildLiveStatus } from './HostBuildLiveStatus'
import { useHostBuildMode, useHostBuildStatus } from './useHostBuild'

const MODES: readonly HostBuildMode[] = ['off', 'restricted', 'full']

export function HostBuildSection({ profile, onChange, onOpenProjects }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  /** Opens the profile's Projects; absent when the section is shown inside them. */
  onOpenProjects?: () => void
}) {
  const { mode, toggling, setMode, restartDialog } = useHostBuildMode(profile, onChange)
  const status = useHostBuildStatus(profile)
  const [confirmingFull, setConfirmingFull] = useState(false)

  const selectMode = (picked: HostBuildMode) => {
    if (picked === 'full') {
      setConfirmingFull(true)
      return
    }
    setMode(picked)
  }

  return (
    <SettingsSection title={t('Computer bridge')} icon={<HammerIcon aria-hidden />}>
      <SettingsRow
        icon={<ShieldCheckIcon aria-hidden />}
        title={t('Mode')}
        description={t('An agent in the machine can run programs of this computer that Linux does not have')}
        status={hostBuildModeHint(mode)}
        control={(
          <ToggleGroup
            aria-label={t('Mode')}
            value={[mode]}
            onValueChange={next => {
              const picked = MODES.find(m => next.includes(m) && m !== mode)
              if (picked) selectMode(picked)
            }}
          >
            {MODES.map(m => (
              <Hint key={m} text={hostBuildModeTip(m)}>
                <Toggle value={m} disabled={toggling}>{hostBuildModeLabel(m)}</Toggle>
              </Hint>
            ))}
          </ToggleGroup>
        )}
      />
      {mode !== 'off' ? (
        <HostBuildLiveStatus
          mode={mode}
          hasProjects={profile.projects > 0}
          projects={status.ready?.projects ?? null}
          lastBuild={status.lastBuild}
          error={status.error}
          now={status.now}
          busyProject={status.busyProject}
          onRetry={status.refresh}
          onApprove={status.approve}
          onRevoke={status.revoke}
          onOpenProjects={onOpenProjects}
        />
      ) : null}
      {restartDialog(t('To turn on the new mode, the machine needs to restart. Projects are kept.'))}
      <ConfirmDialog
        open={confirmingFull}
        title={t('Turn on Unrestricted mode?')}
        action={t('Turn on')}
        destructive
        onClose={() => setConfirmingFull(false)}
        onConfirm={() => setMode('full')}
      >
        {t('In Unrestricted mode the machine can run any program on this computer as you: with your files and passwords, and online from this computer’s real address, outside this profile’s exit. What it starts is stopped when the command ends and when you change this mode, but a program can keep itself running. Turn it on only for machines you trust.')}
      </ConfirmDialog>
    </SettingsSection>
  )
}
