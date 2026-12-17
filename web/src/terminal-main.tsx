/* A profile's terminal window (`terminal.html`,
   apps/desktop/src/terminal_window.rs): the interface language first, then the
   profile's shell filling the window. It loads nothing of the main window's app. */
import { StrictMode, Suspense } from 'react'
import { createRoot } from 'react-dom/client'

import { applyAppearance, watchAppearance } from './shared/appearance'
import { loadCatalog } from './shared/i18n'
import { installTabFocus } from './shared/lib/tab-focus'
import { loadUiSettings } from './shared/ui-settings'
import './main.css'

const root = document.getElementById('root')
if (!root) throw new Error('terminal.html has no #root element')
const mount = root
applyAppearance()
watchAppearance()
installTabFocus()

void loadUiSettings()
  .then(loadCatalog)
  .then(() => Promise.all([
    import('./features/terminal'),
    import('./shared/ui/boundary'),
    import('./shared/ui/surface-skeletons'),
  ]))
  .then(([{ TerminalWindow }, { Boundary }, { TerminalLinesSkeleton }]) => {
    createRoot(mount).render(
      <StrictMode>
        <Boundary>
          <Suspense fallback={<TerminalLinesSkeleton lines={5} className="h-dvh bg-background p-4" />}>
            <TerminalWindow />
          </Suspense>
        </Boundary>
      </StrictMode>,
    )
  })
