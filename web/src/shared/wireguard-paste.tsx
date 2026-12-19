/* Shared «Paste .conf» action for WireGuard exits, entry hops, and server routes.
   Reads clipboard text first; if it looks like a WireGuard config (`[Interface]`
   and `[Peer]`), applies it in 1 click without touching disk. Otherwise opens a
   compact paste dialog so the user can paste and apply manually. */
import { useEffect, useRef, useState } from 'react'
import { ClipboardPasteIcon } from 'lucide-react'

import { api, errorMessage } from './api'
import { t } from './i18n'
import { Button } from './ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from './ui/dialog'
import { Spinner } from './ui/spinner'
import { Textarea } from './ui/textarea'

/** Lightweight client-side pre-check so non-WireGuard clipboard text opens the paste box cleanly. */
function looksLikeWireGuardConf(raw: string): boolean {
  const trimmed = raw.trim()
  if (!trimmed) return false
  return /\[interface\]/i.test(trimmed) && /\[peer\]/i.test(trimmed)
}

async function readClipboardConf(): Promise<string> {
  try {
    const text = await api.clipboardText()
    if (text.trim()) return text
  } catch {
    // Fall back to browser clipboard API if host clipboard command unavailable.
  }
  try {
    if (typeof navigator !== 'undefined' && navigator.clipboard?.readText) {
      return await navigator.clipboard.readText()
    }
  } catch {
    // Clipboard read may be denied outside a gesture; fall back to dialog.
  }
  return ''
}

export function PasteWireGuardButton({ disabled = false, onApply }: {
  disabled?: boolean
  /** Return `false` when the user cancelled a follow-up confirmation (keep draft & dialog intact). */
  onApply: (text: string) => Promise<boolean | void>
}) {
  const [open, setOpen] = useState(false)
  const [draft, setDraft] = useState('')
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState('')
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const submit = async (text: string, fromDialog: boolean) => {
    const trimmed = text.trim()
    if (!trimmed) return
    if (!looksLikeWireGuardConf(trimmed)) {
      setError(t('Paste a WireGuard .conf with [Interface] and [Peer] sections.'))
      if (!fromDialog) { setDraft(trimmed); setOpen(true) }
      return
    }
    setBusy(true)
    setError('')
    try {
      const applied = await onApply(trimmed)
      if (!mountedRef.current || applied === false) return
      setDraft('')
      setOpen(false)
    } catch (e: unknown) {
      if (!mountedRef.current) return
      setError(errorMessage(e))
      if (!fromDialog) { setDraft(trimmed); setOpen(true) }
    } finally {
      if (mountedRef.current) setBusy(false)
    }
  }

  const handleClick = async () => {
    if (disabled || busy) return
    setBusy(true)
    const clip = await readClipboardConf()
    if (!mountedRef.current) return
    if (clip.trim() && looksLikeWireGuardConf(clip)) {
      await submit(clip, false)
      return
    }
    setBusy(false); setDraft(''); setError(''); setOpen(true)
  }

  return (
    <>
      <Button type="button" size="xs" variant="outline" disabled={disabled || busy} onClick={() => { void handleClick() }}>
        {busy ? <Spinner size="xs" /> : <ClipboardPasteIcon aria-hidden />}
        {t('Paste .conf')}
      </Button>
      <Dialog open={open} onOpenChange={next => {
        if (busy) return
        setOpen(next)
        if (!next) { setDraft(''); setError('') }
      }}>
        <DialogPopup className="max-w-dialog-md">
          <DialogHeader>
            <DialogTitle>{t('Paste WireGuard .conf')}</DialogTitle>
            <DialogDescription>
              {t('Parsed in memory and saved directly in anclav’s secret store — never written to disk.')}
            </DialogDescription>
          </DialogHeader>
          <DialogPanel>
            <div className="flex flex-col gap-2">
              <Textarea rows={8} autoFocus spellCheck={false} autoComplete="off"
                aria-label={t('WireGuard configuration text')}
                aria-invalid={error ? true : undefined}
                placeholder={'[Interface]\nPrivateKey = …\nAddress = …\n\n[Peer]\nPublicKey = …\nEndpoint = …'}
                value={draft}
                onChange={e => { setDraft(e.currentTarget.value); if (error) setError('') }}
              />
              {error ? <p role="alert" className="text-xs text-destructive-foreground">{error}</p> : null}
            </div>
          </DialogPanel>
          <DialogFooter>
            <DialogClose render={<Button variant="ghost" disabled={busy} />}>{t('Cancel')}</DialogClose>
            <Button disabled={busy || !draft.trim()} onClick={() => { void submit(draft, true) }}>
              {busy ? <Spinner size="xs" /> : null}
              {t('Apply')}
            </Button>
          </DialogFooter>
        </DialogPopup>
      </Dialog>
    </>
  )
}
