/* The profile's «Browser» (ADR 0013): unified top actions over three tabs —
   General & Data, Fingerprint, and Add-ons. When Device Identity (`personaEnabled`)
   is off (e.g. default AI Agent preset), General & Data and Add-ons lead while
   Fingerprint stays secondary (tucked last and collapsed until opened). */
import { useState } from 'react'
import { BotIcon, ChevronRightIcon, HistoryIcon, HouseIcon, PlayIcon } from 'lucide-react'

import {
  api, errorMessage, type BrowserChange, type BrowserSettingsView, type FontSystem, type ProfileDetail,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { useLoad } from '~/shared/lib/use-load'
import { isPersonaEnabled } from '~/shared/profile-modes'
import { InlineButton } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { BrowserSettingsSkeleton } from '~/shared/ui/page-skeletons'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { Tabs, TabsCount, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { BrowserAddonsSection } from './BrowserAddonsSection'
import { BrowserHeaderActions, SavedField } from './BrowserControls'
import { BrowserDataSection } from './BrowserDataSection'
import {
  BrowserFingerprintTab, type BrowserRowKey, type BrowserRowsCtx,
} from './BrowserFingerprintTab'
import { BrowserNotInstalled, BrowserRuntimeNotice, BrowserTabMenu } from './BrowserInstall'
import { useEndingGuard } from './useEndingGuard'
import { useMachine } from './useMachine'

type BrowserTab = 'general' | 'fingerprint' | 'addons'

/** The machine's languages as a browser names them (de_DE.UTF-8 → de-DE). */
function languageTags(locales: string[]): string[] {
  return locales.filter(l => l.includes('_')).map(l => l.split('.')[0].replace('_', '-'))
}

/** The tab: the browser's settings and data once it is installed (`BrowserInstall`). */
export function BrowserSection({
  profile,
  onChange,
  hideRemoveMenu = false,
  onOpenTransfer,
  onOpenExtensionSettings,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  /** Suppress the legacy «⋯ → Remove browser…» menu when a parent Switch owns removal. */
  hideRemoveMenu?: boolean
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
}) {
  const [askRestart, setAskRestart] = useState(false)
  const machine = useMachine(profile.id, profile.state)
  const guard = useEndingGuard(profile.id, machine.act, machine.restart)
  return (
    <>
      {profile.components.includes('browser') ? (
        <div className="flex flex-col gap-4">
          {profile.browserCap === 'noLayer' ? (
            <BrowserRuntimeNotice profileId={profile.id} onChange={onChange} />
          ) : null}
          <BrowserSettings
            profile={profile}
            onChange={onChange}
            hideRemoveMenu={hideRemoveMenu}
            onOpenTransfer={onOpenTransfer}
            onOpenExtensionSettings={onOpenExtensionSettings}
          />
        </div>
      ) : (
        <BrowserNotInstalled
          profile={profile}
          onChange={onChange}
          onInstalledRunning={() => setAskRestart(true)}
        />
      )}
      <ConfirmDialog
        open={askRestart}
        title={t('Restart the machine now?')}
        action={t('Restart now')}
        cancel={t('Later')}
        onClose={() => setAskRestart(false)}
        onConfirm={guard.restart}
      >
        {t('The machine gets the browser when it starts again.')}
      </ConfirmDialog>
      {guard.dialog}
    </>
  )
}

function BrowserSettings({
  profile,
  onChange,
  hideRemoveMenu,
  onOpenTransfer,
  onOpenExtensionSettings,
}: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  hideRemoveMenu: boolean
  onOpenTransfer?: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings?: () => void
}) {
  const key = `browser-${profile.id}-${profile.state}`
  const { state, reload } = useLoad(() => api.browserSettings(profile.id), key)
  const choices = useLoad(() => api.deviceChoices(), 'device-choices')
  const [tab, setTab] = useState<BrowserTab>('general')
  const [saved, setSaved] = useState<{ key: string; view: BrowserSettingsView } | null>(null)
  const [refused, setRefused] = useState<{ row: BrowserRowKey; text: string } | null>(null)
  const [restartingBrowser, setRestartingBrowser] = useState(false)
  const shown = saved?.key === key ? saved.view : state.status === 'ready' ? state.value : null
  const setView = (view: BrowserSettingsView) => {
    setSaved({ key, view })
    setRefused(null)
  }
  if (!shown) {
    return state.status === 'error' ? (
      <div role="alert" className="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm text-destructive-foreground">
        <VisibleText text={state.message} />
        <InlineButton onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    ) : <BrowserSettingsSkeleton />
  }
  const isLocal = profile.location === 'local'
  const takeFonts = (system: FontSystem, opts?: { auto?: boolean }) => {
    const pickerTitle = system === 'macos' ? t('Folder of macOS fonts') : t('Folder of Windows fonts')
    api.takeBrowserFonts(profile.id, system, pickerTitle).then(taken => {
      if (!taken) return
      setView(taken.view)
      if (taken.noneFound) {
        if (!opts?.auto) setRefused({ row: 'os', text: t('No fonts of this system there') })
      } else {
        setRefused(null)
        if (opts?.auto) showToast(t('macOS fonts copied from this computer'), 'success')
      }
    }, (e: unknown) => {
      if (opts?.auto) showError(e)
      else setRefused({ row: 'os', text: errorMessage(e) })
    })
  }
  const save = (change: BrowserChange) => {
    api.changeBrowser(profile.id, change).then(v => {
      setView(v)
      setRefused(null)
      if (isLocal && desktopPlatform() === 'mac' && change.setting === 'os' && change.value !== 'auto' && change.value.custom === 'macos' && !v.fonts?.taken) {
        takeFonts('macos', { auto: true })
      }
    }, (e: unknown) => setRefused({ row: change.setting, text: errorMessage(e) }))
  }
  const restartBrowser = () => {
    if (restartingBrowser) return
    setRestartingBrowser(true)
    api.browserRestart(profile.id)
      .then(() => { void api.browserSettings(profile.id).then(setView, () => {}) }, (e: unknown) => showError(e))
      .finally(() => setRestartingBrowser(false))
  }
  const rows: BrowserRowsCtx = { view: shown, save, refused }
  const zones = choices.state.status === 'ready' ? choices.state.value : null
  const personaOn = isPersonaEnabled(profile)
  const isDirectHost = profile.runtimeMode === 'direct_host'

  return (
    <div className="flex flex-col gap-4">
      {isDirectHost ? (
        <div role="status" className="rounded-2xl stage-panel px-4 py-2.5 text-xs text-muted-foreground">
          {t('Direct VPS mode: browser traffic exits directly through the VPS network (no smoltcp fail-closed exit). Hardware MIDR_EL1 and Font ISO mounts require a KVM microVM.')}
        </div>
      ) : null}
      <div className="flex flex-wrap items-center justify-between gap-3">
        <BrowserHeaderActions
          profile={profile}
          onView={setView}
          onOpenTransfer={onOpenTransfer}
          onOpenExtensionSettings={onOpenExtensionSettings}
          showFingerprintActions={personaOn}
        />
        {hideRemoveMenu ? null : <BrowserTabMenu profile={profile} onChange={onChange} />}
      </div>

      {shown.stale ? (
        <div className="flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-warning-foreground">
          <span>{t('Changed since the browser started: close it and open it again.')}</span>
          <InlineButton disabled={restartingBrowser} onClick={restartBrowser} className="gap-1">
            {restartingBrowser ? <Spinner size="xs" /> : null}
            {t('Restart browser')}
          </InlineButton>
        </div>
      ) : null}

      <BrowserSettingsTabs
        profile={profile}
        tab={tab}
        onTabChange={setTab}
        personaOn={personaOn}
        rows={rows}
        zones={zones?.zones ?? null}
        tags={zones ? languageTags(zones.locales) : null}
        onView={setView}
        takeFonts={isLocal ? takeFonts : undefined}
      />
    </div>
  )
}

function BrowserSettingsTabs({
  profile, tab, onTabChange, personaOn, rows, zones, tags, onView, takeFonts,
}: {
  profile: ProfileDetail
  tab: BrowserTab
  onTabChange: (tab: BrowserTab) => void
  personaOn: boolean
  rows: BrowserRowsCtx
  zones: string[] | null
  tags: string[] | null
  onView: (view: BrowserSettingsView) => void
  takeFonts?: (system: FontSystem) => void
}) {
  const shown = rows.view
  const addonCount = shown.settings.addons.length
  return (
    <Tabs value={tab} onValueChange={onTabChange}>
      <TabsList aria-label={t('Browser settings')}>
        <TabsTab value="general">{t('General & Data')}</TabsTab>
        {personaOn ? <TabsTab value="fingerprint">{t('Fingerprint')}</TabsTab> : null}
        <TabsTab value="addons">
          {t('Add-ons')}
          {addonCount > 0 ? <TabsCount>{addonCount}</TabsCount> : null}
        </TabsTab>
        {!personaOn ? <TabsTab value="fingerprint">{t('Fingerprint')}</TabsTab> : null}
      </TabsList>

      <TabsPanel value="general">
        <div className="flex flex-col gap-8 pt-5">
          <SessionRows rows={rows} />
          <BrowserDataSection
            id={profile.id}
            running={shown.machineRunning}
            browserRunning={shown.browserRunning}
            onView={onView}
          />
        </div>
      </TabsPanel>

      <TabsPanel value="fingerprint">
        {personaOn ? (
          <BrowserFingerprintTab rows={rows} zones={zones} tags={tags} takeFonts={takeFonts} />
        ) : (
          <SecondaryFingerprintPanel
            profile={profile}
            rows={rows}
            zones={zones}
            tags={tags}
            onView={onView}
            takeFonts={takeFonts}
          />
        )}
      </TabsPanel>

      <TabsPanel value="addons">
        <div className="flex flex-col gap-8 pt-5">
          <BrowserAddonsSection id={profile.id} view={shown} save={rows.save} onView={onView} />
        </div>
      </TabsPanel>
    </Tabs>
  )
}

function SecondaryFingerprintPanel({
  profile, rows, zones, tags, onView, takeFonts,
}: {
  profile: ProfileDetail
  rows: BrowserRowsCtx
  zones: string[] | null
  tags: string[] | null
  onView: (view: BrowserSettingsView) => void
  takeFonts?: (system: FontSystem) => void
}) {
  return (
    <div className="flex flex-col gap-4 pt-5">
      <Collapsible>
        <CollapsibleTrigger className="group/fold flex items-center gap-1.5 rounded-md text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
          <ChevronRightIcon aria-hidden
            className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
          <span>{t('Fingerprint')}</span>
        </CollapsibleTrigger>
        <CollapsiblePanel>
          <div className="flex flex-col gap-4 pt-3">
            <BrowserHeaderActions
              profile={profile}
              onView={onView}
              showTransferAction={false}
              showFingerprintActions
            />
            <BrowserFingerprintTab rows={rows} zones={zones} tags={tags} takeFonts={takeFonts} />
          </div>
        </CollapsiblePanel>
      </Collapsible>
    </div>
  )
}

function SessionRows({ rows }: { rows: BrowserRowsCtx }) {
  const { settings: s } = rows.view
  const startPagesError = rows.refused?.row === 'startPages'
    ? <span role="alert" className="text-destructive-foreground"><VisibleText text={rows.refused.text} /></span>
    : undefined
  return (
    <SettingsSection title={t('Session')} icon={<PlayIcon aria-hidden />}>
      <SettingsRow title={t('Restore the last session')} icon={<HistoryIcon />}
        control={<Switch aria-label={t('Restore the last session')} checked={s.restore_session}
          onCheckedChange={v => rows.save({ setting: 'restoreSession', value: v })} />} />
      <SettingsRow title={t('Start pages')} icon={<HouseIcon />} status={startPagesError}
        control={<SavedField label={t('Start pages')} className="w-64" placeholder="https://…"
          value={s.start_pages.join(' ')}
          onSave={text => rows.save({ setting: 'startPages', value: text.split(/[\s,]+/).filter(Boolean) })} />} />
      <SettingsRow
        title={t('Allow AI agent control')}
        icon={<BotIcon />}
        description={t('Let connected MCP agents view screenshots and send native input to this profile’s running browser.')}
        control={(
          <Switch
            aria-label={t('Allow AI agent control')}
            checked={s.agent_control}
            onCheckedChange={v => rows.save({ setting: 'agentControl', value: Boolean(v) })}
          />
        )}
      />
    </SettingsSection>
  )
}
