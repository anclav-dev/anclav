/* A profile's process monitor window (`processes.html`,
   apps/desktop/src/process_window.rs): the interface language first, then the
   monitor filling the window. It loads nothing of the main window's shell. */
import { StrictMode, Suspense } from 'react'
import { createRoot } from 'react-dom/client'
import { isTauri } from '@tauri-apps/api/core'

import { applyAppearance, watchAppearance } from './shared/appearance'
import { loadCatalog } from './shared/i18n'
import { markDesktop } from './shared/lib/desktop'
import { desktopPlatform } from './shared/lib/platform'
import { installTabFocus } from './shared/lib/tab-focus'
import { loadUiSettings } from './shared/ui-settings'
import './main.css'

const root = document.getElementById('root')
if (!root) throw new Error('processes.html has no #root element')
const mount = root
markDesktop()
applyAppearance()
watchAppearance()
installTabFocus()

void loadUiSettings()
  .then(loadCatalog)
  .then(() => Promise.all([
    import('./features/profile'),
    import('./shared/ui/boundary'),
    import('./shared/ui/page-skeletons'),
    import('./shared/ui/toast'),
    import('./shared/ui/tooltip'),
  ]))
  .then(([{ ProcessWindow }, { Boundary }, { ProcessMonitorSkeleton }, { ToastProvider }, { TooltipProvider }]) => {
    const nativeFrame = isTauri() && desktopPlatform() !== 'mac'
    const fallback = (
      <div className="flex h-dvh w-full flex-col overflow-hidden bg-background">
        {nativeFrame ? null : (
          <div data-tauri-drag-region data-process-window-titlebar aria-hidden
            className="flex h-(--detached-topbar-height) shrink-0 items-center border-b border-border/60 pe-3" />
        )}
        <div className="min-h-0 flex-1 overflow-y-auto p-4">
          <ProcessMonitorSkeleton withCharts />
        </div>
      </div>
    )
    createRoot(mount).render(
      <StrictMode>
        <Boundary>
          <ToastProvider>
            <TooltipProvider>
              <Suspense fallback={fallback}>
                <ProcessWindow />
              </Suspense>
            </TooltipProvider>
          </ToastProvider>
        </Boundary>
      </StrictMode>,
    )
  })
