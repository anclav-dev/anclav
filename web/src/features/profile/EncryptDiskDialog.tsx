/* Confirmation dialog for in-place AES-256 encryption of an existing stopped
   local profile's disk. Engages `beginWork` while migrating so power actions
   wait cleanly, updates the profile detail on success, and leaves the existing
   disk untouched if interrupted or declined. */
import { useEffect, useState } from 'react'
import { LockIcon } from 'lucide-react'

import { api, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { beginWork } from '~/shared/machine-work'
import { bytesWord } from '~/shared/profile-words'
import { refreshProfiles } from '~/shared/profiles-store'
import { stopMachineAndWait } from '~/shared/stop-and-wait'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

export function EncryptDiskDialog({ profile, open, onClose, onEncrypted }: {
  profile: ProfileDetail
  open: boolean
  onClose: () => void
  onEncrypted: (updated: ProfileDetail) => void
}) {
  const [encrypting, setEncrypting] = useState(false)
  const [disk, setDisk] = useState<{ id: string; bytes: number | null } | null>(null)

  useEffect(() => {
    if (!open) return
    let live = true
    api.diskUse(profile.id).then(
      bytes => { if (live) setDisk({ id: profile.id, bytes }) },
      () => { /* optional disk size readout */ },
    )
    return () => { live = false }
  }, [open, profile.id])

  const usedBytes = disk?.id === profile.id ? disk.bytes : null

  const running = profile.state === 'running'

  const encrypt = async () => {
    if (encrypting) return
    setEncrypting(true)
    const endWork = beginWork(profile.id)
    try {
      if (running) await stopMachineAndWait(profile.id)
      const updated = await api.encryptProfile(profile.id)
      onEncrypted(updated)
      refreshProfiles()
      onClose()
      if (updated.cleanupWarnings && updated.cleanupWarnings.length > 0) {
        showToast(
          t('Environment encrypted, but some unencrypted leftovers could not be removed. Check the profile folder.'),
          'error',
        )
      } else {
        showToast(t('Environment encrypted'), 'success')
      }
    } catch (e: unknown) {
      showError(e)
    } finally {
      endWork()
      setEncrypting(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next && !encrypting) onClose() }}>
      <DialogPopup className="max-w-dialog-sm" showCloseButton={!encrypting}>
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <LockIcon className="size-4 text-muted-foreground" aria-hidden />
            {t('Encrypt environment')}
          </DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <ul className="list-disc space-y-2 pl-4 text-sm text-muted-foreground">
            <li>
              <VisibleText
                text={t(
                  'All files, apps, and browser data in «{name}» are preserved inside an AES-256 encrypted container on this computer.',
                  { name: profile.name },
                )}
              />
            </li>
            <li>
              {t('The encryption key is stored automatically in anclav’s vault — no extra password to remember.')}
            </li>
            <li>
              {t('One-way conversion; if interrupted, your existing disk stays untouched.')}
            </li>
            <li>
              {t('Any existing unencrypted snapshots for this profile will be removed after encryption completes.')}
            </li>
          </ul>
          {usedBytes !== null && usedBytes > 0 ? (
            <p className="text-xs text-muted-foreground tabular-nums">
              {t('Currently using {size} on disk.', { size: bytesWord(usedBytes) })}
            </p>
          ) : null}
        </DialogPanel>
        <DialogFooter>
          <Button variant="ghost" disabled={encrypting} onClick={onClose}>{t('Cancel')}</Button>
          <Button disabled={encrypting} onClick={() => void encrypt()}>
            {encrypting ? <Spinner /> : null}
            {encrypting ? t('Encrypting…') : running ? t('Stop & encrypt') : t('Encrypt environment')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
