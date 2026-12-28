/* Settings → Profiles: the guest image every
   machine boots (or an import when there is none), and ssh entries that let
   agent apps reach the machines. Each change is saved at once in the data
   directory. */
import { useCallback, useEffect, useState } from 'react'
import {
  ArchiveIcon, CalendarClockIcon, FileCogIcon, FolderCogIcon, HardDriveDownloadIcon, MicrochipIcon, PackageIcon,
  PowerOffIcon, TerminalIcon, Trash2Icon,
} from 'lucide-react'

import { api, type AppSettings, type LocalImage } from '~/shared/api'
import { isWindowsDesktop } from '~/shared/win-bridge'
import { num, t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { SettingsFooter, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { showToast } from '~/shared/ui/toast'
import { showError } from '~/shared/ui/error-toast'

import { ImageUpdateRow, useImageDownload } from '~/features/image'
import { Mono } from './AppSections'
import { BrowserUpdateRow } from './BrowserUpdateRow'
import { TemporaryPlaceNote } from './TemporaryPlaceNote'
import { MIB, sizeText } from '~/shared/format'

const failed = (e: unknown) => showError(e)

export function ImageSettings({ value, currentBrowserVersion, old, onChange }: {
  value: AppSettings['image']
  currentBrowserVersion?: string
  old: AppSettings['oldImages']
  onChange: (s: AppSettings) => void
}) {
  const [importing, setImporting] = useState(false)
  const [localImage, setLocalImage] = useState<LocalImage | null>(null)
  const reload = useCallback(() => { api.appSettings().then(onChange, failed) }, [onChange])
  // One shared download state for both rows so events and completion toasts fire once.
  const imageDownload = useImageDownload(false, reload)
  const needsImage = !value || value.outdated
  useEffect(() => {
    if (!needsImage) return
    let cancelled = false
    api.findLocalImage().then(found => { if (!cancelled) setLocalImage(found) }, () => {})
    return () => { cancelled = true }
  }, [needsImage])
  const installLocal = () => {
    if (!localImage) return
    setImporting(true)
    api.importImageFrom(localImage.path)
      .then(next => { onChange(next); showToast(t('VM runtime imported'), 'success') }, failed)
      .finally(() => setImporting(false))
  }
  const importImage = () => {
    setImporting(true)
    api.importImage()
      .then(next => { if (next) { onChange(next); showToast(t('VM runtime imported'), 'success') } }, failed)
      .finally(() => setImporting(false))
  }
  return (
    <SettingsSection title={t('VM runtime')} icon={<HardDriveDownloadIcon aria-hidden />}>
      {value ? (
        <>
          <SettingsRow title={t('Runtime')} icon={<PackageIcon />}
            description={value.outdated
              ? <span className="text-warning-foreground">{t('Built for another version of anclav: machines do not start from it. Import the new one.')}</span>
              : t('Every machine boots this VM runtime; its disk keeps what you install.')}
            control={<Mono>{value.id}</Mono>} />
          <SettingsRow title={t('Kernel')} icon={<MicrochipIcon />} control={<Mono>{value.kernel}</Mono>} />
          <SettingsRow title={t('Built')} icon={<CalendarClockIcon />}
            control={<Mono>{`${value.built} · ${sizeText(value.sizeMib * MIB)}`}</Mono>} />
          <OldImageRows value={old} onChange={onChange} />
        </>
      ) : (
        <SettingsRow title={t('No VM runtime yet')} icon={<PackageIcon />}
          description={t('Machines need one to start: import the folder of a built VM runtime.')} />
      )}
      <ImageUpdateRow
        onInstalled={reload}
        download={imageDownload}
        hasImage={!needsImage}
        localImage={localImage}
        installingLocal={importing}
        onInstallLocal={installLocal}
      />
      <BrowserUpdateRow
        currentVersion={currentBrowserVersion ?? value?.browserVersion}
        browserInstalledInImage={Boolean(value?.hasBrowser)}
        onImageInstalled={reload}
        imageDownload={imageDownload}
      />
      <SettingsFooter>
        <Button size="xs" variant={value && !value.outdated ? 'ghost' : 'outline'} className="ms-auto"
          disabled={importing} onClick={importImage}>
          {importing ? <Spinner /> : null}
          {t('Import…')}
        </Button>
      </SettingsFooter>
    </SettingsSection>
  )
}

/** Images kept from before that nothing needs: removed after each import
 *  while the switch is on, or now on the person's ask, with what that freed. */
function OldImageRows({ value, onChange }: { value: AppSettings['oldImages']; onChange: (s: AppSettings) => void }) {
  const [busy, setBusy] = useState(false)
  const [freed, setFreed] = useState<number | null>(null)
  const toggle = (on: boolean) => {
    setBusy(true)
    api.setRemoveOldImages(on).then(onChange, failed).finally(() => setBusy(false))
  }
  const remove = () => {
    setBusy(true)
    api.removeOldImages()
      .then(done => { setFreed(done.bytes); onChange(done.settings) }, failed)
      .finally(() => setBusy(false))
  }
  const state = value.count > 0
    ? `${num(value.count)} · ${sizeText(value.bytes)}`
    : freed !== null ? t('Freed {size}', { size: sizeText(freed) }) : t('None')
  return (
    <>
      <SettingsRow title={t('Delete old images automatically')} icon={<Trash2Icon />}
        description={t('After an import, images no machine and no profile needs are deleted.')}
        control={<Switch aria-label={t('Delete old images automatically')} checked={value.removeOnImport} disabled={busy}
          onCheckedChange={v => toggle(Boolean(v))} />} />
      <SettingsRow title={t('Old images')} icon={<ArchiveIcon />} description={state}
        control={value.count > 0 ? (
          <Button size="xs" variant="outline" disabled={busy} onClick={remove}>
            {busy ? <Spinner /> : null}
            {t('Delete old images')}
          </Button>
        ) : null} />
    </>
  )
}

export function SshSettings({ value, onChange }: { value: AppSettings['ssh']; onChange: (s: AppSettings) => void }) {
  const [busy, setBusy] = useState(false)
  const toggle = (on: boolean) => {
    setBusy(true)
    api.setSshConfig(on).then(onChange, failed).finally(() => setBusy(false))
  }
  const toggleNoAutostart = (on: boolean) => {
    setBusy(true)
    const work = isWindowsDesktop()
      ? api.setSshNoAutostart(on).then(() => api.appSettings())
      : api.setSshNoAutostart(on)
    work.then(onChange, failed).finally(() => setBusy(false))
  }
  return (
    <SettingsSection title={t('SSH for agent apps')} icon={<TerminalIcon aria-hidden />}>
      <SettingsRow title={t('Add Host entries')} icon={<FileCogIcon />}
        description={t('Adds anclav-<id> SSH hosts for Orca, T3 Code, OpenCode, and herdr. Stopped local machines wake automatically on connect.')}
        control={<Switch aria-label={t('Add Host entries')} checked={value.writeConfig} disabled={busy}
          onCheckedChange={v => toggle(Boolean(v))} />}>
        <TemporaryPlaceNote ssh={value} />
        {value.writeConfig ? (
          <div className="ps-6 pt-1 pb-2">
            <CommandBlock command={value.includeLine} />
          </div>
        ) : null}
      </SettingsRow>
      <SettingsRow title={t("Don't start the VM on SSH connection")} icon={<PowerOffIcon />}
        description={t('Keep stopped local machines off when an editor or SSH client reconnects.')}
        control={<Switch aria-label={t("Don't start the VM on SSH connection")} checked={Boolean(value.noAutostart)} disabled={busy}
          onCheckedChange={v => toggleNoAutostart(Boolean(v))} />} />
      <SettingsRow title={t('ssh config')} icon={<FolderCogIcon />} control={<Mono>{value.configPath}</Mono>} />
    </SettingsSection>
  )
}
