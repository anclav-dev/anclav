/* «New profile» dialog in 3 calm, spacious zones (`max-w-dialog-lg`):
   Header  — Title + compact «Templates» menu (saved templates, From profile…, Save template)
   Zone 1  — 3 flagship presets (AI Agent [default], Private Browser, Clean Linux)
   Zone 2  — Core fields in a tidy 2-column grid (Name + Network, or Name + Folder
             then Network; Location always visible) and Encrypt disk toggle
   Zone 3  — Unified hairline expandable group (Hardware + Customize modules),
             collapsed by default with crisp 1-line summaries
   Footer  — Cancel, Create, Create & Start. */
import { useEffect, useState } from 'react'
import { HardDriveDownloadIcon, LaptopIcon, ServerIcon } from 'lucide-react'

import { hashOfSection } from '~/features/settings'
import type { ServerMode, ServerView } from '~/shared/api'
import { useFolders } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { requestSpotlight } from '~/shared/lib/spotlight'
import { useProfiles } from '~/shared/profiles-store'
import { isSshExitFormValid } from '~/shared/ssh-exit-form'
import { STORAGE_KEYS, writeStored } from '~/shared/storage'
import { Alert, AlertAction, AlertDescription } from '~/shared/ui/alert'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'
import { useLocalProfilesUnavailable, useRemoteServersUnavailable } from '~/shared/win-engine-store'

import {
  EncryptDiskRow, FolderField, HardwareRow, LocationField, NameField, ServerPickerField,
} from './NewProfileFields'
import { ModulesSection } from './NewProfileModules'
import { DirectHostModeSection } from './NewProfileDirectHost'
import { ExitInlineDetails, ExitSelect } from './NewProfileNetworkField'
import { NewProfileTemplatesMenu, QuickStartBar } from './NewProfileQuickStart'
import { clampResources, fallbackSizes, sameResources, sizesForServer, type Place } from './new-profile-model'
import type { CreatedProfileMeta } from './new-profile-submit'
import { useNewProfileActions, useNewProfileForm, useNewProfileSources } from './use-new-profile'

function deriveDialogState(
  src: ReturnType<typeof useNewProfileSources>,
  form: ReturnType<typeof useNewProfileForm>,
  localUnavailable: boolean,
  remoteUnavailable: boolean,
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
    && (form.exitChoice !== 'ssh' || isSshExitFormValid(form.sshForm))
  )
  const canCreate = Boolean(
    src.drawn && resources && !form.creating && !browserPending && networkReady && !directLimitReached
      && !remoteUnavailable
      && (!localUnavailable || form.place === 'server')
      && (form.place !== 'server' || src.server),
  )
  return {
    selectedServer, isDirectOnlyServer, canOptInDirect, runtimeMode, isDirectHost, directLimitReached,
    sizes, autoResources, resources, isAutoHardware, canEncrypt, encrypted, canInstallBrowser, canCreate,
  }
}

/** A server changed here (its user made): every list shows the new one. */
function replaceServer(
  src: ReturnType<typeof useNewProfileSources>,
  form: ReturnType<typeof useNewProfileForm>,
  changed: ServerView,
) {
  const swap = (list: ServerView[]) => list.map(s => (s.id === changed.id ? changed : s))
  src.setServers(swap)
  src.setAllServers(swap)
  form.setServerError(null)
}

function RemoteOnlyLocationField({ place, onPlace }: { place: Place; onPlace: (next: Place) => void }) {
  const note = t('Local microVMs require Windows 11 x64 with nested KVM; remote servers work normally.')
  const places: SelectOption<Place>[] = [
    { value: 'here', label: t('This computer'), icon: <LaptopIcon aria-hidden />, disabled: true, hint: note },
    { value: 'server', label: t('Server'), icon: <ServerIcon aria-hidden />, tip: t('Runs on your server, around the clock') },
  ]
  return (
    <SettingsField label={t('Location')} hint={note}>
      <OptionSelect
        label={t('Location')}
        value={place}
        options={places}
        onChange={next => { if (next === 'server') onPlace(next) }}
      />
    </SettingsField>
  )
}

function CoreFieldsZone({
  src, form, derived, actions, folders, error, remoteOnly, locationDisabled, onAddServer,
}: {
  src: ReturnType<typeof useNewProfileSources>
  form: ReturnType<typeof useNewProfileForm>
  derived: ReturnType<typeof deriveDialogState>
  actions: ReturnType<typeof useNewProfileActions>
  folders: ReturnType<typeof useFolders>['folders']
  error: string
  remoteOnly: boolean; locationDisabled: boolean
  onAddServer: () => void
}) {
  const onExitChange = (next: typeof form.exitChoice) => {
    form.setExitChoice(next)
    form.setActiveTemplateId(null)
  }
  const nameField = (
    <NameField name={form.name} placeholder={form.suggestedName} onName={form.setName}
      error={error} onSubmit={() => { void actions.create() }} />
  )
  const exitSelect = (
    <ExitSelect value={form.exitChoice} proxies={src.proxies}
      onChange={onExitChange} onClearError={() => form.setProxyError('')} />
  )
  const exitDetails = (
    <ExitInlineDetails
      key={`exit-${form.openSeq}`} value={form.exitChoice} disabled={form.creating}
      proxies={src.proxies} servers={src.allServers}
      proxyLine={form.proxyLine} onProxyLine={form.setProxyLine}
      proxyProtocol={form.proxyProtocol} onProxyProtocol={form.setProxyProtocol}
      proxyError={form.proxyError} onProxyError={form.setProxyError}
      pickedWg={form.pickedWg} onPickedWg={form.setPickedWg}
      sshForm={form.sshForm} onSshForm={form.setSshForm}
      onChange={onExitChange}
      onProxyAdded={proxy => src.setProxies(prev => prev.some(p => p.id === proxy.id) ? prev : [...prev, proxy])}
      placedOn={form.place === 'server' ? src.server || undefined : undefined}
      allowLocalDetect={!remoteOnly && !locationDisabled && form.place !== 'server'}
    />
  )
  const locationField = remoteOnly
    ? <RemoteOnlyLocationField place={form.place} onPlace={form.changePlace} />
    : <LocationField place={form.place} disabled={locationDisabled} onPlace={form.changePlace} />
  const serverField = form.place === 'server' ? (
    <ServerPickerField servers={src.servers} serversLoaded={src.serversLoaded}
      server={src.server} onServer={form.changeServer} onAddServer={onAddServer} />
  ) : null
  const encryptUnavailable = derived.isDirectHost
    ? t('Requires KVM microVM (unavailable in Direct VPS mode).')
    : !derived.canEncrypt && form.place === 'server' ? t('Requires gocryptfs on this server.') : undefined

  return (
    <div className="flex flex-col gap-3.5">
      {folders.length === 0 ? (
        <div className="flex flex-col gap-3">
          <div className="grid grid-cols-1 items-start gap-3 sm:grid-cols-2">
            {nameField}
            {derived.isDirectHost ? null : exitSelect}
          </div>
          {derived.isDirectHost ? null : exitDetails}
          <div className="grid grid-cols-1 items-start gap-3 sm:grid-cols-2">
            {locationField}
            {serverField}
          </div>
        </div>
      ) : (
        <div className="flex flex-col gap-3">
          <div className="grid grid-cols-1 items-start gap-3 sm:grid-cols-2">
            {nameField}
            <FolderField folders={folders} folder={form.folder} onFolder={form.setFolder} />
          </div>
          <div className="grid grid-cols-1 items-start gap-3 sm:grid-cols-2">
            {locationField}
            {form.place === 'server' ? serverField : exitSelect}
          </div>
          {form.place === 'server' && !derived.isDirectHost ? (
            <div className="grid grid-cols-1 items-start gap-3 sm:grid-cols-2">
              {exitSelect}
            </div>
          ) : null}
          {derived.isDirectHost ? null : exitDetails}
        </div>
      )}

      <DirectHostModeSection
        selectedServer={derived.selectedServer} canOptInDirect={derived.canOptInDirect}
        isDirectHost={derived.isDirectHost} directLimitReached={derived.directLimitReached}
        directHostOptIn={form.directHostOptIn} serverError={form.serverError}
        onDirectHostOptIn={form.setDirectHostOptIn} onServerChanged={changed => replaceServer(src, form, changed)}
      />

      <EncryptDiskRow
        place={form.place} encrypted={derived.encrypted} disabled={!derived.canEncrypt}
        unavailableReason={encryptUnavailable} onEncrypt={form.setEncryptDisk}
      />
    </div>
  )
}

function NewProfileBody({
  src, form, derived, actions, folders, error, localUnavailable, remoteUnavailable, savingTemplate, onCancelSaveTemplate, onFinishSetup, onAddServer,
}: {
  src: ReturnType<typeof useNewProfileSources>
  form: ReturnType<typeof useNewProfileForm>
  derived: ReturnType<typeof deriveDialogState>
  actions: ReturnType<typeof useNewProfileActions>
  folders: ReturnType<typeof useFolders>['folders']
  error: string
  localUnavailable: boolean
  remoteUnavailable: boolean
  savingTemplate: boolean
  onCancelSaveTemplate: () => void
  onFinishSetup: () => void
  onAddServer: () => void
}) {
  const clearPreset = () => { form.setActivePreset(null); form.setActiveTemplateId(null) }
  const needsImageSetup = !localUnavailable && form.place === 'here' && (src.imageState === 'missing' || src.imageState === 'outdated')
  return (
    <DialogPanel className="space-y-4 pb-2">
      {remoteUnavailable ? (
        <Alert variant="warning">
          <AlertDescription>
            {t('The WSL2 engine must be ready and unlocked before creating local or remote profiles. Follow the status banner above, then try again.')}
          </AlertDescription>
        </Alert>
      ) : null}
      {src.drawError && !src.drawn ? (
        <Alert variant="error">
          <AlertDescription><VisibleText text={src.drawError} /></AlertDescription>
          <AlertAction>
            <Button size="xs" variant="outline" onClick={src.draw}>{t('Retry')}</Button>
          </AlertAction>
        </Alert>
      ) : null}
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
        key={`qs-${form.openSeq}`} imageState={src.imageState} isDirectHost={derived.isDirectHost}
        activePreset={form.activePreset} savingOpen={savingTemplate}
        onSelectPreset={actions.selectPreset} onSaveTemplate={actions.saveTemplate} onCancelSave={onCancelSaveTemplate}
      />

      <CoreFieldsZone
        src={src} form={form} derived={derived} actions={actions}
        folders={folders} error={error} remoteOnly={localUnavailable && !remoteUnavailable} locationDisabled={remoteUnavailable} onAddServer={onAddServer}
      />

      <div className="divide-y divide-border/60 border-t border-border/60">
        {derived.isDirectHost ? null : (
          <HardwareRow
            resources={derived.resources} recommended={derived.autoResources}
            sizes={derived.sizes} isAuto={derived.isAutoHardware}
            expanded={form.hardwareOpen} onToggle={() => form.setHardwareOpen(v => !v)}
            onChange={next => { form.setCustomResources(next); clearPreset() }}
            onResetAuto={() => form.setCustomResources(null)}
          />
        )}
        <ModulesSection
          expanded={form.modulesOpen} onToggle={() => form.setModulesOpen(v => !v)}
          isDirectHost={derived.isDirectHost} imageState={src.imageState}
          agentsEnabled={form.agentsEnabled} onAgentsEnabled={v => { form.setAgentsEnabled(v); clearPreset() }}
          browserEnabled={form.browserEnabled} onBrowserEnabled={v => { form.setBrowserEnabled(v); clearPreset() }}
          browserOs={form.browserOs} onBrowserOs={v => { form.setBrowserOs(v); form.setActiveTemplateId(null) }}
          browserMatchDevice={form.browserMatchDevice} onBrowserMatchDevice={v => { form.setBrowserMatchDevice(v); form.setActiveTemplateId(null) }}
          personaEnabled={form.personaEnabled} onPersonaEnabled={v => { form.setPersonaEnabled(v); clearPreset() }}
          vaultEnabled={form.vaultEnabled} onVaultEnabled={v => { form.setVaultEnabled(v); clearPreset() }}
          drawn={src.drawn} onDraw={src.draw}
          cpuModels={src.cpuModels} cpuKey={form.cpuKey} onCpuKey={form.setCpuKey}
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
  const localUnavailable = useLocalProfilesUnavailable()
  const remoteUnavailable = useRemoteServersUnavailable()
  const profiles = profilesState.status === 'ready' ? profilesState.profiles : []
  const [error, setError] = useState('')
  const [savingTemplate, setSavingTemplate] = useState(false)
  const src = useNewProfileSources(open)
  const form = useNewProfileForm(open, profiles, src, setError)
  const [prevSeq, setPrevSeq] = useState(form.openSeq)
  if (form.openSeq !== prevSeq) {
    setPrevSeq(form.openSeq)
    setSavingTemplate(false)
  }
  const { place, changePlace } = form
  useEffect(() => {
    if (open && localUnavailable && !remoteUnavailable && place === 'here') changePlace('server')
  }, [open, localUnavailable, remoteUnavailable, place, changePlace])
  const derived = deriveDialogState(src, form, localUnavailable, remoteUnavailable)

  const actions = useNewProfileActions({
    src, form, sizes: derived.sizes, resources: derived.resources,
    encrypted: derived.encrypted, canInstallBrowser: derived.canInstallBrowser,
    runtimeMode: derived.runtimeMode, directLimitReached: derived.directLimitReached,
    setError, onOpenChange, onCreated,
  })
  const finishSetup = () => {
    if (form.committing) return
    onOpenChange(false)
    if (onSetupImage) onSetupImage()
    else {
      requestSpotlight('settings:guest-image')
      window.location.hash = hashOfSection('machines')
    }
  }

  const addServer = () => {
    if (form.committing) return
    onOpenChange(false)
    writeStored(STORAGE_KEYS.labsRemoteServers, '1')
    requestSpotlight('settings:servers')
    window.location.hash = hashOfSection('integrations')
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next && form.committing) return; onOpenChange(next) }}>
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
          folders={folders} error={error} localUnavailable={localUnavailable} remoteUnavailable={remoteUnavailable}
          savingTemplate={savingTemplate} onCancelSaveTemplate={() => setSavingTemplate(false)}
          onFinishSetup={finishSetup} onAddServer={addServer}
        />
        <DialogFooter className="sm:items-center">
          <DialogClose disabled={form.committing} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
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
