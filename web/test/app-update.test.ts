/* Settings → General → About: opt-in app update check UI states and URL allowlist. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { h, renderUi, screen, userClick, waitFor } from './render.ts'
import { VersionRow } from '../src/features/settings/components/AppSections.tsx'
import { isSafeAppReleaseUrl } from '../src/features/settings/components/app-update.ts'
import { CoreError, type AppUpdateCheck } from '../src/shared/api.ts'

const UP_TO_DATE: AppUpdateCheck = {
  currentVersion: '0.1.0',
  latestVersion: '0.1.0',
  updateAvailable: false,
  releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.1.0',
}

const UPDATE_AVAILABLE: AppUpdateCheck = {
  currentVersion: '0.1.0',
  latestVersion: '0.2.0',
  updateAvailable: true,
  releaseUrl: 'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0',
  publishedAt: '2026-12-13T00:00:00Z',
}

describe('VersionRow app update check', () => {
  it('stays strictly opt-in on mount and shows up-to-date status after clicking Check for updates', async () => {
    let calls = 0
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => {
        calls += 1
        return UP_TO_DATE
      },
    }))

    assert.equal(calls, 0, 'must never query GitHub automatically on mount')
    assert.ok(screen.getByText('0.1.0'))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Up to date (v0.1.0)')))
    assert.equal(calls, 1)
    assert.equal(screen.queryByRole('link'), null)
  })

  it('shows Update available with an allowlisted GitHub Release link and invokes openRelease on click', async () => {
    const opened: string[] = []
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => UPDATE_AVAILABLE,
      openRelease: async url => { opened.push(url) },
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Update available: v0.2.0')))

    const link = screen.getByRole('link', { name: 'View release on GitHub' })
    assert.equal(link.getAttribute('href'), UPDATE_AVAILABLE.releaseUrl)
    assert.equal(link.getAttribute('rel'), 'noopener noreferrer')

    await userClick(link)
    assert.deepEqual(opened, [UPDATE_AVAILABLE.releaseUrl])
  })

  it('omits the release link when the URL fails the strict allowlist', async () => {
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => ({
        ...UPDATE_AVAILABLE,
        releaseUrl: 'https://evil.example/anclav-dev/anclav/releases/tag/v0.2.0',
      }),
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => assert.ok(screen.getByText('Update available: v0.2.0')))
    assert.equal(screen.queryByRole('link'), null, 'disallowed URL must never render as a link')
  })

  it('shows clear inline errors for 404 (not published yet) and offline failures', async () => {
    let attempt = 0
    renderUi(h(VersionRow, {
      version: '0.1.0',
      checkUpdate: async () => {
        attempt += 1
        if (attempt === 1) {
          throw new CoreError({ kind: 'failed', code: 'appUpdate', params: { why: 'notPublished' } })
        }
        throw new CoreError({ kind: 'failed', code: 'appUpdate', params: { why: 'unreachable' } })
      },
    }))

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => {
      const alert = screen.getByRole('alert')
      assert.match(alert.textContent ?? '', /No anclav release is published on GitHub yet/)
    })

    await userClick(screen.getByRole('button', { name: 'Check for updates' }))
    await waitFor(() => {
      const alert = screen.getByRole('alert')
      assert.match(alert.textContent ?? '', /Could not reach GitHub Releases/)
    })
  })
})

describe('isSafeAppReleaseUrl', () => {
  it('accepts only official anclav GitHub Release HTTPS URLs', () => {
    assert.equal(isSafeAppReleaseUrl('https://github.com/anclav-dev/anclav/releases/tag/v0.2.0'), true)
    assert.equal(isSafeAppReleaseUrl('https://github.com/anclav-dev/anclav/releases/tag/v0.2.0-rc.1+build.1'), true)
    for (const bad of [
      '',
      'https://github.com/anclav-dev/anclav/releases/',
      'https://github.com/anclav-dev/anclav/releases/.',
      'https://github.com/anclav-dev/anclav/releases//tag/v1',
      'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0/',
      'https://github.com/anclav-dev/anclav/releases/%2e%2e/issues',
      'https://github.com/anclav-dev/anclav/releases/.%2e/issues',
      'https://github.com/anclav-dev/anclav/releases/tag%2fv0.2.0',
      'https://github.com/anclav-dev/anclav/releases/@evil.com',
      'http://github.com/anclav-dev/anclav/releases/tag/v0.2.0',
      'https://github.com/other/anclav/releases/tag/v0.2.0',
      'https://github.com@evil.com/anclav-dev/anclav/releases/tag/v0.2.0',
      'https://github.com/anclav-dev/anclav/releases/../issues',
      'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0?x=1',
      'https://github.com/anclav-dev/anclav/releases/tag/v0.2.0#frag',
      'javascript:alert(1)',
    ]) {
      assert.equal(isSafeAppReleaseUrl(bad), false, `expected rejection: ${bad}`)
    }
  })
})
