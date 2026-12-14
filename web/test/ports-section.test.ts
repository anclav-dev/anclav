/* PortsSection: one-way host port bridge rows, Open/Pin/Close actions,
   address copy, and live `onPorts` event updates (ADR 0023). */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { act, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { api, type PortsChanged, type PortView, type ProfileDetail } from '../src/shared/api.ts'
import { clipboard } from '../src/shared/ui/context-menu.tsx'
import { PortsSection } from '../src/features/profile/PortsSection.tsx'

function sampleProfile(overrides: Partial<ProfileDetail> = {}): ProfileDetail {
  return {
    id: 'work',
    name: 'Work',
    state: 'running',
    exit: 'none',
    hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    projects: 0,
    browserCap: 'notInstalled',
    sshAlias: 'anclav-work',
    sshConfigEnabled: true,
    location: 'local',
    encrypted: false,
    hostBuildEnabled: false,
    exitPin: { mode: 'off' },
    components: [],
    stale: false,
    exitChanged: false,
    outdated: false,
    device: {
      hostname: 'debian-1a2b',
      user: 'dev',
      cpu: 'neoverse-n1',
      timezone: 'UTC',
      locale: 'en_US.UTF-8',
      mac: '52:54:00:01:02:03',
      machineId: '0123456789abcdef0123456789abcdef',
      diskSerial: 'disk001',
    },
    resources: { cores: 4, memoryMib: 4096, diskMib: 65536 },
    exitView: { kind: 'none', hasPassword: false },
    privacy: { presets: [], blocked: [] },
    sizes: {
      maxCores: 8,
      minMemoryMib: 512,
      maxMemoryMib: 16384,
      comfortableMemoryMib: 8192,
      minDiskMib: 8192,
      comfortableDiskMib: 65536,
      maxDiskMib: 131072,
    },
    ports: [],
    ...overrides,
  }
}

describe('PortsSection', () => {
  it('stays hidden when no ports are listening or pinned, and on server profiles', () => {
    const empty = renderUi(h(PortsSection, { profile: sampleProfile({ ports: [] }), running: true }))
    assert.equal(empty.container.textContent, '')

    const remote = renderUi(h(PortsSection, {
      profile: sampleProfile({
        location: 'server',
        ports: [{ guestPort: 5173, process: 'vite', hostPort: 5173, pinned: true, listening: true }],
      }),
      running: true,
    }))
    assert.equal(remote.container.textContent, '')
  })

  it('opens, pins, closes, and copies forwarded ports', async () => {
    const origOpen = api.openForwardedPort
    const origPin = api.setPortPinned
    const origClose = api.portClose
    const origWrite = clipboard.write

    const opened: Array<[string, number]> = []
    const pinnedCalls: Array<[string, number, boolean]> = []
    const closed: Array<[string, number]> = []
    const copied: string[] = []

    const initial: PortView[] = [
      { guestPort: 5173, process: 'vite', hostPort: 5173, pinned: true, listening: true },
      { guestPort: 8000, process: 'python3', hostPort: 8000, pinned: false, listening: true },
      { guestPort: 3000, process: '', pinned: true, listening: false },
    ]

    api.openForwardedPort = (id, port) => {
      opened.push([id, port])
      return Promise.resolve(port)
    }
    api.setPortPinned = (id, port, pin) => {
      pinnedCalls.push([id, port, pin])
      return Promise.resolve(initial.map(r => (r.guestPort === port ? { ...r, pinned: pin } : r)))
    }
    api.portClose = (id, port) => {
      closed.push([id, port])
      return Promise.resolve()
    }
    clipboard.write = text => {
      copied.push(text)
      return Promise.resolve()
    }

    try {
      renderUi(h(PortsSection, { profile: sampleProfile({ ports: initial }), running: true }))
      assert.ok(screen.getByText('Servers in machine'))
      assert.ok(screen.getByText(':5173'))
      assert.ok(screen.getByText('vite'))
      assert.ok(screen.getByText(':8000'))
      assert.ok(screen.getByText('python3'))
      assert.ok(screen.getByText(':3000'))
      assert.ok(screen.getByText('Not listening'))
      assert.equal(screen.getAllByText('Active').length, 2)
      assert.ok(screen.getByText(/One-way bridge/))

      // Offline pinned port (:3000) keeps Open disabled.
      const openButtons = screen.getAllByRole('button', { name: 'Open' })
      assert.equal(openButtons.length, 3)
      assert.equal((openButtons[2] as HTMLButtonElement).disabled, true)

      // Copy 127.0.0.1:5173 badge.
      await userClick(screen.getByRole('button', { name: 'Copy 127.0.0.1:5173' }))
      await waitFor(() => assert.deepEqual(copied, ['http://127.0.0.1:5173']))

      // Open first row (:5173).
      await userClick(openButtons[0])
      await waitFor(() => assert.deepEqual(opened, [['work', 5173]]))

      // Only the unpinned forwarded port (:8000) shows a Close button.
      const closeButtons = screen.getAllByRole('button', { name: 'Close' })
      assert.equal(closeButtons.length, 1)
      await userClick(closeButtons[0])
      await waitFor(() => assert.deepEqual(closed, [['work', 8000]]))

      // Pin the unpinned port (:8000), and verify pinned rows expose Unpin label.
      assert.equal(screen.getAllByRole('button', { name: 'Unpin' }).length, 2)
      await userClick(screen.getByRole('button', { name: 'Pin' }))
      await waitFor(() => assert.deepEqual(pinnedCalls, [['work', 8000, true]]))
    } finally {
      api.openForwardedPort = origOpen
      api.setPortPinned = origPin
      api.portClose = origClose
      clipboard.write = origWrite
    }
  })

  it('hides Active badge and address when machine is stopped even if stale hostPort is present', () => {
    renderUi(h(PortsSection, {
      profile: sampleProfile({
        state: 'stopped',
        ports: [{ guestPort: 5173, process: 'vite', hostPort: 5173, pinned: true, listening: true }],
      }),
      running: false,
    }))
    assert.ok(screen.getByText(':5173'))
    assert.equal(screen.queryByText('Active'), null)
    assert.equal(screen.queryByText('127.0.0.1:5173'), null)
    assert.equal(screen.queryByRole('button', { name: 'Close' }), null)
    assert.ok(screen.getByRole('button', { name: 'Unpin' }))
  })

  it('updates live when onPorts emits changes', async () => {
    const origOnPorts = api.onPorts
    let emit: ((change: PortsChanged) => void) | null = null
    api.onPorts = listener => {
      emit = listener
      return () => { emit = null }
    }
    try {
      renderUi(h(PortsSection, { profile: sampleProfile({ ports: [] }), running: true }))
      assert.equal(screen.queryByText('Servers in machine'), null)

      await act(() => {
        emit?.({
          id: 'work',
          ports: [{ guestPort: 3000, process: 'node', pinned: false, listening: true }],
        })
      })
      await waitFor(() => assert.ok(screen.getByText(':3000')))
      assert.ok(screen.getByText('node'))

      await act(() => {
        emit?.({ id: 'work', ports: [] })
      })
      await waitFor(() => assert.equal(screen.queryByText('Servers in machine'), null))
    } finally {
      api.onPorts = origOnPorts
    }
  })
})
