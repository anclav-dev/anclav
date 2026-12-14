/* The person's own requests for a profile's browser (ADR 0010): «Browser» in
   `ProfileTopBar`, a link in its terminal, opening a profile a page waits for,
   or `Create & Start` / `Session Transfer`. Primary requests enter the profile's
   100% `BrowserWorkspace`; 1-click pop-out requests detach without closing the
   guest browser and open the standalone window. */
import { useEffect } from 'react'

import { api, errorMessage, type ProfileDetail } from '~/shared/api'
import { onProfileBrowserPage, onProfileBrowserWindow } from '~/shared/browser-pages'
import { showFailure } from '~/shared/failure-toast'
import { profileSummary } from '~/shared/profiles-store'

import { workspaces } from './workspace-mode-store'

export function useBrowserPages(openProfile: (id: string) => void) {
  useEffect(() => {
    const stopEmbedded = onProfileBrowserPage((id, url) => {
      const summary = profileSummary(id)
      if (summary && summary.browserCap !== 'ready') {
        api.browserShow(id, url).catch((e: unknown) => showFailure(errorMessage(e), e))
        return
      }
      openProfile(id)
      workspaces.openBrowser(id, url)
    })
    const stopWindow = onProfileBrowserWindow((id, url) => {
      workspaces.detachBrowser(id)
      api.browserShow(id, url).catch((e: unknown) => showFailure(errorMessage(e), e))
    })
    const stopPoppedOut = api.onBrowserPoppedOut(({ id }) => {
      workspaces.detachBrowser(id)
    })
    const stopDock = api.onBrowserDock(({ id }) => {
      openProfile(id)
      workspaces.openBrowser(id)
    })
    return () => {
      stopEmbedded()
      stopWindow()
      stopPoppedOut()
      stopDock()
    }
  }, [openProfile])
}

export function enableProfileBrowser(profileId: string): Promise<ProfileDetail> {
  return api.setBrowserInstalled(profileId, true, false)
}

export function restartProfileMachine(profileId: string): Promise<void> {
  return api.restartMachine(profileId)
}
