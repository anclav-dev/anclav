/* «A program in the machine wants to open a page» (ADR 0010): a page a machine
   asked for while its browser was closed, or a link clicked when the profile's
   browser is not ready. Adapts to `profile.browserCap`: opens in the profile's
   browser when ready, or offers enabling the browser / restarting the machine
   or copying the link with an honest localhost-callback and network warning.
   Never opens a guest URL in the computer's own browser, never raises the
   window, and primary actions do nothing for their first second. */
import { useCallback, useEffect, useMemo, useState } from 'react'
import { CopyIcon, GlobeIcon, TriangleAlertIcon } from 'lucide-react'

import { useEndingGuard } from '~/features/profile'
import type { BrowserCap, ProfileDetail, ProfileSummary } from '~/shared/api'
import {
  answeredPagesSnapshot, markPageAnswered, onProgramPageRequest, showInProfileBrowser,
} from '~/shared/browser-pages'
import { t } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { clipboard } from '~/shared/ui/context-menu'
import {
  Dialog, DialogAction, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { enableProfileBrowser, restartProfileMachine } from './browser-pages'
import {
  ARM_MS, armed, asking, headlessLoginHints, hostOf, localhostCallbackPort, pagesToAsk, type PageAsk,
} from './program-pages'
import { Hint } from '~/shared/ui/hint'

export type ProgramPageActions = {
  openBrowser?: (profileId: string, url: string) => void
  enableBrowser?: (profileId: string) => Promise<Pick<ProfileDetail, 'state'>>
  restartMachine?: (profileId: string) => Promise<void>
  copyUrl?: (url: string) => Promise<void>
}

const EMPTY_PROFILES: readonly ProfileSummary[] = []

export function ProgramPageDialog({ profilesOverride, actions, armMs = ARM_MS }: {
  /** For tests: pass profiles directly instead of reading the shared store. */
  profilesOverride?: readonly ProfileSummary[]
  actions?: ProgramPageActions
  /** For tests: override primary-action arm delay (defaults to `ARM_MS`). */
  armMs?: number
} = {}) {
  const { state } = useProfiles()
  const [answered, setAnswered] = useState<ReadonlyMap<string, number>>(() => answeredPagesSnapshot())
  const [shown, setShown] = useState<PageAsk | null>(null)
  const [enabling, setEnabling] = useState(false)
  const profiles = useMemo(
    () => profilesOverride ?? (state.status === 'ready' ? state.profiles : EMPTY_PROFILES),
    [profilesOverride, state],
  )
  const now = asking(shown, pagesToAsk(profiles, answered))
  // A new page to ask about is pinned: more pages from its machine only count.
  if (now && !shown) setShown(now.ask)

  useEffect(() => onProgramPageRequest((profileId, url) => {
    const profile = profiles.find(p => p.id === profileId)
    setShown({ profileId, name: profile?.name ?? profileId, url, opened: profile?.browserOpened ?? 0, manual: true })
  }), [profiles])

  const openBrowser = actions?.openBrowser ?? ((id: string, url: string) => showInProfileBrowser(id, url))
  const enableBrowser = actions?.enableBrowser ?? enableProfileBrowser
  const restartMachine = actions?.restartMachine ?? restartProfileMachine
  const copyUrl = actions?.copyUrl ?? (url => clipboard.write(url))

  const activeProfile = shown ? profiles.find(p => p.id === shown.profileId) : undefined
  const cap: BrowserCap = activeProfile?.browserCap ?? 'ready'
  const restart = useProgramPageRestart(shown?.profileId ?? null, restartMachine)

  const recordAnswered = (profileId: string, count: number, manual?: boolean) => {
    if (!manual || count > 0) {
      markPageAnswered(profileId, count)
      setAnswered(a => new Map(a).set(profileId, count))
    }
  }

  const dismiss = () => {
    if (!shown || !now) return
    recordAnswered(shown.profileId, shown.opened + now.more, shown.manual)
    setShown(null)
  }

  const handleOpen = () => {
    if (!shown) return
    const { profileId, url } = shown
    dismiss()
    openBrowser(profileId, url)
  }

  const handleCopy = () => {
    if (!shown) return
    const { url } = shown
    dismiss()
    void copyUrl(url).then(() => showToast(t('Link copied')), (e: unknown) => showError(e))
  }

  const handleEnable = () => {
    if (!shown || !now || enabling) return
    const snap = { profileId: shown.profileId, count: shown.opened + now.more, manual: shown.manual }
    setEnabling(true)
    void enableBrowser(snap.profileId).then(updated => {
      recordAnswered(snap.profileId, snap.count, snap.manual)
      setShown(null)
      if (updated.state === 'running') restart.prompt(snap.profileId)
      else showToast(t('Browser enabled'))
    }, (e: unknown) => showError(e)).finally(() => setEnabling(false))
  }

  const handleRestart = () => {
    if (!shown) return
    const target = shown.profileId
    dismiss()
    restart.now(target)
  }

  const callbackPort = shown ? localhostCallbackPort(shown.url) : null
  const armKey = shown ? `${shown.profileId}:${shown.opened}:${shown.url}` : ''

  return (
    <>
      <Dialog open={shown !== null} onOpenChange={o => { if (!o) dismiss() }}>
        <DialogPopup className="max-w-dialog-sm" showCloseButton={false}>
          <DialogHeader>
            <DialogTitle>
              {t('{profile}: a program in the machine wants to open a page', { profile: shown?.name ?? '' })}
            </DialogTitle>
          </DialogHeader>
          <DialogPanel>
            {shown ? (
              <PageBody shown={shown} more={now?.more ?? 0} cap={cap} callbackPort={callbackPort}
                onCopyCommand={cmd => {
                  void copyUrl(cmd).then(() => showToast(t('Command copied')), (e: unknown) => showError(e))
                }} />
            ) : null}
          </DialogPanel>
          <DialogFooter>
            <DialogAction variant="ghost" onClick={dismiss}>{t('Do not open')}</DialogAction>
            {shown ? (
              <PageFooterActions cap={cap} armKey={armKey} armMs={armMs} enabling={enabling}
                onOpen={handleOpen} onCopy={handleCopy} onEnable={handleEnable} onRestart={handleRestart} />
            ) : null}
          </DialogFooter>
        </DialogPopup>
      </Dialog>
      {restart.dialogs}
    </>
  )
}

/** Keeps the target profile id across restart confirmation and shell-ending guard dialogs. */
function useProgramPageRestart(activeProfileId: string | null, restartMachine: (id: string) => Promise<void>) {
  const [askRestartFor, setAskRestartFor] = useState<string | null>(null)
  const [restartTarget, setRestartTarget] = useState<string | null>(null)
  const guardId = askRestartFor ?? activeProfileId ?? restartTarget ?? ''
  const runRestart = useCallback(() => {
    const target = askRestartFor ?? activeProfileId ?? restartTarget
    setAskRestartFor(null)
    setRestartTarget(null)
    if (!target) return
    void restartMachine(target).catch((e: unknown) => showError(e))
  }, [askRestartFor, activeProfileId, restartTarget, restartMachine])
  const clearTarget = useCallback(() => setRestartTarget(null), [])
  const guard = useEndingGuard(guardId, runRestart, runRestart, clearTarget)

  return {
    prompt: (id: string) => setAskRestartFor(id),
    now: (id: string) => {
      setRestartTarget(id)
      guard.restart()
    },
    dialogs: (
      <>
        <ConfirmDialog open={askRestartFor !== null} title={t('Restart the machine now?')} action={t('Restart now')}
          cancel={t('Later')} onClose={() => { setAskRestartFor(null); setRestartTarget(null) }}
          onConfirm={() => {
            if (!askRestartFor) return
            setRestartTarget(askRestartFor)
            setAskRestartFor(null)
            guard.restart()
          }}>
          {t('The machine gets the browser when it starts again.')}
        </ConfirmDialog>
        {guard.dialog}
      </>
    ),
  }
}

function PageBody({ shown, more, cap, callbackPort, onCopyCommand }: {
  shown: PageAsk
  more: number
  cap: BrowserCap
  callbackPort: string | null
  onCopyCommand: (command: string) => void
}) {
  return (
    <div className="flex min-w-0 flex-col gap-2.5">
      <div className="flex min-w-0 items-center gap-2">
        <GlobeIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
        <span className="truncate text-sm font-medium text-foreground"><VisibleText text={hostOf(shown.url)} /></span>
        {more > 0 ? <Badge variant="quiet">{t('and {n} more', { n: more })}</Badge> : null}
      </div>
      <div className="max-h-24 overflow-y-auto rounded-md border border-border/60 bg-field px-3 py-2 font-mono text-xs break-all text-muted-foreground select-text">
        <VisibleText text={shown.url} />
      </div>
      {cap !== 'ready' ? (
        <CapabilityNotice cap={cap} url={shown.url} callbackPort={callbackPort} onCopyCommand={onCopyCommand} />
      ) : null}
    </div>
  )
}

function CapabilityNotice({ cap, url, callbackPort, onCopyCommand }: {
  cap: Exclude<BrowserCap, 'ready'>
  url: string
  callbackPort: string | null
  onCopyCommand: (command: string) => void
}) {
  const hints = callbackPort ? headlessLoginHints(url) : []
  if (cap === 'notInstalled') {
    return (
      <div className="flex flex-col gap-1.5">
        {callbackPort ? (
          <WarningBox>
            {t("This sign-in redirects to localhost:{port} inside the machine. Enable the profile's browser to finish it there — opening outside will not connect back automatically.", { port: callbackPort })}
          </WarningBox>
        ) : (
          <p className="text-xs text-muted-foreground">
            {t("This profile has no browser enabled. Opening this link outside uses this computer's network, not the profile's exit.")}
          </p>
        )}
        {hints.length > 0 ? <HeadlessHints commands={hints} onCopy={onCopyCommand} /> : null}
      </div>
    )
  }
  if (cap === 'needsRestart') {
    return (
      <div className="flex flex-col gap-1.5">
        {callbackPort ? (
          <WarningBox>
            {t('This sign-in redirects to localhost:{port} inside the machine. Restart the machine to attach its browser — opening outside will not connect back automatically.', { port: callbackPort })}
          </WarningBox>
        ) : null}
        <p className="text-xs text-muted-foreground">
          {t("Restart the machine to attach its browser, or copy the link to open outside (uses this computer's network, not the profile's exit).")}
        </p>
      </div>
    )
  }
  return (
    <div className="flex flex-col gap-1.5">
      {callbackPort ? (
        <WarningBox>
          {t('This sign-in redirects to localhost:{port} inside the machine, so opening outside will not connect back automatically. Paste the code manually if offered, use --device-auth, or use an API key.', { port: callbackPort })}
        </WarningBox>
      ) : null}
      {hints.length > 0 ? <HeadlessHints commands={hints} onCopy={onCopyCommand} /> : null}
      <p className="text-xs text-muted-foreground">
        {t("This machine has no browser. Opening this link outside uses this computer's network, not the profile's exit.")}
      </p>
    </div>
  )
}

function HeadlessHints({ commands, onCopy }: { commands: readonly string[]; onCopy: (command: string) => void }) {
  return (
    <div className="flex flex-col gap-1 rounded-xl stage-panel px-2.5 py-2">
      <span className="text-2xs text-muted-foreground">{t('SSH-safe headless sign-in')}</span>
      {commands.map(cmd => (
        <div key={cmd} className="flex items-center justify-between gap-2">
          <code className="truncate font-mono text-xs text-foreground">
            <VisibleText text={cmd} />
          </code>
          <Button size="micro" variant="outline" onClick={() => onCopy(cmd)}>
            <CopyIcon aria-hidden />
            {t('Copy command')}
          </Button>
        </div>
      ))}
    </div>
  )
}

function WarningBox({ children }: { children: string }) {
  return (
    <div role="note" className="flex items-start gap-2 rounded-md border border-warning/32 bg-warning-surface px-3 py-2 text-xs text-warning-foreground">
      <TriangleAlertIcon aria-hidden className="mt-0.5 size-3.5 shrink-0 text-warning-foreground" />
      <span>{children}</span>
    </div>
  )
}

function PageFooterActions({ cap, armKey, armMs, enabling, onOpen, onCopy, onEnable, onRestart }: {
  cap: BrowserCap
  armKey: string
  armMs: number
  enabling: boolean
  onOpen: () => void
  onCopy: () => void
  onEnable: () => void
  onRestart: () => void
}) {
  if (cap === 'ready') {
    return (
      <Hint wrap text={t('Opens inside this profile, through its own network exit')}>
        <ArmedButton key={armKey} armMs={armMs} onConfirm={onOpen}>{t("Open in the profile's browser")}</ArmedButton>
      </Hint>
    )
  }
  if (cap === 'notInstalled') {
    return (
      <>
        <Hint text={t('Opening the link outside the profile uses your computer\'s network')}>
          <Button variant="outline" onClick={onCopy}>{t('Copy link')}</Button>
        </Hint>
        <Hint wrap text={t('Add a browser to this profile; a running machine needs a restart')}>
          <ArmedButton key={armKey} armMs={armMs} busy={enabling} onConfirm={onEnable}>{t('Enable browser')}</ArmedButton>
        </Hint>
      </>
    )
  }
  if (cap === 'needsRestart') {
    return (
      <>
        <Hint text={t('Opening the link outside the profile uses your computer\'s network')}>
          <Button variant="outline" onClick={onCopy}>{t('Copy link')}</Button>
        </Hint>
        <Hint wrap text={t('Restart so the browser starts; programs open in the machine close')}>
          <ArmedButton key={armKey} armMs={armMs} onConfirm={onRestart}>{t('Restart machine')}</ArmedButton>
        </Hint>
      </>
    )
  }
  return <Button onClick={onCopy}>{t('Copy link')}</Button>
}

/** Primary action: off for its first second, so keys typed elsewhere never confirm it. */
function ArmedButton({ armMs, busy, onConfirm, children }: {
  armMs: number
  busy?: boolean
  onConfirm: () => void
  children: string
}) {
  const [shownAt] = useState(() => Date.now())
  const [ready, setReady] = useState(armMs <= 0)
  useEffect(() => {
    if (armMs <= 0) return
    const timer = setTimeout(() => setReady(true), armMs)
    return () => clearTimeout(timer)
  }, [armMs])
  return (
    <Button disabled={!ready || busy} onClick={() => { if (armed(shownAt, Date.now(), armMs)) onConfirm() }}>
      {busy ? <Spinner /> : null}
      {children}
    </Button>
  )
}
