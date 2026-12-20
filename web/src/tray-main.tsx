/* The menu bar window (`tray.html`, apps/desktop/src/tray.rs): the interface
   language first, then the machines and the app's actions. It loads nothing
   of the main window's app. */
import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import { applyAppearance, watchAppearance } from './shared/appearance'
import { loadCatalog } from './shared/i18n'
import { installTabFocus } from './shared/lib/tab-focus'
import { loadUiSettings } from './shared/ui-settings'
import './main.css'

const root = document.getElementById('root')
if (!root) throw new Error('tray.html has no #root element')
const mount = root
applyAppearance()
watchAppearance()
installTabFocus()

void loadUiSettings()
  .then(loadCatalog)
  .then(() => Promise.all([
    import('./features/tray'),
    import('./shared/failure-toast'),
    import('./shared/ui/boundary'),
    import('./shared/ui/tooltip'),
    import('./shared/ui/toast'),
  ]))
  .then(([{ TrayWindow }, { installTrayToastActions }, { Boundary }, { TooltipProvider }, { ToastProvider }]) => {
    installTrayToastActions()
    createRoot(mount).render(
      <StrictMode>
        <Boundary>
          <TooltipProvider>
            <ToastProvider compact>
              <TrayWindow />
            </ToastProvider>
          </TooltipProvider>
        </Boundary>
      </StrictMode>,
    )
  })
