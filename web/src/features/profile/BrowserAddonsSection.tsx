/* Browser extensions (ADR 0013): bundled uBlock Origin switch (off by default
   to avoid breaking OAuth sign-ins or site scripts), installed extensions
   list with enable switches and removal, and an «+ Add extension» dialog
   accepting a Firefox Add-ons URL/slug or a local `.xpi` file with a host-side
   permission preview before anything is sent to the guest. */
import { useEffect, useRef, useState } from 'react'
import { FolderOpenIcon, PlusIcon, PuzzleIcon, ShieldBanIcon, Trash2Icon } from 'lucide-react'

import {
  api, CoreError, type AddonPreview, type BrowserAddon, type BrowserChange, type BrowserSettingsView,
} from '~/shared/api'
import { t } from '~/shared/i18n'
import { visibleText } from '~/shared/lib/hidden-chars'
import { INLINE_PAGE_SIZE, clampPage, pageCount, slicePage } from '~/shared/lib/pagination'

import { startMachineWithCheck } from '~/shared/start-resources'
import { Button, IconButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { Input } from '~/shared/ui/input'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsField, SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'
import { Switch } from '~/shared/ui/switch'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { sizeText } from '~/shared/format'

function isBrowserOpenError(error: unknown): boolean {
  return error instanceof CoreError && error.code === 'browserOpen'
}

function useLiveBrowserOpen(id: string, initial: boolean): boolean {
  const [live, setLive] = useState({ id, base: initial, running: initial })
  if (live.id !== id || live.base !== initial) {
    setLive({ id, base: initial, running: initial })
  }
  useEffect(() => api.onBrowserState(s => {
    if (s.id === id) setLive(prev => ({ ...prev, running: s.run !== null }))
  }), [id])
  return live.running
}

export function BrowserAddonsSection({ id, view, save, onView }: {
  id: string
  view: BrowserSettingsView
  save: (c: BrowserChange) => void
  onView: (v: BrowserSettingsView) => void
}) {
  const [adding, setAdding] = useState(false)
  const [busyId, setBusyId] = useState<string | null>(null)
  const [starting, setStarting] = useState(false)
  const [removing, setRemoving] = useState<{ addon: BrowserAddon; closeBrowser: boolean } | null>(null)
  const [prevId, setPrevId] = useState(id)
  const [page, setPage] = useState(1)
  if (prevId !== id) {
    setPrevId(id)
    setPage(1)
  }
  const browserOpen = useLiveBrowserOpen(id, view.browserRunning)
  const { addons, ublock_enabled: ublock } = view.settings
  const sliced = slicePage(addons, page, INLINE_PAGE_SIZE)
  if (page !== sliced.page) {
    setPage(sliced.page)
  }
  const startMachine = () => {
    setStarting(true)
    startMachineWithCheck(id).catch(showError).finally(() => setStarting(false))
  }
  const toggleAddon = (addon: BrowserAddon, on: boolean) => {
    setBusyId(addon.id)
    api.setBrowserAddonEnabled(id, addon.id, on)
      .then(onView, (e: unknown) => showError(e))
      .finally(() => setBusyId(null))
  }
  const removeAddon = (addon: BrowserAddon, closeBrowser: boolean) => {
    setBusyId(addon.id)
    api.removeBrowserAddon(id, addon.id, closeBrowser)
      .then(v => { onView(v); showToast(t('Extension removed')) }, (e: unknown) => {
        if (!closeBrowser && isBrowserOpenError(e)) {
          setRemoving({ addon, closeBrowser: true })
          return
        }
        showError(e)
      })
      .finally(() => setBusyId(null))
  }
  return (
    <SettingsSection title={t('Extensions')} icon={<PuzzleIcon aria-hidden />}
      headerAction={
        <div className="flex items-center gap-1.5">
          {!view.machineRunning ? (
            <StartButton size="xs" variant="outline" busy={starting} disabled={starting} onClick={startMachine}>
              {t('Start machine')}
            </StartButton>
          ) : null}
          <Button size="xs" variant="outline" disabled={addons.length >= 20} onClick={() => setAdding(true)}>
            <PlusIcon aria-hidden />
            {t('Add extension')}
          </Button>
        </div>
      }>
      <SettingsRow title="uBlock Origin" icon={<ShieldBanIcon />}
        description={t('Bundled ad blocker; off by default to avoid breaking OAuth sign-ins or site scripts.')}
        control={<Switch aria-label="uBlock Origin" checked={ublock}
          onCheckedChange={v => save({ setting: 'ublock', value: v })} />} />
      {addons.length > 0 ? (
        <>
          <PaginatedBody divided active={sliced.totalPages > 1} isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
            page={sliced.page} resetKey={id}>
            {sliced.items.map(addon => (
              <SettingsRow key={addon.id} title={<VisibleText text={addon.name} />} icon={<PuzzleIcon />}
                description={<VisibleText text={t('Version {version}', { version: addon.version })} />}
                control={<>
                  <Switch aria-label={visibleText(addon.name)} checked={addon.enabled} disabled={busyId === addon.id}
                    onCheckedChange={v => toggleAddon(addon, v)} />
                  <IconButton size="icon-xs" variant="ghost" label={t('Remove {name}', { name: visibleText(addon.name) })}
                    disabled={!view.machineRunning || busyId === addon.id}
                    onClick={() => setRemoving({ addon, closeBrowser: browserOpen })}>
                    <Trash2Icon />
                  </IconButton>
                </>} />
            ))}
          </PaginatedBody>
          <PaginationBar page={sliced.page} totalPages={sliced.totalPages} from={sliced.from} to={sliced.to}
            total={addons.length} label={t('Extension pages')}
            onPage={next => setPage(clampPage(next, sliced.totalPages))} />
        </>
      ) : null}
      {!view.machineRunning && addons.length > 0 ? (
        <SettingsNote>
          <span className="text-xs text-muted-foreground">
            {t('Start the machine to install or remove extensions.')}
          </span>
        </SettingsNote>
      ) : null}
      <AddExtensionDialog id={id} open={adding} running={view.machineRunning} browserOpen={browserOpen}
        starting={starting} onStartMachine={startMachine} onClose={() => setAdding(false)}
        onInstalled={next => {
          onView(next)
          if (next.settings.addons.length > addons.length) {
            setPage(pageCount(next.settings.addons.length, INLINE_PAGE_SIZE))
          }
        }} />
      <ConfirmDialog open={removing !== null} destructive
        title={<VisibleText text={t('Remove {name}?', { name: removing?.addon.name ?? '' })} />}
        action={removing?.closeBrowser ? t('Close browser & remove') : t('Remove')}
        onClose={() => setRemoving(null)}
        onConfirm={() => {
          if (removing) removeAddon(removing.addon, removing.closeBrowser)
          setRemoving(null)
        }}>
        {removing?.closeBrowser
          ? t('The browser will close briefly while removing this extension.')
          : t('The browser must be closed while removing an extension.')}
      </ConfirmDialog>
    </SettingsSection>
  )
}

function AddExtensionDialog({ id, open, running, browserOpen, starting, onStartMachine, onClose, onInstalled }: {
  id: string
  open: boolean
  running: boolean
  browserOpen: boolean
  starting: boolean
  onStartMachine: () => void
  onClose: () => void
  onInstalled: (v: BrowserSettingsView) => void
}) {
  const [source, setSource] = useState('')
  const [fetching, setFetching] = useState(false)
  const [installing, setInstalling] = useState(false)
  const [preview, setPreview] = useState<AddonPreview | null>(null)
  const [failure, setFailure] = useState<unknown>(null)

  const genRef = useRef(0)
  const needsBrowserClose = browserOpen || isBrowserOpenError(failure)

  const close = () => {
    genRef.current += 1
    setFetching(false)
    setInstalling(false)
    setSource('')
    setPreview(null)
    setFailure(null)
    onClose()
  }
  const fetchAmo = () => {
    if (fetching || !source.trim()) return
    const gen = ++genRef.current
    setFetching(true)
    setFailure(null)
    api.fetchBrowserAddon(source.trim())
      .then(p => { if (genRef.current === gen) setPreview(p) }, e => { if (genRef.current === gen) setFailure(e) })
      .finally(() => { if (genRef.current === gen) setFetching(false) })
  }
  const pickFile = () => {
    if (fetching) return
    const gen = ++genRef.current
    setFetching(true)
    setFailure(null)
    api.pickBrowserAddon(t('Choose a Firefox extension (.xpi)'))
      .then(p => { if (genRef.current === gen && p) setPreview(p) }, e => { if (genRef.current === gen) setFailure(e) })
      .finally(() => { if (genRef.current === gen) setFetching(false) })
  }
  const install = (closeBrowserIfOpen: boolean) => {
    if (!preview || installing) return
    const gen = ++genRef.current
    setInstalling(true)
    setFailure(null)
    api.installBrowserAddon(id, preview.token, closeBrowserIfOpen)
      .then(v => {
        if (genRef.current !== gen) return
        onInstalled(v); showToast(t('Extension installed')); close()
      }, e => { if (genRef.current === gen) setFailure(e) })
      .finally(() => { if (genRef.current === gen) setInstalling(false) })
  }
  return (
    <Dialog open={open} onOpenChange={o => { if (!o) close() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-md">
        <DialogHeader>
          <DialogTitle>{t('Add extension')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          {preview ? (
            <AddonPreviewBody preview={preview} running={running} browserOpen={needsBrowserClose}
              starting={starting} onStartMachine={onStartMachine}
              onBack={() => { setPreview(null); setFailure(null) }} />
          ) : (
            <div className="space-y-4">
              <SettingsField label={t('Firefox Add-ons URL or slug')}
                hint={t('Paste an addons.mozilla.org link or add-on slug, or choose a local .xpi file.')}>
                <div className="flex gap-2">
                  <Input font="mono" autoFocus placeholder="https://addons.mozilla.org/firefox/addon/…"
                    value={source} onChange={e => setSource(e.currentTarget.value)}
                    onKeyDown={e => { if (e.key === 'Enter') fetchAmo() }} />
                  <Button variant="outline" disabled={fetching || !source.trim()} onClick={fetchAmo}>
                    {fetching ? <Spinner /> : null}
                    {t('Fetch')}
                  </Button>
                </div>
              </SettingsField>
              <div className="flex items-start gap-2 text-xs text-muted-foreground">
                <Dot tone="attention" className="mt-1 shrink-0" aria-hidden />
                <span>
                  {t('Firefox Add-ons downloads go directly from this computer, not through the profile’s exit. Install from a local .xpi file otherwise.')}
                </span>
              </div>
              <div className="flex items-center gap-2">
                <Button variant="outline" disabled={fetching} onClick={pickFile}>
                  <FolderOpenIcon aria-hidden />
                  {t('Choose .xpi file…')}
                </Button>
              </div>
            </div>
          )}
          {failure ? <FailureNote error={failure} /> : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          {preview ? (
            <Button disabled={!running || installing} onClick={() => install(needsBrowserClose)}>
              {installing ? <Spinner /> : null}
              {needsBrowserClose ? t('Close browser & install') : t('Install')}
            </Button>
          ) : null}
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function AddonPreviewBody({ preview, running, browserOpen, starting, onStartMachine, onBack }: {
  preview: AddonPreview
  running: boolean
  browserOpen: boolean
  starting: boolean
  onStartMachine: () => void
  onBack: () => void
}) {
  return (
    <div className="space-y-3 text-sm">
      <div className="flex items-baseline justify-between gap-2">
        <span className="font-medium text-foreground"><VisibleText text={preview.name} /></span>
        <span className="text-xs text-muted-foreground tabular-nums">
          <VisibleText text={t('Version {version}', { version: preview.version })} /> · {sizeText(preview.size)}
        </span>
      </div>
      <div className="flex items-start gap-2 text-xs text-warning-foreground">
        <Dot tone="attention" className="mt-1 shrink-0" aria-hidden />
        <span>{t('Sites may detect installed extensions and tell this profile apart.')}</span>
      </div>
      {preview.permissions.length > 0 ? (
        <div className="space-y-1">
          <p className="text-xs font-medium text-muted-foreground">{t('Permissions')}</p>
          <p className="font-mono text-xs text-foreground"><VisibleText text={preview.permissions.join(', ')} /></p>
        </div>
      ) : null}
      {preview.hostPermissions.length > 0 ? (
        <div className="space-y-1">
          <p className="text-xs font-medium text-muted-foreground">{t('Site access')}</p>
          <p className="font-mono text-xs text-foreground"><VisibleText text={preview.hostPermissions.join(', ')} /></p>
        </div>
      ) : null}
      {!running ? (
        <div className="flex flex-wrap items-center justify-between gap-2 text-xs text-muted-foreground">
          <span>{t('Start the machine first to install an extension.')}</span>
          <StartButton size="xs" variant="outline" busy={starting} disabled={starting} onClick={onStartMachine}>
            {t('Start machine')}
          </StartButton>
        </div>
      ) : (
        <p className="text-xs text-muted-foreground">
          {browserOpen
            ? t('The browser will close briefly while installing this extension.')
            : t('The browser must be closed while installing.')}
        </p>
      )}
      <Button size="xs" variant="ghost" onClick={onBack}>{t('Choose another')}</Button>
    </div>
  )
}
