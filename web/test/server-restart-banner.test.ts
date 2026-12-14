/* Manual server-restart banner (ADR 0019, Phase 6): pluralization across
   locales, Start / Start them action, Dismiss action, and live `server-restarts`
   event updates in both Settings → Servers and ProfileHeader. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type ServerRestartNotice } from '../src/shared/api.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { ServerRestartBanner } from '../src/shared/server-restart-banner.tsx'
import {
  resetServerRestartsForTests,
  useServerRestartForProfile,
  useServerRestartForServer,
} from '../src/shared/server-restarts-store.ts'
import { ProfileHeader } from '../src/features/profile/ProfileHeader.tsx'

const noop = () => {}

const origServerRestarts = api.serverRestarts
const origStartServerWanted = api.startServerWanted
const origDismissServerRestart = api.dismissServerRestart
const origOnServerRestarts = api.onServerRestarts

afterEach(() => {
  api.serverRestarts = origServerRestarts
  api.startServerWanted = origStartServerWanted
  api.dismissServerRestart = origDismissServerRestart
  api.onServerRestarts = origOnServerRestarts
  setLangForTests('en')
  resetServerRestartsForTests()
})

function ServerProbe({ serverId }: { serverId: string }) {
  const notice = useServerRestartForServer(serverId)
  return notice ? h(ServerRestartBanner, { notice }) : null
}

function ProfileProbe({ profileId }: { profileId: string }) {
  const notice = useServerRestartForProfile(profileId)
  return notice ? h(ServerRestartBanner, { notice }) : null
}

describe('server restart banner', () => {
  it('renders singular and plural messages and button labels in English and Russian', () => {
    const one: ServerRestartNotice = { serverId: 's1', serverName: 'home-box', profileIds: ['p1'] }
    const view1 = renderUi(h(ServerRestartBanner, { notice: one }))
    assert.ok(screen.getByText('Server “home-box” restarted — 1 machine was running.'))
    assert.ok(screen.getByRole('button', { name: 'Start' }))
    assert.ok(screen.getByRole('button', { name: 'Dismiss' }))
    view1.unmount()

    const three: ServerRestartNotice = { serverId: 's1', serverName: 'home-box', profileIds: ['p1', 'p2', 'p3'] }
    const view3 = renderUi(h(ServerRestartBanner, { notice: three }))
    assert.ok(screen.getByText('Server “home-box” restarted — 3 machines were running.'))
    assert.ok(screen.getByRole('button', { name: 'Start them' }))
    view3.unmount()

    setLangForTests('ru', ru)
    const ru1 = renderUi(h(ServerRestartBanner, { notice: one }))
    assert.ok(screen.getByText('Сервер «home-box» перезагрузился — работала 1 машина.'))
    assert.ok(screen.getByRole('button', { name: 'Запустить' }))
    assert.ok(screen.getByRole('button', { name: 'Скрыть' }))
    ru1.unmount()

    const ru2 = renderUi(h(ServerRestartBanner, {
      notice: { serverId: 's1', serverName: 'home-box', profileIds: ['p1', 'p2'] },
    }))
    assert.ok(screen.getByText('Сервер «home-box» перезагрузился — работали 2 машины.'))
    assert.ok(screen.getByRole('button', { name: 'Запустить их' }))
    ru2.unmount()

    const ru5 = renderUi(h(ServerRestartBanner, {
      notice: { serverId: 's1', serverName: 'home-box', profileIds: ['p1', 'p2', 'p3', 'p4', 'p5'] },
    }))
    assert.ok(screen.getByText('Сервер «home-box» перезагрузился — работало 5 машин.'))
    ru5.unmount()
  })

  it('starts wanted profiles and clears the banner on click', async () => {
    const started: string[] = []
    api.serverRestarts = async () => [{ serverId: 's1', serverName: 'home-box', profileIds: ['p1', 'p2'] }]
    api.onServerRestarts = () => () => {}
    api.startServerWanted = async serverId => {
      started.push(serverId)
      return []
    }

    renderUi(h(ServerProbe, { serverId: 's1' }))
    await waitFor(() => assert.ok(screen.getByText('Server “home-box” restarted — 2 machines were running.')))

    await userClick(screen.getByRole('button', { name: 'Start them' }))
    await waitFor(() => assert.equal(screen.queryByRole('alert'), null))
    assert.deepEqual(started, ['s1'])
  })

  it('dismisses the banner on click', async () => {
    const dismissed: string[] = []
    api.serverRestarts = async () => [{ serverId: 's1', serverName: 'home-box', profileIds: ['p1'] }]
    api.onServerRestarts = () => () => {}
    api.dismissServerRestart = async serverId => {
      dismissed.push(serverId)
      return []
    }

    renderUi(h(ProfileProbe, { profileId: 'p1' }))
    await waitFor(() => assert.ok(screen.getByText('Server “home-box” restarted — 1 machine was running.')))

    await userClick(screen.getByRole('button', { name: 'Dismiss' }))
    await waitFor(() => assert.equal(screen.queryByRole('alert'), null))
    assert.deepEqual(dismissed, ['s1'])
  })

  it('updates live from server-restarts events in ProfileHeader', async () => {
    let emit: ((notices: ServerRestartNotice[]) => void) | null = null
    api.serverRestarts = async () => []
    api.onServerRestarts = listener => {
      emit = listener
      return () => { emit = null }
    }

    const profile = await api.getProfile('personal')
    renderUi(h(ProfileHeader, { profile, onChange: noop, onTerminal: noop, onBrowser: noop, onNetwork: noop, onDeleted: noop }))
    assert.equal(screen.queryByText(/restarted —/), null)

    act(() => {
      emit?.([{ serverId: 's1', serverName: 'home-box', profileIds: [profile.id, 'other'] }])
    })
    await waitFor(() => assert.ok(screen.getByText('Server “home-box” restarted — 2 machines were running.')))

    // When the other profile starts individually, count updates to 1 and button becomes "Start".
    act(() => {
      emit?.([{ serverId: 's1', serverName: 'home-box', profileIds: [profile.id] }])
    })
    await waitFor(() => assert.ok(screen.getByText('Server “home-box” restarted — 1 machine was running.')))

    // When this profile is pruned from the notice, the banner disappears.
    act(() => {
      emit?.([])
    })
    await waitFor(() => assert.equal(screen.queryByText(/restarted —/), null))
  })

  it('ignores stale initial fetch after a newer event or unmount', async () => {
    let resolveInitial: ((notices: ServerRestartNotice[]) => void) | null = null
    let emit: ((notices: ServerRestartNotice[]) => void) | null = null
    api.serverRestarts = () => new Promise(resolve => { resolveInitial = resolve })
    api.onServerRestarts = listener => {
      emit = listener
      return () => { emit = null }
    }

    const view = renderUi(h(ServerProbe, { serverId: 's1' }))
    // Live event arrives before initial fetch resolves (e.g. cleared to empty).
    act(() => {
      emit?.([{ serverId: 's1', serverName: 'home-box', profileIds: ['p2'] }])
    })
    await waitFor(() => assert.ok(screen.getByText('Server “home-box” restarted — 1 machine was running.')))

    // Stale initial fetch resolves with an older 2-machine snapshot: must be ignored.
    await act(async () => {
      resolveInitial?.([{ serverId: 's1', serverName: 'home-box', profileIds: ['p1', 'p2'] }])
      await Promise.resolve()
    })
    assert.ok(screen.getByText('Server “home-box” restarted — 1 machine was running.'))

    // Unmounting clears cached notices so remounting starts clean until fetched.
    view.unmount()
    api.serverRestarts = () => new Promise(() => {})
    renderUi(h(ServerProbe, { serverId: 's1' }))
    assert.equal(screen.queryByRole('alert'), null)
  })
})
