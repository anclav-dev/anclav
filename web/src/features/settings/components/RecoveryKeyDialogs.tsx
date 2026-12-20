/* Backup & restore dialogs for `vault.enc`'s 256-bit master key in macOS Keychain:
   ShowRecoveryKeyDialog stays masked by default with Reveal + 30s ephemeral Copy;
   RestoreRecoveryKeyDialog verifies against vault.enc before writing to Keychain. */
import { useEffect, useRef, useState } from 'react'
import { CheckIcon, CopyIcon, EyeIcon, EyeOffIcon } from 'lucide-react'

import { api, errorMessage, type MasterKeyBackend } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { StatusLine } from '~/shared/ui/status-line'
import { Textarea } from '~/shared/ui/textarea'
import { showToast } from '~/shared/ui/toast'

const MASKED_KEY = 'ANCL-•••••-•••••-•••••-•••••-•••••-•••••-•••••-•••••-•••••-•••••-•••••'
const COPIED_RESET_MS = 2500

function useRecoveryKeyView(open: boolean) {
  const [key, setKey] = useState<string | null>(null)
  const [revealed, setRevealed] = useState(false)
  const [loading, setLoading] = useState(false)
  const [copying, setCopying] = useState(false)
  const [copied, setCopied] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const sessionRef = useRef(0)
  const revealGenRef = useRef(0)
  const copiedTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)

  const clearCopiedTimer = () => {
    if (copiedTimerRef.current !== null) {
      clearTimeout(copiedTimerRef.current)
      copiedTimerRef.current = null
    }
  }

  const resetState = () => {
    sessionRef.current += 1
    revealGenRef.current += 1
    clearCopiedTimer()
    setKey(null)
    setRevealed(false)
    setLoading(false)
    setCopying(false)
    setCopied(false)
    setError(null)
  }

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (!open) {
      setKey(null)
      setRevealed(false)
      setLoading(false)
      setCopying(false)
      setCopied(false)
      setError(null)
    }
  }

  useEffect(() => {
    if (!open) {
      sessionRef.current += 1
      revealGenRef.current += 1
      clearCopiedTimer()
    }
    return () => {
      sessionRef.current += 1
      revealGenRef.current += 1
      clearCopiedTimer()
    }
  }, [open])

  const toggleReveal = () => {
    if (revealed) { setRevealed(false); return }
    if (key) { setRevealed(true); return }
    const gen = ++revealGenRef.current
    setLoading(true)
    setError(null)
    api.exportVaultRecoveryKey().then(value => {
      if (gen !== revealGenRef.current) return
      setKey(value)
      setRevealed(true)
    }, (e: unknown) => {
      if (gen === revealGenRef.current) setError(errorMessage(e))
    }).finally(() => {
      if (gen === revealGenRef.current) setLoading(false)
    })
  }

  const copyKey = () => {
    if (copying) return
    const session = sessionRef.current
    setCopying(true)
    setError(null)
    api.copyVaultRecoveryKey().then(() => {
      if (session !== sessionRef.current) return
      setCopied(true)
      showToast(t('Copied (clears in 30s)'), 'success')
      clearCopiedTimer()
      copiedTimerRef.current = setTimeout(() => {
        copiedTimerRef.current = null
        if (session === sessionRef.current) setCopied(false)
      }, COPIED_RESET_MS)
    }, (e: unknown) => {
      if (session === sessionRef.current) setError(errorMessage(e))
    }).finally(() => {
      if (session === sessionRef.current) setCopying(false)
    })
  }

  return { key, revealed, loading, copying, copied, error, resetState, toggleReveal, copyKey }
}

export function ShowRecoveryKeyDialog({ open, onClose }: { open: boolean; onClose: () => void }) {
  const { key, revealed, loading, copying, copied, error, resetState, toggleReveal, copyKey } = useRecoveryKeyView(open)

  const resetAndClose = () => {
    resetState()
    onClose()
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) resetAndClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Recovery key')}</DialogTitle>
          <DialogDescription>
            {t('Store this key offline. Anyone with it and your Secret Store file can read your saved secrets.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <div
            data-slot="recovery-key-box"
            className="rounded-md border border-border/60 bg-field px-3 py-2.5 font-mono text-xs leading-relaxed break-all text-foreground select-all"
          >
            {revealed && key ? key : MASKED_KEY}
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <Button size="sm" variant="outline" disabled={loading} onClick={toggleReveal}>
              {loading ? <Spinner /> : revealed ? <EyeOffIcon aria-hidden /> : <EyeIcon aria-hidden />}
              {revealed ? t('Hide') : t('Reveal')}
            </Button>
            <Button size="sm" variant="outline" disabled={copying} onClick={copyKey}>
              {copying ? <Spinner /> : copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
              {copied ? t('Copied') : t('Copy')}
            </Button>
          </div>
          {error ? <StatusLine tone="bad" headline={error} /> : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

export function RestoreRecoveryKeyDialog({ open, masterKeyBackend, onClose, onRestored }: {
  open: boolean
  masterKeyBackend?: MasterKeyBackend
  onClose: () => void
  onRestored: () => void
}) {
  const [input, setInput] = useState('')
  const [saving, setSaving] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [wasOpen, setWasOpen] = useState(open)
  const useLocalWording = desktopPlatform() !== 'mac' || masterKeyBackend === 'keyfile' || masterKeyBackend === 'dpapi'

  if (open !== wasOpen) {
    setWasOpen(open)
    if (!open) {
      setInput('')
      setSaving(false)
      setError(null)
    }
  }

  const resetAndClose = () => {
    if (saving) return
    setInput('')
    setError(null)
    onClose()
  }

  const submit = () => {
    const trimmed = input.trim()
    if (!trimmed || saving) return
    setSaving(true)
    setError(null)
    api.restoreVaultRecoveryKey(trimmed).then(() => {
      setInput('')
      setError(null)
      showToast(
        useLocalWording
          ? t('Recovery key verified and saved to the local Secret Store')
          : t('Recovery key verified and saved to macOS Keychain'),
        'success',
      )
      onRestored()
    }, (e: unknown) => setError(errorMessage(e))).finally(() => setSaving(false))
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) resetAndClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Restore from recovery key')}</DialogTitle>
          <DialogDescription>
            {useLocalWording
              ? t('Paste your saved recovery key to unlock the local Secret Store on this computer.')
              : t('Paste your saved recovery key to unlock the Secret Store in macOS Keychain on this computer.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <SettingsField
            label={t('Recovery key')}
            hint={useLocalWording
              ? t('Verified against the Secret Store before updating the saved master key.')
              : t('Verified against the Secret Store before macOS Keychain is updated.')}
          >
            <Textarea
              rows={2}
              className="bg-field font-mono text-xs"
              spellCheck={false}
              autoComplete="off"
              autoCorrect="off"
              autoCapitalize="off"
              placeholder="ANCL-XXXXX-XXXXX-…"
              value={input}
              disabled={saving}
              onChange={e => { setInput(e.currentTarget.value); if (error) setError(null) }}
            />
          </SettingsField>
          {error ? <StatusLine tone="bad" headline={error} /> : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={saving} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={saving || !input.trim()} onClick={submit}>
            {saving ? <Spinner /> : null}
            {t('Restore key')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
