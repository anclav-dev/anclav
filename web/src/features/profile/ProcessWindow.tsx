/* A profile's process monitor in a window of its own (`processes.html`,
   apps/desktop/src/process_window.rs): the window's own title bar (its name,
   and «✕», the hint right under it), then the same monitor as on the
   profile's page, with charts the person may hide here apart from the page.
   Closing the window closes only the window: nothing in the machine stops.
   It hears of its own profile only and reads while it is seen. */
import { useEffect, useState } from 'react'
import { isTauri } from '@tauri-apps/api/core'
import { ListTreeIcon } from 'lucide-react'

import { api, errorMessage, type ProcessWindowProfile } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { ContextMenuHost } from '~/shared/ui/context-menu'
import { HeaderControls } from '~/shared/ui/header-controls'
import { ProcessMonitorSkeleton } from '~/shared/ui/page-skeletons'
import { Panel } from '~/shared/ui/panel'
import { VisibleText } from '~/shared/ui/visible-text'

import { ProcessesView } from './ProcessesSection'

export function ProcessWindow() {
  const [profile, setProfile] = useState<ProcessWindowProfile | null>(null)
  const [failed, setFailed] = useState<string | null>(null)
  useEffect(() => {
    let gone = false
    const ask = () => api.processWindowProfile().then(
      p => { if (!gone) setProfile(p) },
      (e: unknown) => { if (!gone) setFailed(errorMessage(e)) },
    )
    void ask()
    // The machine started or stopped: the window follows.
    const stop = api.onProfiles(list => {
      const own = list.at(0)
      if (own && !gone) void ask()
    })
    return () => { gone = true; stop() }
  }, [])
  const name = profile?.name ?? ''
  useEffect(() => {
    if (name) document.title = t('{name} — Processes', { name })
  }, [name])
  const close = () => { void api.processWindowClose() }
  const nativeFrame = isTauri() && desktopPlatform() !== 'mac'
  return (
    <div className="flex h-dvh w-full flex-col overflow-hidden bg-background">
      <ContextMenuHost />
      {nativeFrame ? null : (
        <div data-tauri-drag-region data-process-window-titlebar
          className="flex h-(--detached-topbar-height) shrink-0 items-center justify-between gap-2 border-b border-border/60 pe-3">
          <div data-tauri-drag-region className="flex min-w-0 items-center gap-1.5 text-xs leading-none text-muted-foreground">
            <ListTreeIcon aria-hidden className="pointer-events-none size-3.5 shrink-0" />
            <span className="pointer-events-none truncate leading-none font-medium text-foreground">
              {name ? <VisibleText text={t('{name} — Processes', { name })} /> : t('Processes')}
            </span>
          </div>
          <HeaderControls hintSide="bottom" closeLabel={t('Close the window')}
            closeHint={t('Nothing in the machine stops')} onClose={close} />
        </div>
      )}
      <div className="min-h-0 flex-1 overflow-y-auto p-4">
        {failed ? <Quiet text={failed} />
          : !profile ? <ProcessMonitorSkeleton withCharts label={t('Loading processes')} />
            : profile.state !== 'running' ? <Quiet text={t('The machine is stopped: nothing runs in it.')} />
              : (
                <ProcessesView profileId={profile.id} running place="window"
                  hardware={profile.runtimeMode === 'direct_host' ? null : (profile.hardware ?? null)} />
              )}
      </div>
    </div>
  )
}

function Quiet({ text }: { text: string }) {
  return (
    <Panel flush>
      <div className="flex min-h-11 items-center px-4 text-sm text-muted-foreground"><VisibleText text={text} /></div>
    </Panel>
  )
}
