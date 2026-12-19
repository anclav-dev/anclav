/* 1-click redacted error report review dialog opened lazily from `FailureNote`.
   Calls `api.buildErrorReport` only while open, shows the exact redacted JSON
   before sending, and reports offline/network failures inline without closing. */
import { useCallback, useEffect, useRef, useState } from 'react'
import { BugIcon, CheckIcon, CopyIcon, SendIcon } from 'lucide-react'

import { api, errorMessage, type ErrorReportPreview } from '~/shared/api'
import { t } from '~/shared/i18n'

import { Badge } from './badge'
import { Button } from './button'
import { clipboard } from './context-menu'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from './dialog'
import { showError } from './error-toast'
import { Skeleton } from './skeleton'
import { Spinner } from './spinner'
import { showToast } from './toast'
import { VisibleText } from './visible-text'

function useErrorReportPreview(open: boolean, code: string | null, message: string, detail: string | null) {
  const [seq, setSeq] = useState(0)
  const [settled, setSettled] = useState<{
    key: string
    preview: ErrorReportPreview | null
    error: string | null
  } | null>(null)
  const key = `${seq}:${code ?? ''}:${message}:${detail ?? ''}`

  useEffect(() => {
    if (!open) return
    let active = true
    api.buildErrorReport(code, message, detail).then(
      preview => { if (active) setSettled({ key, preview, error: null }) },
      (e: unknown) => { if (active) setSettled({ key, preview: null, error: errorMessage(e) }) },
    )
    return () => { active = false }
  }, [open, key, code, message, detail])

  const retry = useCallback(() => setSeq(n => n + 1), [])
  const current = settled?.key === key ? settled : null
  return {
    loading: open && current === null,
    preview: current?.preview ?? null,
    buildError: current?.error ?? null,
    retry,
  }
}

function ErrorReportBody({ loading, preview, buildError, sendError, onRetry }: {
  loading: boolean
  preview: ErrorReportPreview | null
  buildError: string | null
  sendError: string | null
  onRetry: () => void
}) {
  return (
    <DialogPanel className="flex flex-col gap-3">
      {loading ? (
        <div
          role="status"
          aria-busy
          aria-label={t('Preparing error report')}
          className="space-y-2 rounded-md border border-border/60 bg-field p-3"
        >
          <Skeleton className="h-3 w-1/3" />
          <Skeleton className="h-3 w-4/5" />
          <Skeleton className="h-3 w-3/4" />
          <Skeleton className="h-3 w-2/3" />
        </div>
      ) : buildError ? (
        <div className="flex flex-col items-start gap-2 text-xs">
          <span role="alert" className="text-destructive-foreground"><VisibleText text={buildError} /></span>
          <Button size="xs" variant="outline" onClick={onRetry}>{t('Retry')}</Button>
        </div>
      ) : preview ? (
        <>
          <div className="flex flex-wrap items-center gap-2">
            <span className="text-2xs font-medium text-muted-foreground">{t('Endpoint')}</span>
            <Badge variant="outline" size="sm" className="max-w-full font-mono">
              <span className="truncate"><VisibleText text={preview.endpoint} /></span>
            </Badge>
          </div>
          <pre
            data-slot="error-report-preview"
            className="max-h-72 overflow-auto rounded-md border border-border/60 bg-field p-3 font-mono text-xs whitespace-pre-wrap [overflow-wrap:anywhere] text-foreground"
          >
            <VisibleText text={preview.json} />
          </pre>
        </>
      ) : null}
      {sendError ? (
        <p role="alert" className="text-xs text-destructive-foreground">
          <VisibleText text={sendError} />
        </p>
      ) : null}
    </DialogPanel>
  )
}

export function ErrorReportDialog({
  open,
  code,
  message,
  detail,
  onClose,
}: {
  open: boolean
  code: string | null
  message: string
  detail: string | null
  onClose: () => void
}) {
  const { loading, preview, buildError, retry } = useErrorReportPreview(open, code, message, detail)
  const [sending, setSending] = useState(false)
  const [sendError, setSendError] = useState<string | null>(null)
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

  const handleClose = () => {
    if (sending) return
    setSendError(null)
    onClose()
  }

  const copyJson = () => {
    if (!preview) return
    clipboard.write(preview.json).then(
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

  const send = async () => {
    if (!preview || sending) return
    setSending(true)
    setSendError(null)
    try {
      await api.sendErrorReport(preview.json)
      showToast(t('Error report sent'), 'success')
      if (mountedRef.current) onClose()
    } catch (e: unknown) {
      if (mountedRef.current) setSendError(errorMessage(e))
    } finally {
      if (mountedRef.current) setSending(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) handleClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle className="flex items-center gap-2">
            <BugIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
            <span>{t('Report issue')}</span>
          </DialogTitle>
          <DialogDescription>
            {t('Paths, IP addresses, and tokens are removed automatically. Review the exact data below before sending.')}
          </DialogDescription>
        </DialogHeader>
        <ErrorReportBody
          loading={loading}
          preview={preview}
          buildError={buildError}
          sendError={sendError}
          onRetry={retry}
        />
        <DialogFooter>
          <DialogClose render={<Button size="sm" variant="ghost" disabled={sending} />}>{t('Cancel')}</DialogClose>
          <Button size="sm" variant="outline" disabled={!preview || sending} onClick={copyJson}>
            {copied ? <CheckIcon aria-hidden /> : <CopyIcon aria-hidden />}
            {copied ? t('Copied') : t('Copy JSON')}
          </Button>
          <Button size="sm" variant="default" disabled={!preview || sending} onClick={() => { void send() }}>
            {sending ? <Spinner size="xs" /> : <SendIcon aria-hidden />}
            {t('Send report')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
