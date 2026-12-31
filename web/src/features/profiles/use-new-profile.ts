/* Data fetching, form state, template/profile actions, and submission for
   «New profile» (`NewProfileDialog.tsx`). */
import { useEffect, useRef, useState } from 'react'

import {
  api, CoreError, errorMessage, type BrowserOs, type CpuModelOption, type DrawnDevice,
  type PickedWireGuardView, type ProfileSummary, type ProfileTemplateView, type ProxyProtocolChoice,
  type Resources, type SavedProxyView, type ServerMode, type ServerView, type Sizes,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import {
  buildSshExitInput, clearSshHostKeyTrust, emptySshExitForm, isExpiredKeyPick, isSshExitFormValid, withoutKeyPick, type SshExitFormState,
} from '~/shared/ssh-exit-form'
import { readStored, STORAGE_KEYS } from '~/shared/storage'
import { showError } from '~/shared/ui/error-toast'

import { generateProfileName } from './name-generator'
import {
  draftFromProfile, draftFromTemplate, exitToTemplate, QUICK_PRESETS, type ExitChoice,
  type NewProfileDraft, type Place, type QuickPresetId,
} from './new-profile-model'
import {
  isNetworkSubmitError, launchCreatedProfile, NetworkStepError, postCreateView, SubmitCancelledError,
  submitNewProfile, type CreatedProfileMeta,
} from './new-profile-submit'

export type NewProfileImageState = 'missing' | 'outdated' | 'noBrowser' | 'ready'

function defaultServerId(servers: readonly ServerView[]): string {
  const available = servers.find(s => !s.hasDirectProfile && (s.supportsMicroVm || s.profiles.length === 0))
  return available?.id ?? servers[0]?.id ?? ''
}

export function useNewProfileSources(open: boolean) {
  const [drawn, setDrawn] = useState<DrawnDevice | null>(null)
  const [drawError, setDrawError] = useState('')
  const [servers, setServers] = useState<ServerView[]>([])
  const [allServers, setAllServers] = useState<ServerView[]>([])
  const [serversLoaded, setServersLoaded] = useState(false)
  const [server, setServer] = useState('')
  const [proxies, setProxies] = useState<SavedProxyView[]>([])
  const [templates, setTemplates] = useState<ProfileTemplateView[]>([])
  const [cpuModels, setCpuModels] = useState<CpuModelOption[]>([])
  const [imageState, setImageState] = useState<NewProfileImageState | null>(null)
  const sessionRef = useRef({ open, seq: 0 })
  const drawSeqRef = useRef(0)

  useEffect(() => {
    sessionRef.current = { open, seq: sessionRef.current.seq + 1 }
    return () => { sessionRef.current = { open: false, seq: sessionRef.current.seq + 1 } }
  }, [open])

  useEffect(() => {
    if (!open) return
    let current = true
    const sessionSeq = sessionRef.current.seq
    const drawSeq = ++drawSeqRef.current
    const isFreshDraw = () => current && sessionRef.current.open && sessionRef.current.seq === sessionSeq && drawSeqRef.current === drawSeq
    api.drawDevice().then(
      d => { if (isFreshDraw()) { setDrawn(d); setDrawError('') } },
      (e: unknown) => { if (isFreshDraw()) setDrawError(errorMessage(e)) },
    )
    api.listServers().then(all => {
      if (!current) return
      const usable = all.filter(x => x.usable)
      setAllServers(all)
      setServers(usable)
      setServer(defaultServerId(usable))
      setServersLoaded(true)
    }, () => { if (current) setServersLoaded(true) })
    api.listProxies().then(all => { if (current) setProxies(all) }, () => {})
    api.listTemplates().then(all => { if (current) setTemplates(all) }, () => {})
    api.cpuModels().then(all => { if (current) setCpuModels(all) }, () => {})
    api.appSettings().then(
      s => {
        if (!current) return
        if (!s.image) setImageState('missing')
        else if (s.image.outdated) setImageState('outdated')
        else if (!s.image.hasBrowser) setImageState('noBrowser')
        else setImageState('ready')
      },
      () => { if (current) setImageState('noBrowser') },
    )
    return () => { current = false }
  }, [open])

  const draw = () => {
    const sessionSeq = sessionRef.current.seq
    const drawSeq = ++drawSeqRef.current
    const isFresh = () => sessionRef.current.open && sessionRef.current.seq === sessionSeq && drawSeqRef.current === drawSeq
    setDrawn(null)
    setDrawError('')
    api.drawDevice().then(
      d => { if (isFresh()) { setDrawn(d); setDrawError('') } },
      (e: unknown) => { if (isFresh()) setDrawError(errorMessage(e)) },
    )
  }

  return {
    drawn, setDrawn, drawError, setDrawError, draw, sessionRef, servers, setServers, allServers, setAllServers,
    serversLoaded, setServersLoaded, server, setServer, proxies, setProxies,
    templates, setTemplates, cpuModels, imageState, setImageState,
  }
}

const DEFAULT_DRAFT: NewProfileDraft = {
  place: 'here',
  server: '',
  encryptDisk: false,
  exitChoice: 'none',
  resources: null,
  agentsEnabled: true,
  browserEnabled: true,
  browserOs: 'linux',
  browserMatchDevice: false,
  personaEnabled: false,
  vaultEnabled: false,
  cpuKey: null,
}

function isServerDirect(
  servers: readonly ServerView[],
  place: Place,
  serverId: string,
  optIn: boolean,
): boolean {
  if (place !== 'server') return false
  const srv = servers.find(s => s.id === serverId)
  if (!srv) return false
  return (!srv.supportsMicroVm && Boolean(srv.supportsDirectHost))
    || (Boolean(srv.supportsMicroVm) && Boolean(srv.supportsDirectHost) && srv.profiles.length === 0 && optIn)
}

export function useNewProfileForm(
  open: boolean,
  existingProfiles: readonly ProfileSummary[],
  src: ReturnType<typeof useNewProfileSources>,
  setError: (message: string) => void,
) {
  const [name, setName] = useState('')
  const [suggestedName, setSuggestedName] = useState(() => generateProfileName(existingProfiles.map(p => p.name)))
  const [creatingMode, setCreatingMode] = useState<'start' | 'stopped' | null>(null)
  const [committing, setCommitting] = useState(false)
  const creatingRef = useRef(false)
  const creating = creatingMode !== null
  const [place, setPlace] = useState<Place>('here')
  const [folder, setFolder] = useState('')
  const [exitChoice, setExitChoice] = useState<ExitChoice>('none')
  const [proxyLine, setProxyLine] = useState('')
  const [proxyProtocol, setProxyProtocol] = useState<ProxyProtocolChoice>('auto')
  const [proxyError, setProxyError] = useState('')
  const [pickedWg, setPickedWg] = useState<PickedWireGuardView | null>(null)
  const [sshForm, setSshForm] = useState<SshExitFormState>(() => emptySshExitForm())
  const [customResources, setCustomResources] = useState<Resources | null>(null)
  const [hardwareOpen, setHardwareOpen] = useState(false)
  const [modulesOpen, setModulesOpen] = useState(false)
  const [agentsEnabled, setAgentsEnabled] = useState(true)
  const [browserEnabled, setBrowserEnabled] = useState(true)
  const [browserOs, setBrowserOs] = useState<BrowserOs>('linux')
  const [browserMatchDevice, setBrowserMatchDevice] = useState(false)
  const [personaEnabled, setPersonaEnabled] = useState(false)
  const [vaultEnabled, setVaultEnabled] = useState(false)
  const [cpuKey, setCpuKey] = useState<string | null>(null)
  const [encryptDisk, setEncryptDisk] = useState(false)
  const [directHostOptIn, setDirectHostOptIn] = useState(false)
  // What the server picked cannot do for this profile, shown beside it.
  const [serverError, setServerError] = useState<{ server: string; message: string } | null>(null)
  const [activePreset, setActivePreset] = useState<QuickPresetId | null>('ai-agent')
  const [activeTemplateId, setActiveTemplateId] = useState<string | null>(null)
  const [copyingProfile, setCopyingProfile] = useState(false)
  const [openSeq, setOpenSeq] = useState(0)
  const sessionRef = src.sessionRef

  const applyDraft = (draft: NewProfileDraft, presetId: QuickPresetId | null, tplId: string | null) => {
    const nextServer = draft.place === 'server' && draft.server ? draft.server : src.server
    setPlace(draft.place)
    if (draft.place === 'server' && draft.server) src.setServer(draft.server)
    setEncryptDisk(draft.encryptDisk); setExitChoice(draft.exitChoice)
    setProxyLine(''); setProxyProtocol('auto'); setProxyError(''); setPickedWg(null); setSshForm(emptySshExitForm())
    setCustomResources(draft.resources); setAgentsEnabled(draft.agentsEnabled)
    const draftDirect = isServerDirect(src.servers, draft.place, nextServer, false)
    setBrowserEnabled(!draftDirect && src.imageState !== null && src.imageState !== 'ready' ? false : draft.browserEnabled)
    setBrowserOs(draft.browserMatchDevice ? 'linux' : draft.browserOs); setBrowserMatchDevice(draft.browserMatchDevice)
    setPersonaEnabled(draft.personaEnabled); setVaultEnabled(draft.vaultEnabled); setCpuKey(draft.cpuKey)
    setActivePreset(presetId); setActiveTemplateId(tplId)
  }

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    setOpenSeq(n => n + 1)
    if (open) {
      setName(''); setSuggestedName(generateProfileName(existingProfiles.map(p => p.name))); setError('')
      src.setDrawn(null); src.setDrawError(''); src.setImageState(null); src.setServers([]); src.setAllServers([]); src.setServer(''); src.setServersLoaded(false)
      setFolder(''); setHardwareOpen(false); setModulesOpen(false); setCopyingProfile(false)
      setDirectHostOptIn(false); applyDraft(DEFAULT_DRAFT, 'ai-agent', null); setBrowserEnabled(true)
    } else {
      // Clear plaintext proxy/SSH credentials & pending WG state immediately on close.
      setCreatingMode(null); setCommitting(false); setCopyingProfile(false)
      setProxyLine(''); setProxyProtocol('auto'); setProxyError(''); setPickedWg(null); setSshForm(emptySshExitForm())
    }
  }
  useEffect(() => { if (!open) creatingRef.current = false }, [open])

  const [prevImageState, setPrevImageState] = useState<NewProfileImageState | null>(src.imageState)
  const [prevServersLen, setPrevServersLen] = useState(src.servers.length)
  const allowAutoRemote = readStored(STORAGE_KEYS.labsRemoteServers) !== '0'
  if (src.imageState !== prevImageState) {
    setPrevImageState(src.imageState)
    const nextPlace: Place = allowAutoRemote && src.imageState === 'missing' && src.servers.length > 0 && place === 'here' ? 'server' : place
    if (nextPlace !== place) setPlace(nextPlace)
    if (src.imageState !== null && src.imageState !== 'ready' && !isServerDirect(src.servers, nextPlace, src.server, directHostOptIn)) {
      setBrowserEnabled(false)
      setActivePreset(curr => (curr === 'private-browser' ? null : curr))
    }
  }
  if (src.servers.length !== prevServersLen) {
    setPrevServersLen(src.servers.length)
    if (allowAutoRemote && prevServersLen === 0 && src.servers.length > 0 && src.imageState === 'missing' && place === 'here') {
      setPlace('server')
      if (isServerDirect(src.servers, 'server', src.server, directHostOptIn)) setBrowserEnabled(true)
    }
  }

  const hasGocryptfs = (id: string) => src.servers.find(s => s.id === id)?.health.facts?.gocryptfs === true
  const changePlace = (next: Place) => {
    if (next !== place) { setSshForm(clearSshHostKeyTrust); setProxyError('') }
    setPlace(next); setDirectHostOptIn(false); setActiveTemplateId(null)
    if (next === 'server' && !hasGocryptfs(src.server)) setEncryptDisk(false)
  }
  const changeServer = (nextId: string) => {
    if (nextId !== src.server) { setSshForm(clearSshHostKeyTrust); setProxyError('') }
    src.setServer(nextId); setDirectHostOptIn(false); setActiveTemplateId(null)
    if (!hasGocryptfs(nextId)) setEncryptDisk(false)
  }

  return {
    name, setName, suggestedName, creating, creatingMode, committing, setCommitting, creatingRef, setCreatingMode, place, changePlace, changeServer,
    folder, setFolder, exitChoice, setExitChoice, proxyLine, setProxyLine, proxyProtocol, setProxyProtocol,
    proxyError, setProxyError, pickedWg, setPickedWg, sshForm, setSshForm, customResources, setCustomResources,
    hardwareOpen, setHardwareOpen, modulesOpen, setModulesOpen, agentsEnabled, setAgentsEnabled,
    browserEnabled, setBrowserEnabled, browserOs, setBrowserOs,
    browserMatchDevice, setBrowserMatchDevice, personaEnabled, setPersonaEnabled, vaultEnabled, setVaultEnabled,
    cpuKey, setCpuKey, encryptDisk, setEncryptDisk, directHostOptIn, setDirectHostOptIn, activePreset, setActivePreset,
    serverError: serverError?.server === src.server ? serverError.message : '', setServerError,
    activeTemplateId, setActiveTemplateId, copyingProfile, setCopyingProfile, openSeq, sessionRef, applyDraft,
  }
}

type NewProfileActionsOpts = {
  src: ReturnType<typeof useNewProfileSources>
  form: ReturnType<typeof useNewProfileForm>
  sizes: Sizes | null
  resources: Resources | null
  encrypted: boolean
  canInstallBrowser: boolean
  runtimeMode: ServerMode
  directLimitReached: boolean
  setError: (message: string) => void
  onOpenChange: (open: boolean) => void
  onCreated: (id: string, opts?: CreatedProfileMeta) => void
}

async function runCreateProfile(opts: NewProfileActionsOpts, browserPending: boolean, start: boolean) {
  const { src, form, resources, encrypted, canInstallBrowser, runtimeMode, directLimitReached, setError, onOpenChange, onCreated } = opts
  const isDirect = form.place === 'server' && runtimeMode === 'direct_host'
  const sshExit = !isDirect && form.exitChoice === 'ssh' ? buildSshExitInput(form.sshForm) : null
  const networkMissing = !isDirect && ((form.exitChoice === 'new-proxy' && !form.proxyLine.trim())
    || (form.exitChoice === 'wireguard' && !form.pickedWg)
    || (form.exitChoice === 'ssh' && (!isSshExitFormValid(form.sshForm) || !sshExit)))
  if (!src.drawn || !resources || (!isDirect && browserPending) || networkMissing || directLimitReached || (form.place === 'server' && !src.server) || form.creating || form.creatingRef.current) return
  form.creatingRef.current = true
  form.setCreatingMode(start ? 'start' : 'stopped')
  setError('')
  form.setProxyError('')
  const submitSeq = form.sessionRef.current.seq
  const isStale = () => !form.sessionRef.current.open || form.sessionRef.current.seq !== submitSeq
  try {
    const created = await submitNewProfile({
      name: form.name.trim() || form.suggestedName,
      drawn: src.drawn, resources, exitChoice: isDirect ? 'system' : form.exitChoice,
      proxyLine: form.proxyLine, proxyProtocol: form.proxyProtocol, pickedWg: form.pickedWg, sshExit,
      place: form.place, server: src.server, runtimeMode, folder: form.folder,
      encrypted: isDirect ? false : encrypted,
      installBrowser: canInstallBrowser && form.browserEnabled,
      browserOs: form.browserOs, browserMatchDevice: form.browserMatchDevice,
      personaEnabled: isDirect ? false : form.personaEnabled, agentsEnabled: form.agentsEnabled,
      vaultEnabled: form.vaultEnabled, cpuKey: isDirect ? null : form.cpuKey,
      shouldAbort: isStale,
      onCommitStart: () => { if (!isStale()) form.setCommitting(true) },
    })
    if (isStale()) return
    refreshProfiles()
    const canStart = form.place === 'server' || (src.imageState !== 'missing' && src.imageState !== 'outdated')
    const shouldStart = start && canStart
    const view = postCreateView(created, shouldStart)
    onOpenChange(false)
    onCreated(created.id, { start: shouldStart, view, profile: created })
    if (shouldStart) launchCreatedProfile(created)
  } catch (e: unknown) {
    if (e instanceof SubmitCancelledError || isStale()) return
    const msg = e instanceof NetworkStepError ? e.message : errorMessage(e)
    if (isNetworkSubmitError(e)) {
      form.setProxyError(msg)
      if (e instanceof NetworkStepError && isExpiredKeyPick(e.original)) form.setSshForm(withoutKeyPick)
    } else if (e instanceof CoreError && e.code === 'directHostUser') {
      form.setServerError({ server: src.server, message: msg })
    } else {
      setError(msg)
    }
  } finally {
    if (!isStale()) {
      form.creatingRef.current = false; form.setCommitting(false); form.setCreatingMode(null)
    }
  }
}

export function useNewProfileActions(opts: NewProfileActionsOpts) {
  const { src, form, sizes, resources, encrypted, canInstallBrowser, runtimeMode } = opts
  const isDirectHost = form.place === 'server' && runtimeMode === 'direct_host'
  const browserPending = !isDirectHost && form.browserEnabled && src.imageState === null

  const selectPreset = (id: QuickPresetId) => {
    const preset = QUICK_PRESETS.find(p => p.id === id)
    const browserBlocked = !isDirectHost && src.imageState !== null && src.imageState !== 'ready'
    if (!preset || (id === 'private-browser' && browserBlocked)) return
    const browserAllowed = !browserBlocked
    form.setCustomResources(null)
    form.setAgentsEnabled(preset.agentsEnabled)
    form.setBrowserEnabled(browserAllowed ? preset.browserEnabled : false)
    form.setBrowserOs(preset.browserMatchDevice ? 'linux' : preset.browserOs)
    form.setBrowserMatchDevice(preset.browserMatchDevice)
    form.setPersonaEnabled(preset.personaEnabled)
    form.setVaultEnabled(preset.vaultEnabled)
    form.setActivePreset(id)
    form.setActiveTemplateId(null)
  }

  const selectTemplate = (tpl: ProfileTemplateView) => {
    if (!sizes) return
    form.applyDraft(draftFromTemplate(tpl, src.servers, src.proxies, sizes), null, tpl.id)
  }

  const deleteTemplate = (id: string) => {
    api.deleteTemplate(id).then(() => {
      src.setTemplates(prev => prev.filter(x => x.id !== id))
      if (form.activeTemplateId === id) form.setActiveTemplateId(null)
    }, (e: unknown) => showError(e))
  }

  const saveTemplate = async (templateName: string): Promise<string | null> => {
    if (!resources || browserPending) return t('Still loading device defaults.')
    try {
      const exit = exitToTemplate(isDirectHost ? 'system' : form.exitChoice)
      const browserOn = canInstallBrowser && form.browserEnabled
      const saved = await api.saveTemplate({
        name: templateName,
        serverId: form.place === 'server' ? src.server || null : null,
        encrypted: isDirectHost ? false : encrypted, exitKind: exit.exitKind, savedProxyId: exit.savedProxyId, resources,
        browserEnabled: browserOn, browserOs: browserOn && !form.browserMatchDevice ? form.browserOs : null,
        browserMatchDevice: browserOn && form.browserMatchDevice,
        personaEnabled: isDirectHost ? false : form.personaEnabled, agentsEnabled: form.agentsEnabled, vaultEnabled: form.vaultEnabled,
      })
      src.setTemplates(prev => [...prev, saved])
      form.setActiveTemplateId(saved.id)
      form.setActivePreset(null)
      return null
    } catch (e: unknown) {
      return errorMessage(e)
    }
  }

  const copyFromProfile = async (profileId: string) => {
    if (!sizes) return
    const copySeq = form.sessionRef.current.seq
    const isStale = () => !form.sessionRef.current.open || form.sessionRef.current.seq !== copySeq
    form.setCopyingProfile(true)
    try {
      const detail = await api.getProfile(profileId)
      if (isStale()) return
      const browser = detail.components.includes('browser')
        ? await api.browserSettings(profileId).catch(() => null)
        : null
      if (isStale()) return
      form.applyDraft(draftFromProfile(detail, browser, src.servers, src.proxies, sizes), null, null)
    } catch (e: unknown) {
      if (!isStale()) showError(e)
    } finally {
      if (!isStale()) form.setCopyingProfile(false)
    }
  }

  return {
    selectPreset, selectTemplate, deleteTemplate, saveTemplate, copyFromProfile,
    create: (start = true) => runCreateProfile(opts, browserPending, start),
  }
}
