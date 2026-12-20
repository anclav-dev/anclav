/* Live JSON preview dialog for privacy-first opt-in telemetry. Shared by both
   the first-run `TelemetryPrompt` (app shell) and `TelemetryRow` (Settings). */
import { useEffect, useMemo, useRef, useState } from 'react'
import { BarChart3Icon, CheckIcon, CopyIcon, RotateCwIcon } from 'lucide-react'

import type { TelemetryView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useHighlight } from '~/shared/lib/use-highlight'

import { Badge } from './badge'
import { Button } from './button'
import { CodeLines } from './code-lines'
import { clipboard } from './context-menu'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from './dialog'
import { showError } from './error-toast'
import { Spinner } from './spinner'
import { VisibleText } from './visible-text'

function formatPreviewJson(raw: string): string {
  try {
    return JSON.stringify(JSON.parse(raw), null, 2)
  } catch {
    return raw
  }
}

export function TelemetryPreviewDialog({
  open,
  view,
  resetting = false,
  onResetId,
  onClose,
}: {
  open: boolean
  view: TelemetryView | null
  resetting?: boolean
  onResetId?: () => void
  onClose: () => void
}) {
  const [copied, setCopied] = useState(false)
  const copyTimerRef = useRef<ReturnType<typeof setTimeout> | null>(null)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      if (copyTimerRef.current !== null) clearTimeout(copyTimerRef.current)
    }
  }, [])

  const rawJson = view?.previewJson ?? '{}'
  const formatted = useMemo(() => formatPreviewJson(rawJson), [rawJson])
  const lines = useMemo(() => formatted.split('\n'), [formatted])
  const painted = useHighlight(formatted, open ? 'json' : null)

  const copyJson = () => {
    if (!view) return
    clipboard.write(formatted).then(
      () => {
        if (!mountedRef.current) return
        setCopied(true)
        if (copyTimerRef.current !== null) clearTimeout(copyTimerRef.current)
        copyTimerRef.current = setTimeout(() => {
          if (mountedRef.current) setCopied(false)
        }, 2000)
      },
      (e: unknown) => showError(e),
    )
  }

  const canResetId = Boolean(view && view.enabled && !view.envDisabled && onResetId)

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) onClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <BarChart3Icon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
            <span>{t('Anonymous telemetry payload')}</span>
          </DialogTitle>
          <DialogDescription>
            {t('Strictly opt-in and sent at most once per day. Never includes IP addresses, file paths, profile names, keys, or prompts.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel className="flex flex-col gap-3">
          {view ? (
            <div className="flex flex-wrap items-center gap-2">
              <span className="text-2xs font-medium text-muted-foreground">{t('Endpoint')}</span>
              <Badge variant="outline" size="sm" className="max-w-full font-mono">
                <span className="truncate"><VisibleText text={view.endpoint} /></span>
              </Badge>
            </div>
          ) : null}
          <div
            data-slot="telemetry-json-preview"
            className="max-h-72 overflow-auto rounded-md border border-border/60"
          >
            <CodeLines lines={lines} painted={painted} wrap />
          </div>
        </DialogPanel>
        <DialogFooter>
          {canResetId ? (
            <Button size="sm" variant="outline" disabled={resetting} onClick={onResetId}>
              {resetting ? <Spinner size="xs" /> : <RotateCwIcon aria-hidden />}
              {t('Reset anonymous ID')}
            </Button>
          ) : null}
          <Button size="sm" variant="outline" disabled={!view} onClick={copyJson}>
            {copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
            {copied ? t('Copied') : t('Copy JSON')}
          </Button>
          <DialogClose render={<Button size="sm" variant="ghost" />}>{t('Close')}</DialogClose>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
