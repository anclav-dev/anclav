/* «New profile» dialog in 3 calm, spacious zones (`max-w-dialog-lg`):
   Header  — Title + compact «Templates» menu (saved templates, From profile…, Save template)
   Zone 1  — 3 flagship presets (AI Agent [default], Private Browser, Clean Linux)
   Zone 2  — Core fields in a tidy 2-column grid (Name + Network, or Name + Folder
             then Network; Location shown only when remote servers exist) and Encrypt disk toggle
   Zone 3  — Unified hairline expandable group (Hardware + Customize modules),
             collapsed by default with crisp 1-line summaries
   Footer  — Cancel, Create (no Add server clutter when no servers are configured). */
import { useState } from 'react'
import { HardDriveDownloadIcon, ServerIcon, TriangleAlertIcon } from 'lucide-react'

import { hashOfSection } from '~/features/settings'
import type { ServerMode } from '~/shared/api'
import { useFolders } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  EncryptDiskRow, FolderField, HardwareRow, LocationField, NameField,
} from './NewProfileFields'
import { ModulesSection } from './NewProfileModules'
import { ExitInlineDetails, ExitSelect } from './NewProfileNetworkField'
import { NewProfileTemplatesMenu, QuickStartBar } from './NewProfileQuickStart'
import { clampResources, fallbackSizes, sameResources, sizesForServer } from './new-profile-model'
import type { CreatedProfileMeta } from './new-profile-submit'
import { useNewProfileActions, useNewProfileForm, useNewProfileSources } from './use-new-profile'

function deriveDialogState(
  src: ReturnType<typeof useNewProfileSources>,
  form: ReturnType<typeof useNewProfileForm>,
) {
  const baseSizes = src.drawn
    ? (src.drawn.sizes ?? fallbackSizes(src.drawn.maxCores, src.drawn.maxMemoryMib, src.drawn.resources.diskMib))
    : null
  const selectedServer = form.place === 'server' ? src.servers.find(s => s.id === src.server) : undefined
  const isDirectOnlyServer = Boolean(selectedServer && !selectedServer.supportsMicroVm && selectedServer.supportsDirectHost)
  const canOptInDirect = Boolean(selectedServer && selectedServer.supportsMicroVm && selectedServer.supportsDirectHost && selectedServer.profiles.length === 0)
  const runtimeMode: ServerMode = form.place === 'server' && (isDirectOnlyServer || (canOptInDirect && form.directHostOptIn))
    ? 'direct_host'
    : 'micro_vm'
  const isDirectHost = form.place === 'server' && runtimeMode === 'direct_host'
  const directLimitReached = Boolean(
    form.place === 'server' && selectedServer && (
      (isDirectHost && selectedServer.profiles.length > 0) || selectedServer.hasDirectProfile
    ),
  )
  const sizes = baseSizes
    ? (selectedServer ? sizesForServer(baseSizes, selectedServer.health.facts?.freeGib) : baseSizes)
    : null
  const autoResources = src.drawn && sizes
    ? (selectedServer && sizes.recommended ? clampResources(sizes.recommended, sizes) : src.drawn.resources)
    : null
  const resources = autoResources && sizes
    ? (form.customResources ? clampResources(form.customResources, sizes) : autoResources)
    : null
  const isAutoHardware = Boolean(autoResources && resources && sameResources(resources, autoResources))
  const canEncrypt = !isDirectHost && (form.place === 'here' || selectedServer?.health.facts?.gocryptfs === true)
  const encrypted = canEncrypt && form.encryptDisk
  const canInstallBrowser = isDirectHost || src.imageState === 'ready'
  const browserPending = !isDirectHost && form.browserEnabled && src.imageState === null
  const networkReady = isDirectHost || (
    (form.exitChoice !== 'new-proxy' || form.proxyLine.trim().length > 0)
    && (form.exitChoice !== 'wireguard' || form.pickedWg !== null)
  )
  const canCreate = Boolean(
    src.drawn && resources && !form.creating && !browserPending && networkReady && !directLimitReached && (form.place !== 'server' || src.server),
  )
  return {
    selectedServer, isDirectOnlyServer, canOptInDirect, runtimeMode, isDirectHost, directLimitReached,
    sizes, autoResources, resources, isAutoHardware, canEncrypt, encrypted, canInstallBrowser, canCreate,
  }
}

function DirectHostModeSection({
  form,
  derived,
}: {
  form: ReturnType<typeof useNewProfileForm>
  derived: ReturnType<typeof deriveDialogState>
}) {
  return (
    <>
      {derived.canOptInDirect ? (
        <div className="flex items-center justify-between gap-3">
          <div className="flex min-w-0 flex-col gap-0.5">
            <span className="text-sm font-medium text-foreground">{t('Direct VPS mode (Advanced)')}</span>
            <span className="text-xs text-muted-foreground">
              {t('Run 1 profile directly on this server without a KVM microVM.')}
            </span>
          </div>
          <Switch
            aria-label={t('Direct VPS mode (Advanced)')}
            checked={form.directHostOptIn}
            onCheckedChange={v => form.setDirectHostOptIn(Boolean(v))}
          />
        </div>
      ) : null}

      {derived.directLimitReached && derived.selectedServer ? (
        <div role="alert" className="flex items-start gap-2 rounded-2xl stage-panel px-3.5 py-2.5 text-xs text-foreground">
          <TriangleAlertIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-warning" />
          <span>
            <VisibleText
              text={t('«{name}» runs in Direct VPS mode and already hosts «{existing}» (1 profile per VPS).', {
                name: derived.selectedServer.name,
                existing: derived.selectedServer.profiles[0] ?? '',
              })}
            />
          </span>
        </div>
      ) : derived.isDirectHost ? (
        <div role="status" className="flex items-start gap-2 rounded-2xl stage-panel px-3.5 py-2.5 text-xs text-muted-foreground">
          <ServerIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
          <span>
            {t('Direct VPS mode (1 profile per VPS): runs directly on the server with host Vault proxy & Request journal, .git/hooks quarantine, Terminal, Files, Ports, Processes, Vault, AI agents & userspace Camoufox browser. Uses the VPS network directly; microVM sizing, disk encryption & hardware Device Identity require KVM.')}
          </span>
        </div>
      ) : null}
    </>
  )
}

function CoreFieldsZone({
  src, form, derived, actions, folders, error,
}: {
  src: ReturnType<typeof useNewProfileSources>
  form: ReturnType<typeof useNewProfileForm>
  derived: ReturnType<typeof deriveDialogState>
  actions: ReturnType<typeof useNewProfileActions>
  folders: ReturnType<typeof useFolders>['folders']
  error: string
}) {
  const onExitChange = (next: typeof form.exitChoice) => {
    form.setExitChoice(next)
    form.setActiveTemplateId(null)
  }
  const nameField = (
    <NameField
      name={form.name}
      placeholder={form.suggestedName}
      onName={form.setName}
      error={error}
      onSubmit={() => { void actions.create() }}
    />
  )
  const exitSelect = (
    <ExitSelect
      value={form.exitChoice}
      proxies={src.proxies}
      onChange={onExitChange}
      onClearError={() => form.setProxyError('')}
    />
  )
  const exitDetails = (
    <ExitInlineDetails
      key={`exit-${form.openSeq}`}
      value={form.exitChoice}
      proxyLine={form.proxyLine}
      onProxyLine={form.setProxyLine}
      proxyError={form.proxyError}
      onProxyError={form.setProxyError}
      pickedWg={form.pickedWg}
      onPickedWg={form.setPickedWg}
      onChange={onExitChange}
      onProxyAdded={proxy => src.setProxies(prev => prev.some(p => p.id === proxy.id) ? prev : [...prev, proxy])}
    />
  )

  return (
    <div className="flex flex-col gap-3.5">
      {folders.length === 0 ? (
        <div className="flex flex-col gap-2.5">
          <div className={derived.isDirectHost ? undefined : 'grid grid-cols-1 items-start gap-3 sm:grid-cols-2'}>
            {nameField}
            {derived.isDirectHost ? null : exitSelect}
          </div>
          {derived.isDirectHost ? null : exitDetails}
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <div className="grid grid-cols-1 items-start gap-3 sm:grid-cols-2">
            {nameField}
            <FolderField folders={folders} folder={form.folder} onFolder={form.setFolder} />
          </div>
          {derived.isDirectHost ? null : (
            <div className="flex flex-col gap-2.5">
              {exitSelect}
              {exitDetails}
            </div>
          )}
        </div>
      )}

      {src.servers.length > 0 ? (
        <LocationField
          place={form.place}
          onPlace={form.changePlace}
          servers={src.servers}
          server={src.server}
          onServer={form.changeServer}
        />
      ) : null}

      <DirectHostModeSection form={form} derived={derived} />

      {derived.canEncrypt ? (
        <EncryptDiskRow
          place={form.place}
          encrypted={derived.encrypted}
          onEncrypt={form.setEncryptDisk}
        />
      ) : null}
    </div>
  )
}

function NewProfileBody({
  src, form, derived, actions, folders, error, savingTemplate, onCancelSaveTemplate, onFinishSetup,
}: {
  src: ReturnType<typeof useNewProfileSources>
  form: ReturnType<typeof useNewProfileForm>
  derived: ReturnType<typeof deriveDialogState>
  actions: ReturnType<typeof useNewProfileActions>
  folders: ReturnType<typeof useFolders>['folders']
  error: string
  savingTemplate: boolean
  onCancelSaveTemplate: () => void
  onFinishSetup: () => void
}) {
  const clearPreset = () => { form.setActivePreset(null); form.setActiveTemplateId(null) }
  const needsImageSetup = form.place === 'here' && (src.imageState === 'missing' || src.imageState === 'outdated')
  return (
    <DialogPanel className="space-y-4 pb-2">
      {needsImageSetup ? (
        <div role="status" className="flex flex-wrap items-center justify-between gap-2.5 rounded-md border border-border/60 bg-secondary px-3 py-2 text-xs">
          <div className="flex min-w-0 items-center gap-2">
            <HardDriveDownloadIcon aria-hidden className="size-4 shrink-0 text-warning" />
            <span className="text-foreground">
              {src.imageState === 'outdated'
                ? t('Your VM runtime is outdated. Update it before starting a machine.')
                : t('No VM runtime installed yet. Finish setup before starting a machine.')}
            </span>
          </div>
          <Button size="xs" variant="outline" onClick={onFinishSetup}>
            {t('Finish setup')}
          </Button>
        </div>
      ) : null}

      <QuickStartBar
        key={`qs-${form.openSeq}`}
        imageState={src.imageState}
        activePreset={form.activePreset}
        savingOpen={savingTemplate}
        hidePresets={derived.isDirectHost}
        onSelectPreset={actions.selectPreset}
        onSaveTemplate={actions.saveTemplate}
        onCancelSave={onCancelSaveTemplate}
      />

      <CoreFieldsZone
        src={src}
        form={form}
        derived={derived}
        actions={actions}
        folders={folders}
        error={error}
      />

      <div className="divide-y divide-border/60 border-t border-border/60">
        {derived.isDirectHost ? null : (
          <HardwareRow
            resources={derived.resources}
            recommended={derived.autoResources}
            sizes={derived.sizes}
            isAuto={derived.isAutoHardware}
            expanded={form.hardwareOpen}
            onToggle={() => form.setHardwareOpen(v => !v)}
            onChange={next => { form.setCustomResources(next); clearPreset() }}
            onResetAuto={() => form.setCustomResources(null)}
          />
        )}
        <ModulesSection
          expanded={form.modulesOpen}
          onToggle={() => form.setModulesOpen(v => !v)}
          isDirectHost={derived.isDirectHost}
          agentsEnabled={form.agentsEnabled}
          onAgentsEnabled={v => { form.setAgentsEnabled(v); clearPreset() }}
          imageState={src.imageState}
          browserEnabled={form.browserEnabled}
          onBrowserEnabled={v => { form.setBrowserEnabled(v); clearPreset() }}
          browserOs={form.browserOs}
          onBrowserOs={v => { form.setBrowserOs(v); form.setActiveTemplateId(null) }}
          browserMatchDevice={form.browserMatchDevice}
          onBrowserMatchDevice={v => { form.setBrowserMatchDevice(v); form.setActiveTemplateId(null) }}
          personaEnabled={form.personaEnabled}
          onPersonaEnabled={v => { form.setPersonaEnabled(v); clearPreset() }}
          vaultEnabled={form.vaultEnabled}
          onVaultEnabled={v => { form.setVaultEnabled(v); clearPreset() }}
          drawn={src.drawn}
          onDraw={src.draw}
          cpuModels={src.cpuModels}
          cpuKey={form.cpuKey}
          onCpuKey={form.setCpuKey}
        />
      </div>
    </DialogPanel>
  )
}

export function NewProfileDialog({ open, onOpenChange, onCreated, onSetupImage }: {
  open: boolean
  onOpenChange: (open: boolean) => void
  /** The new profile's id and post-create routing metadata. */
  onCreated: (id: string, opts?: CreatedProfileMeta) => void
  /** Reopens the first-run setup screen when no guest image is installed or it is outdated. */
  onSetupImage?: () => void
}) {
  const { folders } = useFolders()
  const { state: profilesState } = useProfiles()
  const profiles = profilesState.status === 'ready' ? profilesState.profiles : []
  const [error, setError] = useState('')
  const [savingTemplate, setSavingTemplate] = useState(false)
  const src = useNewProfileSources(open, setError)
  const form = useNewProfileForm(open, profiles, src, setError)
  const [prevSeq, setPrevSeq] = useState(form.openSeq)
  if (form.openSeq !== prevSeq) {
    setPrevSeq(form.openSeq)
    setSavingTemplate(false)
  }
  const derived = deriveDialogState(src, form)

  const actions = useNewProfileActions({
    src, form, sizes: derived.sizes, resources: derived.resources,
    encrypted: derived.encrypted, canInstallBrowser: derived.canInstallBrowser,
    runtimeMode: derived.runtimeMode, directLimitReached: derived.directLimitReached,
    setError, onOpenChange, onCreated,
  })
  const finishSetup = () => {
    onOpenChange(false)
    if (onSetupImage) onSetupImage()
    else {
      requestSpotlight('settings:guest-image')
      window.location.hash = hashOfSection('machines')
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-lg dialog-h-xl">
        <DialogHeader className="flex-row items-center justify-between gap-2">
          <DialogTitle>{t('New profile')}</DialogTitle>
          <NewProfileTemplatesMenu
            activeTemplateId={form.activeTemplateId}
            templates={src.templates}
            profiles={profiles}
            copyingProfile={form.copyingProfile}
            onSelectTemplate={actions.selectTemplate}
            onDeleteTemplate={actions.deleteTemplate}
            onCopyProfile={id => { void actions.copyFromProfile(id) }}
            onStartSaveTemplate={() => setSavingTemplate(true)}
          />
        </DialogHeader>
        <NewProfileBody
          src={src} form={form} derived={derived} actions={actions}
          folders={folders} error={error}
          savingTemplate={savingTemplate}
          onCancelSaveTemplate={() => setSavingTemplate(false)}
          onFinishSetup={finishSetup}
        />
        <DialogFooter className="sm:items-center">
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button variant="outline" disabled={!derived.canCreate} onClick={() => { void actions.create(false) }}>
            {form.creatingMode === 'stopped' ? <Spinner /> : null}
            {t('Create')}
          </Button>
          <Button disabled={!derived.canCreate} onClick={() => { void actions.create(true) }}>
            {form.creatingMode === 'start' ? <Spinner /> : null}
            {t('Create & Start')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
