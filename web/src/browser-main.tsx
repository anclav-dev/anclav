/* A profile's browser window (`browser.html`, apps/desktop/src/browser_window.rs):
   the interface language first, then the browser's screen filling the window.
   It loads nothing of the main window's app. */
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import { applyAppearance, watchAppearance } from './shared/appearance'
import { loadCatalog } from './shared/i18n'
import { markDesktop } from './shared/lib/desktop'
import { installTabFocus } from './shared/lib/tab-focus'
import { loadUiSettings } from './shared/ui-settings'
import './main.css'

const root = document.getElementById('root')
if (!root) throw new Error('browser.html has no #root element')
const mount = root
markDesktop()
applyAppearance()
watchAppearance()
installTabFocus()

void loadUiSettings()
  .then(loadCatalog)
  .then(() => Promise.all([
    import('./features/browser'),
    import('./features/settings'),
    import('./shared/failure-toast'),
    import('./shared/ui/boundary'),
    import('./shared/ui/toast'),
    import('./shared/ui/tooltip'),
  ]))
  .then(([{ BrowserWindow }, { UnlockStoreHost }, { installBrowserToastActions }, { Boundary }, { ToastProvider }, { TooltipProvider }]) => {
    installBrowserToastActions()
    createRoot(mount).render(
      <StrictMode>
        <Boundary>
          <ToastProvider>
            <TooltipProvider>
              <UnlockStoreHost />
              <BrowserWindow />
            </TooltipProvider>
          </ToastProvider>
        </Boundary>
      </StrictMode>,
    )
  })
