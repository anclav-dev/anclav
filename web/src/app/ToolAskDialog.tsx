/* The machine asks about one of this computer's tools (ADR 0038): to run a
   program («the agent wants to run xcodebuild in project web-shop»), or to
   enable a tool its profile does not have («the agent asks for Blender»). One
   card over the whole app, the oldest ask first; the machine waits for the
   answer and takes no answer as «no». The «yes» buttons do nothing for their
   first second (`ArmedButton`), and the card never raises the window. */
import { useEffect, useState } from 'react'
import { ShieldCheckIcon, TriangleAlertIcon } from 'lucide-react'

import { commandLine } from '~/features/profile'
import { api, type ToolAnswer, type ToolAsk } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { ArmedButton } from './ArmedButton'
import { ARM_MS } from './program-pages'

export function ToolAskDialog({ armMs = ARM_MS }: { armMs?: number } = {}) {
  const asks = useToolAsks()
  const { state } = useProfiles()
  const [answering, setAnswering] = useState<string | null>(null)
  const shown = asks[0] ?? null
  const profileName = shown && state.status === 'ready'
    ? state.profiles.find(p => p.id === shown.profileId)?.name ?? shown.profileId
    : shown?.profileId ?? ''

  const answer = (reply: ToolAnswer) => {
    if (!shown || answering) return
    setAnswering(shown.id)
    api.answerToolAsk(shown.id, reply).catch((e: unknown) => showError(e)).finally(() => setAnswering(null))
  }

  return (
    <Dialog open={shown !== null} onOpenChange={o => { if (!o) answer('deny') }}>
      <DialogPopup className="max-w-dialog-sm" showCloseButton={false}>
        <DialogHeader>
          <DialogTitle>
            <VisibleText text={shown?.kind === 'enable'
              ? t('{profile}: the agent asks for {tool}', { profile: profileName, tool: shown.toolName })
              : t('{profile}: the agent wants to run {tool}', { profile: profileName, tool: shown?.toolName ?? '' })} />
          </DialogTitle>
        </DialogHeader>
        <DialogPanel>
          {shown ? <AskBody ask={shown} more={asks.length - 1} /> : null}
        </DialogPanel>
        <DialogFooter className="sm:flex-wrap">
          <Button variant="ghost" disabled={answering !== null} onClick={() => answer('deny')}>{t('Deny')}</Button>
          {shown ? <AskActions key={`${shown.profileId}:${shown.id}`} ask={shown} armMs={armMs} busy={answering !== null} onAnswer={answer} /> : null}
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

/** Every profile's open asks, oldest first, kept live. */
function useToolAsks(): ToolAsk[] {
  const [asks, setAsks] = useState<ToolAsk[]>([])
  useEffect(() => {
    let live = true
    let pushed = false
    const stop = api.onToolAsks(next => {
      if (!live) return
      pushed = true
      setAsks(next)
    })
    api.toolAsks().then(next => {
      if (live && !pushed) setAsks(next)
    }, () => {
      // The next change brings them.
    })
    return () => {
      live = false
      stop()
    }
  }, [])
  return asks
}

function AskActions({ ask, armMs, busy, onAnswer }: {
  ask: ToolAsk
  armMs: number
  busy: boolean
  onAnswer: (answer: ToolAnswer) => void
}) {
  if (ask.kind === 'enable') {
    return <ArmedButton armMs={armMs} busy={busy} onConfirm={() => onAnswer('always')}>{t('Enable')}</ArmedButton>
  }
  return (
    <>
      {ask.longest === 'always' ? (
        <ArmedButton armMs={armMs} busy={busy} variant="outline" onConfirm={() => onAnswer('always')}>{t('Allow always')}</ArmedButton>
      ) : ask.longest === 'session' ? (
        <ArmedButton armMs={armMs} busy={busy} variant="outline" onConfirm={() => onAnswer('session')}>{t('Allow for this session')}</ArmedButton>
      ) : null}
      <ArmedButton armMs={armMs} busy={busy} onConfirm={() => onAnswer('once')}>{t('Allow once')}</ArmedButton>
    </>
  )
}

function AskBody({ ask, more }: { ask: ToolAsk; more: number }) {
  const tool = ask.version ? `${ask.toolName} ${ask.version}` : ask.toolName
  return (
    <div className="flex min-w-0 flex-col gap-2.5">
      {ask.kind === 'enable' ? (
        <p className="text-sm text-foreground">
          <VisibleText text={t('{tool} is on this computer but not enabled for this profile.', { tool })} />
        </p>
      ) : (
        <>
          <p className="flex min-w-0 flex-wrap items-center gap-x-1.5 text-xs text-muted-foreground">
            <span>{t('Project')}</span>
            <span className="truncate font-mono text-foreground"><VisibleText text={ask.project ?? ''} /></span>
          </p>
          <div className="max-h-24 overflow-y-auto rounded-md border border-border/60 bg-field px-3 py-2 font-mono text-xs break-all text-foreground select-text">
            <VisibleText text={commandLine(ask.toolName, ask.args ?? [])} />
          </div>
          <HowItRuns sandboxed={ask.sandboxed === true} />
          {ask.changedScripts && ask.changedScripts.length > 0 ? (
            <div role="note" className="flex items-start gap-2 rounded-md border border-warning/32 bg-warning-surface px-3 py-2 text-xs text-warning-foreground">
              <TriangleAlertIcon aria-hidden className="mt-0.5 size-3.5 shrink-0 text-warning-foreground" />
              <span className="min-w-0">
                {t('The project’s build files changed:')}{' '}
                <span className="font-mono"><VisibleText text={ask.changedScripts.join(', ')} /></span>
              </span>
            </div>
          ) : null}
        </>
      )}
      {more > 0 ? (
        <p className="text-2xs text-muted-foreground">{tn(more, { one: '{n} more ask waits', other: '{n} more asks wait' })}</p>
      ) : null}
    </div>
  )
}

function HowItRuns({ sandboxed }: { sandboxed: boolean }) {
  if (sandboxed) {
    return (
      <p className="flex items-center gap-1.5 text-xs text-muted-foreground">
        <ShieldCheckIcon aria-hidden className="size-3.5 shrink-0" />
        {t('In the sandbox: offline, on a copy of the project')}
      </p>
    )
  }
  return (
    <p className="flex items-center gap-1.5 text-xs text-warning-foreground">
      <TriangleAlertIcon aria-hidden className="size-3.5 shrink-0" />
      {t('As you, with your files and internet')}
    </p>
  )
}
