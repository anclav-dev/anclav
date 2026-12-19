/* Browser launch failure overlay for `BrowserSurface`: renders actionable
   Direct VPS terminal install commands inline via `CommandBlock`, a 1-click
   Restart & reopen flow when the machine was started by an older anclav build,
   and «Copy details» for opaque errors. */
import { useEffect, useRef, useState } from 'react'
import { RotateCwIcon } from 'lucide-react'

import { api, CoreError, errorDetail, errorMessage } from '~/shared/api'
import { splitDirectBrowserHint } from '~/shared/direct-browser-setup'
import { t } from '~/shared/i18n'
import { useProfileSummary } from '~/shared/profiles-store'
import { Button, InlineButton } from '~/shared/ui/button'
import { CommandBlock } from '~/shared/ui/code'
import { clipboard } from '~/shared/ui/context-menu'
import { CopyButton } from '~/shared/ui/copy-button'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

/** Why the browser is not on screen, in the person's words; «Retry», a 1-click
 *  «Restart» + auto-reopen when the machine is running an older anclav build,
 *  and the machine's own words to copy (or inline `CommandBlock` for VPS setup). */
export function BrowserFailed({
  error,
  retry,
  profileId,
}: {
  error: unknown
  retry: () => void
  profileId?: string
}) {
  const [restarting, setRestarting] = useState(false)
  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const summary = useProfileSummary(profileId ?? '')
  const isOutdated = error instanceof CoreError && error.code === 'machineOutdated'
  const isRemote = summary?.location === 'server'
  const detail = errorDetail(error)
  const hint = splitDirectBrowserHint(detail)

  const restartAndReopen = () => {
    if (!profileId || restarting) return
    setRestarting(true)
    api.restartMachine(profileId).then(
      () => {
        if (!mountedRef.current) return
        setRestarting(false)
        retry()
      },
      (e: unknown) => {
        if (!mountedRef.current) return
        setRestarting(false)
        showError(e)
      },
    )
  }

  if (hint) {
    return (
      <div
        role="alert"
        className="absolute inset-0 flex flex-col items-center justify-center gap-3 p-6 text-center text-sm animate-fade-in motion-reduce:animate-none"
      >
        <span className="text-foreground">{t("The browser didn't start")}</span>
        <span className="max-w-lg text-xs text-muted-foreground">
          <VisibleText text={hint.summary || errorMessage(error)} />
        </span>
        <div className="w-full max-w-xl text-left">
          <CommandBlock
            command={hint.command}
            action={<CopyButton text={hint.command} label={t('Copy the command')} />}
          />
        </div>
        <InlineButton tone="muted" onClick={retry}>{t('Retry')}</InlineButton>
      </div>
    )
  }

  const message = isOutdated && !isRemote
    ? t('This machine was started by an older version of anclav. Restart it to open the browser.')
    : errorMessage(error)

  return (
    <div role="alert" className="absolute inset-0 flex flex-col items-center justify-center gap-2.5 p-4 text-center text-sm">
      <span className="text-foreground">{t("The browser didn't start")}</span>
      <span className="max-w-md text-xs text-muted-foreground"><VisibleText text={message} /></span>
      <div className="flex flex-wrap items-center justify-center gap-2 pt-0.5">
        {isOutdated && profileId ? (
          <Button size="xs" disabled={restarting} onClick={restartAndReopen}>
            {restarting ? <Spinner size="xs" /> : <RotateCwIcon aria-hidden />}
            {t('Restart')}
          </Button>
        ) : null}
        <InlineButton tone="muted" disabled={restarting} onClick={retry}>{t('Retry')}</InlineButton>
        {detail === null ? null : (
          <InlineButton tone="muted" onClick={() => { void clipboard.write(detail).catch(() => {}) }}>
            {t('Copy details')}
          </InlineButton>
        )}
      </div>
    </div>
  )
}
