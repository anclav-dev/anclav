/* Non-intrusive one-time «What's new in 0.4.3» dialog shown over the live
   workspace for existing users who just upgraded (profiles stay visible behind
   the backdrop; brand-new users completing 3-step onboarding never see it). */
import { useCallback, useEffect, useState } from 'react'
import { FolderSyncIcon, NetworkIcon, PackageIcon, ShieldCheckIcon } from 'lucide-react'

import { api } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Wordmark } from '~/shared/ui/wordmark'

import { readOnboardingDraft } from './image-gate-session'
import {
  isPreviewHighlightsForced,
  isReleaseHighlightsSeen,
  markReleaseHighlightsSeen,
  RELEASE_HIGHLIGHTS_VERSION,
} from './release-highlights-model'

const BLOCKING_SELECTOR =
  '[data-start-screen], [data-start-exiting], [data-onboarding], [data-image-gate], [data-telemetry-prompt], [role="dialog"], [role="alertdialog"]'
const POLL_MS = 250
const MAX_POLL_ATTEMPTS = 80

type HighlightSettingsSection = 'appearance' | 'integrations'

type HighlightItem = {
  icon: typeof ShieldCheckIcon
  title: string
  body: string
}

function getHighlights(): HighlightItem[] {
  return [
    {
      icon: ShieldCheckIcon,
      title: t('Stronger profile isolation (v14 image)'),
      body: t('Per-profile private subnets, unlinkable disk serials, hidden /proc, hardened SSH sessions, and neutral hardware identifiers.'),
    },
    {
      icon: NetworkIcon,
      title: t('SSH Jump Host exits'),
      body: t('Route SSH Proxy exits through a pinned bastion host with independent host-key verification and encrypted vault credentials.'),
    },
    {
      icon: PackageIcon,
      title: t('Cross-OS & 256 GiB profile bundles'),
      body: t('Transfer user data across macOS, Linux, and Windows, or export sparse disks up to 256 GiB with safer snapshot restores.'),
    },
    {
      icon: FolderSyncIcon,
      title: t('Faster sync & safer recovery'),
      body: t('Faster content scanning, post-restore host file protection, and cleaner Direct VPS environments.'),
    },
  ]
}

function isSuppressed(forced: boolean): boolean {
  return !forced && (isReleaseHighlightsSeen() || readOnboardingDraft() !== null)
}

function useReleaseHighlightsTrigger(ready: boolean, profileCount: number, open: boolean, dismissed: boolean, onOpen: () => void) {
  useEffect(() => {
    const forced = isPreviewHighlightsForced()
    if (!ready || open || dismissed || isSuppressed(forced)) return
    let cancelled = false
    let pollTimer: ReturnType<typeof setTimeout> | null = null
    let attempts = 0

    const tryOpen = () => {
      pollTimer = null
      if (cancelled || isSuppressed(forced)) return
      if (!forced && (document.visibilityState === 'hidden' || document.querySelector(BLOCKING_SELECTOR) !== null)) {
        if (attempts >= MAX_POLL_ATTEMPTS) return
        attempts += 1
        pollTimer = setTimeout(tryOpen, POLL_MS)
        return
      }
      onOpen()
    }

    if (forced) {
      pollTimer = setTimeout(tryOpen, 120)
      return () => {
        cancelled = true
        if (pollTimer !== null) clearTimeout(pollTimer)
      }
    }

    void Promise.all([api.appSettings(), api.listServers().catch(() => [])]).then(
      ([settings, servers]) => {
        if (cancelled || isSuppressed(forced)) return
        const isExistingUser =
          profileCount > 0
          || settings.image !== null
          || servers.some(srv => srv.usable)
        if (!isExistingUser) return
        pollTimer = setTimeout(tryOpen, 200)
      },
      () => {},
    )
    return () => {
      cancelled = true
      if (pollTimer !== null) clearTimeout(pollTimer)
    }
  }, [ready, profileCount, open, dismissed, onOpen])
}

export function ReleaseHighlightsDialog({
  onOpenSettings,
}: {
  onOpenSettings: (section: HighlightSettingsSection) => void
}) {
  const { state } = useProfiles()
  const [open, setOpen] = useState(false)
  const [dismissed, setDismissed] = useState(false)
  const ready = state.status === 'ready'
  const profileCount = ready ? state.profiles.length : 0
  const openDialog = useCallback(() => setOpen(true), [])

  useReleaseHighlightsTrigger(ready, profileCount, open, dismissed, openDialog)

  const dismiss = useCallback(() => {
    markReleaseHighlightsSeen()
    setDismissed(true)
    setOpen(false)
  }, [])

  const openSection = useCallback((section: HighlightSettingsSection) => {
    markReleaseHighlightsSeen()
    setDismissed(true)
    setOpen(false)
    onOpenSettings(section)
  }, [onOpenSettings])

  if (!open) return null

  const items = getHighlights()
  const wide = items.length > 4
  return (
    <Dialog open={open} onOpenChange={next => { if (!next) dismiss() }}>
      <DialogPopup className={wide ? 'max-w-2xl' : 'max-w-lg'} data-release-highlights>
        <DialogHeader className="gap-2">
          <div className="flex items-center gap-2">
            <Wordmark className="text-sm" />
            <span className="rounded-sm border border-input bg-field px-1.5 py-0.5 text-2xs font-medium tabular-nums text-muted-foreground">
              v{RELEASE_HIGHLIGHTS_VERSION}
            </span>
          </div>
          <DialogTitle>{t("What's new in {version}", { version: RELEASE_HIGHLIGHTS_VERSION })}</DialogTitle>
          <DialogDescription>
            {t('Your profiles and settings are preserved. Here is what changed in this update:')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <ul className={wide ? 'grid grid-cols-1 gap-2.5 sm:grid-cols-2' : 'space-y-2.5'}>
            {items.map(item => {
              const Icon = item.icon
              return (
                <li
                  key={item.title}
                  className="flex items-start gap-3 rounded-lg border border-border/60 bg-background p-3"
                >
                  <div className="mt-0.5 flex size-7 shrink-0 items-center justify-center rounded-md border border-input bg-field text-foreground">
                    <Icon className="size-3.5" aria-hidden />
                  </div>
                  <div className="min-w-0 space-y-0.5">
                    <p className="text-sm font-medium text-foreground">{item.title}</p>
                    <p className="text-xs leading-relaxed text-muted-foreground">{item.body}</p>
                  </div>
                </li>
              )
            })}
          </ul>
        </DialogPanel>
        <DialogFooter className="flex-wrap justify-between gap-2 sm:justify-between">
          <div className="flex flex-wrap items-center gap-1.5">
            <Button variant="ghost" size="sm" onClick={() => openSection('appearance')}>
              {t('Appearance')}
            </Button>
            <Button variant="ghost" size="sm" onClick={() => openSection('integrations')}>
              {t('Integrations')}
            </Button>
          </div>
          <Button size="sm" data-slot="dialog-action" onClick={dismiss}>
            {t('Continue')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
