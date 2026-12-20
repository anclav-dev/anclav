/* Post-upgrade one-time «What's new in 0.4.0» dialog: shows once for existing
   users over the live workspace, never after fresh 3-step onboarding, and
   navigates straight to Appearance or Integrations when requested. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, waitFor } from './render.ts'
import { markOnboardingDone, resetImageGateForTests } from '../src/app/image-gate-session.ts'
import {
  isReleaseHighlightsSeen,
  RELEASE_HIGHLIGHTS_VERSION,
  resetReleaseHighlightsForTests,
} from '../src/app/release-highlights-model.ts'
import { ReleaseHighlightsDialog } from '../src/app/ReleaseHighlightsDialog.tsx'
import { api } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

describe('ReleaseHighlightsDialog', () => {
  it('shows once for existing users, marks seen on Continue, and jumps to settings sections', async () => {
    const origList = api.listProfiles
    const origSettings = api.appSettings
    const origServers = api.listServers
    resetImageGateForTests()
    resetReleaseHighlightsForTests()
    api.listProfiles = async () => []
    api.appSettings = async () => ({ ...(await origSettings()), image: { id: 'debian-13', kernel: '6.12', built: '2026-12-17', sizeMib: 4096, outdated: false, hasBrowser: true, browserVersion: 'v1' } })
    api.listServers = async () => []
    try {
      refreshProfiles()
      const opened: string[] = []
      const view = renderUi(h(ReleaseHighlightsDialog, { onOpenSettings: s => { opened.push(s) } }))
      await waitFor(() => assert.ok(Boolean(screen.queryByText(`What's new in ${RELEASE_HIGHLIGHTS_VERSION}`))))
      await act(async () => { fireEvent.click(screen.getByRole('button', { name: 'Appearance' })) })
      assert.deepEqual(opened, ['appearance'])
      assert.equal(isReleaseHighlightsSeen(), true)
      view.unmount()
    } finally {
      api.listProfiles = origList
      api.appSettings = origSettings
      api.listServers = origServers
    }
  })

  it('stays hidden after fresh 3-step onboarding completes', async () => {
    const origList = api.listProfiles
    const origSettings = api.appSettings
    const origServers = api.listServers
    resetImageGateForTests()
    resetReleaseHighlightsForTests()
    markOnboardingDone()
    api.listProfiles = async () => []
    api.appSettings = async () => ({ ...(await origSettings()), image: { id: 'debian-13', kernel: '6.12', built: '2026-12-17', sizeMib: 4096, outdated: false, hasBrowser: true, browserVersion: 'v1' } })
    api.listServers = async () => []
    try {
      assert.equal(isReleaseHighlightsSeen(), true)
      refreshProfiles()
      const view = renderUi(h(ReleaseHighlightsDialog, { onOpenSettings: () => {} }))
      await new Promise(r => setTimeout(r, 260))
      assert.equal(Boolean(screen.queryByText(`What's new in ${RELEASE_HIGHLIGHTS_VERSION}`)), false)
      view.unmount()
    } finally {
      api.listProfiles = origList
      api.appSettings = origSettings
      api.listServers = origServers
    }
  })
})
