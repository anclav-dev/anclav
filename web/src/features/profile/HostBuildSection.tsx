/* «Computer bridge» on a local profile (ADR 0038): whether the machine may use
   this computer's tools at all and how a run is isolated — Off, Safe (in a
   sandbox, offline, on a copy of the project) or Unrestricted (as the person,
   after a confirmation). When on: the computer's tools this profile may use
   (`ComputerToolsSection`) and what ran (`ToolRunsSection`). The machine's
   asks come as a card over the whole app (`ToolAskDialog`). */
import { useState } from 'react'
import { HammerIcon, ShieldCheckIcon } from 'lucide-react'

import type { HostBuildMode, ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { InlineButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Hint } from '~/shared/ui/hint'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

import { ComputerToolsSection } from './ComputerToolsSection'
import { hostBuildModeHint, hostBuildModeLabel, hostBuildModeTip } from './host-build-words'
import { ToolRunsSection } from './ToolRunsSection'
import { useHostBuildMode } from './useHostBuild'

const MODES: readonly HostBuildMode[] = ['off', 'restricted', 'full']

export function HostBuildSection({ profile, onChange, onOpenProjects }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  /** Opens the profile's Projects; absent when the section is shown inside them. */
  onOpenProjects?: () => void
}) {
  const { mode, toggling, setMode, restartDialog } = useHostBuildMode(profile, onChange)
  const [confirmingFull, setConfirmingFull] = useState(false)

  const selectMode = (picked: HostBuildMode) => {
    if (picked === 'full') {
      setConfirmingFull(true)
      return
    }
    setMode(picked)
  }

  return (
    <div className="flex flex-col gap-8">
      <SettingsSection title={t('Computer bridge')} icon={<HammerIcon aria-hidden />}>
        <SettingsRow
          icon={<ShieldCheckIcon aria-hidden />}
          title={t('Mode')}
          description={t('The agents in the machine can use the tools of this computer you enable below.')}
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
        {mode !== 'off' && profile.projects === 0 ? (
          <SettingsNote>
            <p className="flex flex-wrap items-center gap-x-2">
              <span>{t('Works for projects that sync with this computer')}</span>
              {onOpenProjects ? <InlineButton onClick={onOpenProjects}>{t('Go to projects')}</InlineButton> : null}
            </p>
          </SettingsNote>
        ) : null}
      </SettingsSection>
      {mode !== 'off' ? (
        <>
          <ComputerToolsSection profileId={profile.id} mode={mode} />
          <ToolRunsSection profileId={profile.id} />
        </>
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
        {t('In Unrestricted mode the tools you enable run as you: with your files and passwords, and online from this computer’s real address, outside this profile’s exit. Every run still asks you, or is allowed until the machine stops. Turn it on only for machines you trust.')}
      </ConfirmDialog>
    </div>
  )
}
