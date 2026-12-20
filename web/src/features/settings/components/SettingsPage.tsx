/* Settings (veil's `screens/Settings.tsx` frame): clean single-word section
   navigation on the left (`SettingsSidebarNav`, 8 sections in 2 groups +
   search), a breadcrumb on top (`SettingsBreadcrumb`), and the section on the
   right — only it scrolls. The section is in the address `#settings/<section>`,
   so a bookmark and «back» open the same one; legacy aliases remap cleanly. */
import { useEffect, useRef, useState } from 'react'
import { ChevronRightIcon } from 'lucide-react'

import { api, type AppSettings } from '~/shared/api'
import { t } from '~/shared/i18n'
import { hasSpotlightFor, requestSpotlight, type SpotlightTarget } from '~/shared/lib/spotlight'
import { useLoad } from '~/shared/lib/use-load'
import { InlineButton } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { SettingsGroupSkeleton } from '~/shared/ui/skeleton'
import { Spotlight } from '~/shared/ui/spotlight'

import { hashOfSection, sectionFromHash, type SettingsSectionId } from '../model'
import { AboutSettings, GeneralSettings } from './AppSections'
import { AppearanceSettings } from './AppearanceSettings'
import { EntryDefaultSection } from './EntryDefaultSection'
import { IntegrationsSection } from './IntegrationsSection'
import { IpQualityKeysSection } from './IpQualityKeysSection'
import { MachineSettings } from './MachineSections'
import { ImageSettings } from './ProfileSections'
import { ProxyLibrarySection } from './ProxyLibrarySection'
import { SecretsSettings } from './SecretsSections'
import { SettingsBreadcrumb } from './SettingsBreadcrumb'
import { SettingsSidebarNav } from './SettingsSidebarNav'
import { StorageSection } from './StorageSection'
import { KeyboardSettings, PrivacySettings } from './SystemSections'
import { TerminalSettingsSection } from './TerminalSections'

const SECTION_SPOTLIGHTS: Partial<Record<SettingsSectionId, readonly SpotlightTarget[]>> = {
  keyboard: ['settings:keybinding:lock-all'],
  machines: ['settings:guest-image'],
  security: ['settings:secret-store'],
  integrations: ['settings:browser-extension', 'settings:servers'],
}

function sectionHasSpotlight(section: SettingsSectionId): boolean {
  return (SECTION_SPOTLIGHTS[section] ?? []).some(target => hasSpotlightFor(target))
}

function isEntryHash(hash: string): boolean {
  const [tab, section = ''] = hash.replace(/^#/, '').split('/')
  return tab === 'settings' && section === 'entry'
}

export function SettingsPage() {
  const [section, setSection] = useState<SettingsSectionId>(() => sectionFromHash(window.location.hash))
  const [entryDefaultOpen, setEntryDefaultOpen] = useState(() => isEntryHash(window.location.hash))
  const lastHashRef = useRef(window.location.hash)

  useEffect(() => {
    const onHash = () => {
      const hash = window.location.hash
      if (hash === lastHashRef.current) return
      lastHashRef.current = hash
      if (!hash.startsWith('#settings')) return
      setSection(sectionFromHash(hash))
      if (isEntryHash(hash)) setEntryDefaultOpen(true)
    }
    window.addEventListener('hashchange', onHash)
    window.addEventListener('popstate', onHash)
    return () => {
      window.removeEventListener('hashchange', onHash)
      window.removeEventListener('popstate', onHash)
    }
  }, [])
  // The address follows the section.
  useEffect(() => {
    const to = hashOfSection(section)
    if (window.location.hash === to) return
    lastHashRef.current = to
    window.history.replaceState(null, '', to)
  }, [section])
  // A new section opens from the top unless a spotlight jump is about to scroll to a card inside it.
  const scrollRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    if (!sectionHasSpotlight(section)) scrollRef.current?.scrollTo({ top: 0 })
  }, [section])
  const { state, reload } = useLoad(() => api.appSettings(), 'app-settings')
  // What a change returned replaces what was loaded.
  const [changed, setChanged] = useState<AppSettings | null>(null)
  const value = changed ?? (state.status === 'ready' ? state.value : null)
  const loadError = state.status === 'error' ? state.message : null

  return (
    <div className="relative flex min-h-0 min-w-0 flex-1">
      <SettingsSidebarNav active={section} onPick={setSection} />
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <header data-tauri-drag-region
          className="flex h-(--workspace-topbar-height) shrink-0 items-center justify-between gap-3 border-b border-border/60 px-8 narrow:px-4">
          <SettingsBreadcrumb section={section} />
        </header>
        <div ref={scrollRef} data-settings-page-scroll
          className="min-h-0 flex-1 overflow-y-auto overscroll-contain [scrollbar-gutter:stable]">
          <div
            key={section}
            data-settings-section-body={section}
            className="mx-auto flex w-full max-w-3xl flex-col gap-8 px-8 pt-6 pb-10 animate-section-in motion-reduce:animate-none narrow:px-4"
          >
            <SettingsSectionContent
              section={section}
              value={value}
              error={loadError}
              onRetry={reload}
              onChange={setChanged}
              entryDefaultOpen={entryDefaultOpen}
              onEntryDefaultOpenChange={setEntryDefaultOpen}
              onNavigateSection={(nextSection, target) => {
                if (target) requestSpotlight(target)
                setSection(nextSection)
              }}
            />
          </div>
        </div>
      </div>
    </div>
  )
}

function SettingsSectionContent({
  section, value, error, onRetry, onChange, entryDefaultOpen, onEntryDefaultOpenChange, onNavigateSection,
}: {
  section: SettingsSectionId
  value: AppSettings | null
  error: string | null
  onRetry: () => void
  onChange: (next: AppSettings) => void
  entryDefaultOpen: boolean
  onEntryDefaultOpenChange: (open: boolean) => void
  onNavigateSection: (nextSection: SettingsSectionId, target?: SpotlightTarget) => void
}) {
  if (section === 'keyboard') return <KeyboardSettings />
  if (section === 'appearance') return <AppearanceSettings />
  if (section === 'terminal') return <TerminalSettingsSection />
  if (section === 'general') {
    return (
      <>
        <GeneralSettings value={value} error={!value ? error : null} onRetry={onRetry} onChange={onChange} />
        {value ? (
          <AboutSettings
            value={value.about}
            currentImageId={value.image?.id ?? null}
            autoUpdateImages={value.autoUpdateImages}
            autoUpdateServerParts={value.autoUpdateServerParts}
            onNavigateSection={(nextSection, target) => onNavigateSection(nextSection, target)}
            onSettingsChange={onChange}
          />
        ) : !error ? (
          <SettingsGroupSkeleton rows={3} title description control="button" label={t('Loading the settings')} />
        ) : null}
      </>
    )
  }
  if (section === 'network') {
    return <NetworkSettingsSection advancedOpen={entryDefaultOpen} onAdvancedOpenChange={onEntryDefaultOpenChange} />
  }
  if (section === 'security') {
    return (
      <SecuritySettingsSection
        value={value}
        error={error}
        onRetry={onRetry}
        onChange={onChange}
        onOpenLockShortcut={() => onNavigateSection('keyboard', 'settings:keybinding:lock-all')}
      />
    )
  }
  if (section === 'integrations') {
    return <IntegrationsSection value={value} error={error} onRetry={onRetry} onChange={onChange} />
  }
  if (value) return <MachinesSettingsSection value={value} onChange={onChange} />
  if (error) return <SettingsLoadError message={error} onRetry={onRetry} />
  return <SettingsLoadingCard />
}

function NetworkSettingsSection({ advancedOpen, onAdvancedOpenChange }: {
  advancedOpen: boolean
  onAdvancedOpenChange: (open: boolean) => void
}) {
  return (
    <>
      <ProxyLibrarySection />
      <Collapsible open={advancedOpen} onOpenChange={onAdvancedOpenChange}>
        <CollapsibleTrigger className="group/fold flex items-center gap-1.5 rounded-md text-xs font-medium text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
          <ChevronRightIcon aria-hidden
            className="size-3.5 shrink-0 transition-transform duration-hover ease-out motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
          <span>{t('Advanced routing')}</span>
        </CollapsibleTrigger>
        <CollapsiblePanel>
          <div className="pt-3">
            <EntryDefaultSection />
          </div>
        </CollapsiblePanel>
      </Collapsible>
      <IpQualityKeysSection />
    </>
  )
}

function SecuritySettingsSection({ value, error, onRetry, onChange, onOpenLockShortcut }: {
  value: AppSettings | null
  error: string | null
  onRetry: () => void
  onChange: (next: AppSettings) => void
  onOpenLockShortcut: () => void
}) {
  return (
    <>
      <SecretsSettings />
      {value ? <PrivacySettings value={value.privacy} onChange={onChange} onOpenShortcut={onOpenLockShortcut} />
        : error ? <SettingsLoadError message={error} onRetry={onRetry} />
        : <SettingsLoadingCard />}
    </>
  )
}

function SettingsLoadError({ message, onRetry }: { message: string; onRetry: () => void }) {
  return (
    <div className="flex flex-col items-start gap-2 text-sm">
      <span className="text-foreground">{t("Couldn't load the settings")}</span>
      <span className="text-xs text-muted-foreground">{message}</span>
      <InlineButton tone="muted" onClick={onRetry}>{t('Retry')}</InlineButton>
    </div>
  )
}

function SettingsLoadingCard() {
  return <SettingsGroupSkeleton rows={3} title description control="select" label={t('Loading the settings')} />
}

function MachinesSettingsSection({ value, onChange }: {
  value: AppSettings
  onChange: (next: AppSettings) => void
}) {
  const needsImage = !value.image || value.image.outdated
  const imageBlock = (
    <Spotlight target="settings:guest-image">
      <ImageSettings value={value.image} currentBrowserVersion={value.currentBrowserVersion} old={value.oldImages} onChange={onChange} />
    </Spotlight>
  )
  return (
    <>
      {needsImage ? imageBlock : null}
      <MachineSettings value={value.idle} updates={value.updateHarnesses} onChange={onChange} />
      {needsImage ? null : imageBlock}
      <StorageSection value={value.harnessCache} onChange={onChange} />
    </>
  )
}
