import { StrictMode } from 'react'
import { createRoot } from 'react-dom/client'

import { msUntilStartScreen } from './app/start-screen-delay'
import { StartScreen } from './app/StartScreen'
import { WinWindowControls } from './app/WinWindowControls'
import { applyAppearance, watchAppearance } from './shared/appearance'
import { loadCatalog, t } from './shared/i18n'
import { markDesktop } from './shared/lib/desktop'
import { syncSidebarWidth } from './shared/lib/panel-size'
import { installTabFocus } from './shared/lib/tab-focus'
import { loadUiSettings } from './shared/ui-settings'
import './main.css'

const root = document.getElementById('root')
if (!root) throw new Error('index.html has no #root element')
const view = createRoot(root)

markDesktop()
syncSidebarWidth()
applyAppearance()
watchAppearance()
installTabFocus()

// A slow start shows the start screen while the shell loads (the shell then
// keeps it up until the profiles come, `app/StartGate`): the wordmark alone
// until the language is read, then with its line.
let shell = false
let screen = false
let language = false
const early = () => {
  if (shell) return
  screen = true
  view.render(
    <>
      <StartScreen status={language ? t('Starting…') : undefined} />
      <WinWindowControls />
    </>,
  )
}
const delay = msUntilStartScreen()
const timer = delay === 0 ? (early(), null) : setTimeout(early, delay)

// The page's settings (the language) and the language's catalog first, then
// the app itself: every text — even ones computed when modules load — is read
// in that language.
void loadUiSettings()
  .then(loadCatalog)
  .then(() => {
    language = true
    if (screen) early()
    return Promise.all([import('./app/App'), import('./shared/ui/boundary'), import('./shared/ui/tooltip'), import('./shared/ui/toast')])
  })
  .then(([{ App }, { Boundary }, { TooltipProvider }, { ToastProvider }]) => {
    shell = true
    if (timer !== null) clearTimeout(timer)
    view.render(
      <StrictMode>
        <Boundary>
          <TooltipProvider>
            <ToastProvider>
              <App />
            </ToastProvider>
          </TooltipProvider>
        </Boundary>
        <WinWindowControls />
      </StrictMode>,
    )
  })
