/* Quit confirmation modal, Launch at login, auto-update component toggles,
   and configurable connection log size limit selector. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { QuitGuard } from '../src/app/QuitGuard.tsx'
import { shouldIgnoreQuitShortcut } from '../src/app/win-engine-diagnostics.ts'
import { AboutSettings, GeneralSettings } from '../src/features/settings/components/AppSections.tsx'
import { PrivacySettings } from '../src/features/settings/components/SystemSections.tsx'
import { api, type AppSettings, type QuitRequestInfo } from '../src/shared/api.ts'
import { refreshProfiles } from '../src/shared/profiles-store.ts'

const saved = {
  listProfiles: api.listProfiles,
  onQuitRequested: api.onQuitRequested,
  confirmAppQuit: api.confirmAppQuit,
  cancelAppQuit: api.cancelAppQuit,
  setLaunchAtLogin: api.setLaunchAtLogin,
  setAutoUpdateComponents: api.setAutoUpdateComponents,
  setLogFileMib: api.setLogFileMib,
}

const savedUa = Object.getOwnPropertyDescriptor(navigator, 'userAgent')

afterEach(() => {
  Object.assign(api, saved)
  if (savedUa) Object.defineProperty(navigator, 'userAgent', savedUa)
  else delete (navigator as { userAgent?: string }).userAgent
})

function sampleSettings(over: Partial<AppSettings> = {}): AppSettings {
  return {
    image: null,
    oldImages: { count: 0, bytes: 0, removeOnImport: true },
    idle: {
      stop: false,
      stopMinutes: 30,
      giveBackMemory: true,
      browserSleep: false,
      browserSleepMinutes: 15,
      tabDiscard: false,
      tabDiscardMinutes: 10,
      batteryShorterIdle: false,
      batteryStopMinutes: 10,
      lowBatteryStopPercent: 15,
    },
    updateHarnesses: true,
    menuBarIcon: true,
    toolAskAlert: 'notify',
    launchAtLogin: false,
    autoUpdateImages: false,
    autoUpdateServerParts: false,
    ssh: { writeConfig: false, configPath: '~/.ssh/config', includeLine: 'Include ~/.anclav/ssh_config' },
    privacy: { keepDays: 7, usedMib: 1.5, fileMib: 5, stripUploadMetadata: false },
    about: { version: '0.3.9', build: 'test' },
    ...over,
  }
}

describe('QuitGuard modal', () => {
  it('offers Cancel, Quit & stop machines, and Quit when local machines are running', async () => {
    let fire: (info: QuitRequestInfo) => void = () => {}
    const confirmed: boolean[] = []
    let cancelled = 0
    api.onQuitRequested = listener => {
      fire = listener
      return () => {}
    }
    api.confirmAppQuit = stop => {
      confirmed.push(stop)
      return new Promise(() => {})
    }
    api.cancelAppQuit = () => {
      cancelled += 1
      return Promise.resolve()
    }

    renderUi(h(QuitGuard))
    assert.equal(screen.queryByText('Quit anclav?'), null)

    await act(async () => { fire({ runningLocal: 2, runningRemote: 0, openBrowsers: 1 }) })
    assert.ok(await screen.findByText('Quit anclav?'))
    assert.ok(screen.getByText(/2 local machines are running/))
    assert.ok(screen.getByRole('button', { name: 'Cancel' }))
    assert.ok(screen.getByRole('button', { name: 'Quit & stop machines' }))
    assert.ok(screen.getByRole('button', { name: 'Quit' }))

    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await waitFor(() => assert.equal(screen.queryByText('Quit anclav?'), null))
    assert.equal(cancelled, 1)

    await act(async () => { fire({ runningLocal: 1, runningRemote: 0, openBrowsers: 0 }) })
    await userClick(await screen.findByRole('button', { name: 'Quit & stop machines' }))
    assert.deepEqual(confirmed, [true])
    assert.ok(screen.getByText('Stopping machines…'))

    // A second quit-requested event arriving while machines are stopping must
    // NOT reset the stopping state or re-enable premature exit.
    await act(async () => { fire({ runningLocal: 1, runningRemote: 0, openBrowsers: 0 }) })
    assert.ok(screen.getByText('Stopping machines…'))
    assert.equal((screen.getByRole('button', { name: 'Quit' }) as HTMLButtonElement).disabled, true)
    assert.deepEqual(confirmed, [true])
  })

  it('omits Quit & stop machines when no local machines are running and notes remote servers', async () => {
    let fire: (info: QuitRequestInfo) => void = () => {}
    const confirmed: boolean[] = []
    api.onQuitRequested = listener => {
      fire = listener
      return () => {}
    }
    api.confirmAppQuit = stop => {
      confirmed.push(stop)
      return Promise.resolve()
    }

    renderUi(h(QuitGuard))
    await act(async () => { fire({ runningLocal: 0, runningRemote: 2, openBrowsers: 0 }) })
    assert.ok(await screen.findByText('Open terminals and browser views will close. Remote machines stay running on their servers.'))
    assert.equal(screen.queryByRole('button', { name: 'Quit & stop machines' }), null)

    await userClick(screen.getByRole('button', { name: 'Quit' }))
    assert.deepEqual(confirmed, [false])
  })

  it('uses physical KeyQ on Windows/Linux, skips terminal/input focus, and quits directly when 0 machines are active', async () => {
    const xterm = document.createElement('div')
    xterm.className = 'xterm'
    const helper = document.createElement('textarea')
    helper.className = 'xterm-helper-textarea'
    xterm.appendChild(helper)
    const input = document.createElement('input')
    const button = document.createElement('button')
    assert.equal(shouldIgnoreQuitShortcut(helper), true)
    assert.equal(shouldIgnoreQuitShortcut(xterm), true)
    assert.equal(shouldIgnoreQuitShortcut(input), true)
    assert.equal(shouldIgnoreQuitShortcut(button), false)

    Object.defineProperty(navigator, 'userAgent', {
      value: 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) Edg/131.0.0.0',
      configurable: true,
    })
    const confirmed: boolean[] = []
    let listed = false
    api.listProfiles = async () => {
      listed = true
      return []
    }
    api.confirmAppQuit = stop => {
      confirmed.push(stop)
      return Promise.resolve()
    }

    renderUi(h('div', null, h(QuitGuard), h('div', { className: 'xterm' }, h('textarea', { className: 'xterm-helper-textarea' }))))
    await act(async () => { refreshProfiles() })
    await waitFor(() => assert.equal(listed, true))
    await act(async () => { await new Promise<void>(resolve => { setTimeout(resolve, 0) }) })

    // Ctrl+Q inside xterm helper textarea must never hijack terminal XON.
    const termTextarea = document.querySelector('textarea.xterm-helper-textarea') as HTMLTextAreaElement
    termTextarea.focus()
    termTextarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'й', code: 'KeyQ', ctrlKey: true, bubbles: true, cancelable: true }))
    assert.deepEqual(confirmed, [])
    assert.equal(screen.queryByText('Quit anclav?'), null)

    // Ctrl+KeyQ outside inputs/terminal (even on Cyrillic layout where key is 'й') exits immediately on 0 active machines.
    termTextarea.blur()
    await act(async () => {
      window.dispatchEvent(new KeyboardEvent('keydown', { key: 'й', code: 'KeyQ', ctrlKey: true, bubbles: true, cancelable: true }))
    })
    await waitFor(() => assert.deepEqual(confirmed, [false]))
    assert.equal(screen.queryByText('Quit anclav?'), null)
  })
})

describe('Settings: autostart, auto-update components, and log size limit', () => {
  it('toggles Launch anclav at login in GeneralSettings', async () => {
    const calls: boolean[] = []
    let latest = sampleSettings({ launchAtLogin: false })
    api.setLaunchAtLogin = async on => {
      calls.push(on)
      latest = sampleSettings({ launchAtLogin: on })
      return latest
    }

    renderUi(h(GeneralSettings, { value: latest, onChange: next => { latest = next } }))
    const toggle = screen.getByRole('switch', { name: 'Launch anclav at login' })
    assert.equal(toggle.getAttribute('aria-checked'), 'false')
    await userClick(toggle)
    await waitFor(() => assert.deepEqual(calls, [true]))
  })

  it('toggles guest image and server part auto-update switches in AboutSettings', async () => {
    const calls: Array<{ images?: boolean; serverParts?: boolean }> = []
    api.setAutoUpdateComponents = async opts => {
      calls.push(opts)
      return sampleSettings({
        autoUpdateImages: opts.images ?? false,
        autoUpdateServerParts: opts.serverParts ?? false,
      })
    }

    renderUi(h(AboutSettings, {
      value: { version: '0.3.9', build: 'test' },
      autoUpdateImages: false,
      autoUpdateServerParts: false,
    }))
    await userClick(screen.getByRole('switch', { name: 'Auto-update guest images' }))
    await userClick(screen.getByRole('switch', { name: 'Auto-update server parts' }))
    await waitFor(() => assert.deepEqual(calls, [{ images: true }, { serverParts: true }]))
  })

  it('renders Log size limit as a configurable combobox in PrivacySettings', () => {
    renderUi(h(PrivacySettings, {
      value: { keepDays: 7, usedMib: 2, fileMib: 25, stripUploadMetadata: false },
      onChange: () => {},
    }))
    const select = screen.getByRole('combobox', { name: 'Log size limit' })
    assert.ok(select)
    assert.ok(select.textContent?.includes('per machine'))
  })
})
