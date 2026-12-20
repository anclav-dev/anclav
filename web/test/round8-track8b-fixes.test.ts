/* Regression tests for Round 8 Track 8B web findings:
   #1 (P1): ssh-exit-form / SshExitRows / NewProfileSshBox clear fromServerId,
            fromServerName, and stale routed-server state when editing host/port/user.
   #2 (P2): BulkImportDialog wipes plaintext text/parsed/checks/failure on close,
            ignores late checkProxyList callbacks, and blocks close/re-submit while saving.
   #3 (P2): use-new-profile resets creatingRef/creatingMode/committing on close and
            guards onCommitStart + finally with !isStale() against late aborted probes. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, userPress, waitFor } from './render.ts'
import { DRAWN_A, restoreNewProfileApi, setupNewProfileDefaults } from './new-profile-fixtures.ts'
import { ExitSection } from '../src/features/profile/ExitSection.tsx'
import { NewProfileDialog } from '../src/features/profiles/NewProfileDialog.tsx'
import { NewProfileSshBox } from '../src/features/profiles/NewProfileSshBox.tsx'
import {
  api, CoreError, type BulkImportResultView, type BulkParseView, type ProbeProxyProtocolResult,
  type ProfileDetail, type ProfileSummary, type ProxyCheckEvent, type SavedProxyView, type ServerView,
} from '../src/shared/api.ts'
import { BulkImportDialog } from '../src/shared/proxy-bulk-import.tsx'
import {
  applyServerPrefill, buildSshExitInput, emptySshExitForm, isSshExitFormValid, isSshHostKeyVerified,
  updateSshHost, updateSshPort, updateSshUser, type SshExitFormState,
} from '../src/shared/ssh-exit-form.ts'

const PROBED_KEY = {
  keyType: 'ssh-ed25519',
  hostKey: 'ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIHostAKey000000000000000000000000000000000',
  fingerprint: 'SHA256:HostAFingerprint01',
}

const SAMPLE_SERVER: ServerView = {
  id: 'srv-jump-1', name: 'eu-jump', host: '203.0.113.10', port: 2222, user: 'ubuntu', isRoot: false, profiles: [],
  ownKey: 'id_ed25519', publicKey: null, route: { kind: 'system', hasPassword: false }, autoStart: true,
  health: { state: 'checked', hop: null, reason: null, facts: null, problems: [] },
  usable: true, installable: true, hostKey: 'ssh-ed25519 SHA256:HostAFingerprint01',
}

const SAMPLE_PREFILL = {
  serverId: SAMPLE_SERVER.id, host: SAMPLE_SERVER.host, port: SAMPLE_SERVER.port,
  user: SAMPLE_SERVER.user, hostKey: PROBED_KEY.hostKey, fingerprint: PROBED_KEY.fingerprint,
}

const BULK_PARSED: BulkParseView = {
  entries: [{
    key: 'k1', lineNumber: 1, kind: 'socks5', endpoint: '1.2.3.4:1080',
    user: 'alice', hasPassword: true, alreadySaved: false,
  }],
  duplicates: 0, existingDuplicates: 0, invalid: [], truncated: 0,
}

const savedApi = {
  listProxies: api.listProxies, onProxyCheck: api.onProxyCheck, listServers: api.listServers,
  probeSshExitHostKey: api.probeSshExitHostKey, pickSshExitKeyFile: api.pickSshExitKeyFile,
  serverSshExitPrefill: api.serverSshExitPrefill, parseProxyList: api.parseProxyList,
  checkProxyList: api.checkProxyList, importProxyList: api.importProxyList,
  parseProxyLine: api.parseProxyLine, probeProxyProtocol: api.probeProxyProtocol, setExit: api.setExit,
}

afterEach(() => {
  Object.assign(api, savedApi)
  restoreNewProfileApi()
})

function sampleProfile(): ProfileDetail {
  const exitView = { kind: 'none', hasPassword: false }
  return {
    id: 'p-ssh', name: 'SSH Profile', state: 'stopped', location: 'local', exit: exitView.kind, exitView,
    exitPin: { mode: 'off' }, hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
    resources: { cores: 4, memoryMib: 4096, diskMib: 20480 }, sizes: DRAWN_A.sizes,
    stale: false, outdated: false, exitChanged: false, components: [], browserCap: 'ready',
    projects: 0, encrypted: false, ports: [],
  } as unknown as ProfileDetail
}

async function pickOption(label: string, optionName: string) {
  const trigger = screen.getByRole('combobox', { name: label })
  await act(async () => {
    fireEvent.pointerDown(trigger, { pointerType: 'mouse', button: 0 })
    fireEvent.mouseDown(trigger, { button: 0 })
    fireEvent.click(trigger)
  })
  await userPress(await screen.findByRole('option', { name: optionName }))
}

describe('Finding #1 (P1): SSH exit server prefill invalidation & stale routed state', () => {
  it('clears fromServerId and fromServerName when editing host, port, or user after applyServerPrefill', () => {
    const prefilled = applyServerPrefill(emptySshExitForm(), SAMPLE_PREFILL, 'eu-jump')

    assert.equal(prefilled.fromServerId, 'srv-jump-1')
    assert.equal(prefilled.fromServerName, 'eu-jump')
    assert.equal(isSshHostKeyVerified(prefilled), true)
    assert.equal(isSshExitFormValid(prefilled), true)

    // No-op edits preserve server binding.
    assert.equal(updateSshHost(prefilled, '203.0.113.10').fromServerId, 'srv-jump-1')
    assert.equal(updateSshPort(prefilled, '2222').fromServerId, 'srv-jump-1')
    assert.equal(updateSshUser(prefilled, 'ubuntu').fromServerId, 'srv-jump-1')

    // Host edit clears server binding AND invalidates host key.
    const editedHost = updateSshHost(prefilled, '198.51.100.5')
    assert.equal(editedHost.fromServerId, null)
    assert.equal(editedHost.fromServerName, null)
    assert.equal(isSshHostKeyVerified(editedHost), false)
    assert.equal(isSshExitFormValid(editedHost), false)
    assert.equal(buildSshExitInput(editedHost), null)

    // Port edit clears server binding AND invalidates host key.
    const editedPort = updateSshPort(prefilled, '22')
    assert.equal(editedPort.fromServerId, null)
    assert.equal(editedPort.fromServerName, null)
    assert.equal(isSshHostKeyVerified(editedPort), false)
    assert.equal(isSshExitFormValid(editedPort), false)

    // User edit clears server binding (re-requiring a key) while keeping host key for same host:port.
    const editedUser = updateSshUser(prefilled, 'root')
    assert.equal(editedUser.fromServerId, null)
    assert.equal(editedUser.fromServerName, null)
    assert.equal(isSshHostKeyVerified(editedUser), true)
    assert.equal(isSshExitFormValid(editedUser), false)
    assert.equal(buildSshExitInput(editedUser), null)

    // Prefill without a pinned host key still clears fromServerId when host/port becomes empty or invalid.
    const unpinned = applyServerPrefill(emptySshExitForm(), {
      serverId: 'srv-jump-1', host: '203.0.113.10', port: 2222, user: 'ubuntu', hostKey: null, fingerprint: null,
    }, 'eu-jump')
    assert.equal(updateSshHost(unpinned, '').fromServerId, null)
    assert.equal(updateSshPort(unpinned, 'bad').fromServerId, null)
  })

  it('SshExitRows clears server prefill on host/port/user edit and clears stale routed state on host/port edit', async () => {
    api.listProxies = async () => []
    api.onProxyCheck = () => () => {}
    api.listServers = async () => [SAMPLE_SERVER]
    api.serverSshExitPrefill = async () => SAMPLE_PREFILL
    api.probeSshExitHostKey = async () => {
      throw new CoreError({ kind: 'invalid', code: 'sshExitRouted', params: { server: 'srv-jump-1', name: 'eu-jump' } })
    }
    api.pickSshExitKeyFile = async () => { throw new Error('key file unreadable') }

    renderUi(h(ExitSection, { profile: sampleProfile(), onChange: () => {} }))
    await pickOption('Exit', 'SSH Proxy')
    const saveBtn = screen.getByRole('button', { name: 'Save' }) as HTMLButtonElement

    // Prefill from saved server, then edit User -> badge disappears and Save disables.
    await pickOption('Fill from saved server', 'eu-jump ubuntu@203.0.113.10:2222')
    assert.ok(await screen.findByText('A new key for tunnels only will be allowed on eu-jump'))
    assert.equal(saveBtn.disabled, false)
    fireEvent.change(screen.getByLabelText('User'), { target: { value: 'root' } })
    assert.equal(screen.queryByText('A new key for tunnels only will be allowed on eu-jump'), null)
    assert.equal(saveBtn.disabled, true)

    // Re-prefill, then trigger routed error -> edit Host -> subsequent unrelated error must not show stale Use button.
    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '203.0.113.10' } })
    await userClick(screen.getByRole('button', { name: 'Re-verify' }))
    assert.ok(await screen.findByRole('button', { name: /Use .*eu-jump/ }))

    fireEvent.change(screen.getByLabelText('Host'), { target: { value: '198.51.100.9' } })
    assert.equal(screen.queryByRole('button', { name: /Use .*eu-jump/ }), null)
    await userClick(screen.getByRole('button', { name: 'Load from file' }))
    assert.ok(await screen.findByText('key file unreadable'))
    assert.equal(screen.queryByRole('button', { name: /Use .*eu-jump/ }), null)
  })

  it('NewProfileSshBox clears server prefill on user edit and clears stale routed state on host/port edit', async () => {
    api.serverSshExitPrefill = async () => SAMPLE_PREFILL
    api.probeSshExitHostKey = async () => {
      throw new CoreError({ kind: 'invalid', code: 'sshExitRouted', params: { server: 'srv-jump-1', name: 'eu-jump' } })
    }
    api.pickSshExitKeyFile = async () => { throw new Error('picker cancelled') }

    function Host() {
      const [form, setForm] = useState<SshExitFormState>(() => emptySshExitForm())
      const [error, setError] = useState('')
      return h(NewProfileSshBox, { servers: [SAMPLE_SERVER], form, error, onChange: setForm, onError: setError })
    }

    renderUi(h(Host))
    await pickOption('Fill from saved server', 'eu-jump ubuntu@203.0.113.10:2222')
    assert.ok(await screen.findByText('A new key for tunnels only will be allowed on eu-jump'))

    fireEvent.change(screen.getByLabelText('User'), { target: { value: 'ops' } })
    assert.equal(screen.queryByText('A new key for tunnels only will be allowed on eu-jump'), null)

    await userClick(screen.getByRole('button', { name: 'Re-verify' }))
    assert.ok(await screen.findByRole('button', { name: /Use .*eu-jump/ }))

    fireEvent.change(screen.getByLabelText('Port'), { target: { value: '2200' } })
    assert.equal(screen.queryByRole('button', { name: /Use .*eu-jump/ }), null)
    await userClick(screen.getByRole('button', { name: 'Load from file' }))
    assert.ok(await screen.findByText('picker cancelled'))
    assert.equal(screen.queryByRole('button', { name: /Use .*eu-jump/ }), null)
  })
})

describe('Finding #2 (P2): BulkImportDialog close wipe, async race, and save lock', () => {
  it('wipes text/parsed/checks/failure on close and ignores late checkProxyList callbacks', async () => {
    api.onProxyCheck = () => () => {}
    api.parseProxyList = async () => BULK_PARSED
    const rejectChecks: ((err: unknown) => void)[] = []
    api.checkProxyList = () => new Promise<ProxyCheckEvent[]>((_resolve, reject) => {
      rejectChecks.push(reject)
    })

    function Host() {
      const [open, setOpen] = useState(true)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setOpen(true) }, 'Open bulk'),
        h(BulkImportDialog, { open, onOpenChange: setOpen, onImported: () => {} }),
      )
    }

    renderUi(h(Host))
    const textarea = screen.getByLabelText('Proxy list') as HTMLTextAreaElement
    fireEvent.change(textarea, { target: { value: 'socks5://alice:supersecret@1.2.3.4:1080' } })
    await userClick(screen.getByRole('button', { name: 'Check all' }))
    assert.ok(await screen.findByText('1.2.3.4:1080'))
    assert.ok(screen.getByText(/Checking 0 of 1/))
    assert.equal(rejectChecks.length, 1)

    // Close the dialog while checkProxyList is still in flight, then reopen.
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await userClick(await screen.findByRole('button', { name: 'Open bulk' }))

    const reopenedTextarea = await screen.findByLabelText('Proxy list') as HTMLTextAreaElement
    assert.equal(reopenedTextarea.value, '', 'closing must wipe plaintext proxy credentials')
    assert.equal(screen.queryByText('1.2.3.4:1080'), null, 'parsed list must be cleared on close')
    assert.equal(screen.queryByText(/Checking/), null, 'checking status must be cleared on close')

    // Late checkProxyList failure from the closed session must be completely ignored.
    await act(async () => {
      rejectChecks[0](new Error('late stale check failure'))
      await Promise.resolve()
    })
    assert.equal(screen.queryByText(/late stale check failure/), null, 'late check callback must not mutate state')
  })

  it('blocks closing and disables Cancel while saving, and ignores duplicate submit', async () => {
    api.onProxyCheck = () => () => {}
    api.parseProxyList = async () => BULK_PARSED
    api.checkProxyList = async () => [{
      id: 'k1', check: { ok: true, ip: '1.2.3.4', country: 'DE', rttMs: 25, checkedAt: 1 },
    }]
    let resolveImport!: (res: BulkImportResultView) => void
    let importCalls = 0
    api.importProxyList = () => {
      importCalls += 1
      return new Promise<BulkImportResultView>(resolve => { resolveImport = resolve })
    }

    const imported: SavedProxyView[][] = []
    const openEvents: boolean[] = []
    function Host() {
      const [open, setOpen] = useState(true)
      return h(BulkImportDialog, {
        open,
        onOpenChange: next => { openEvents.push(next); setOpen(next) },
        onImported: added => { imported.push(added) },
      })
    }

    renderUi(h(Host))
    fireEvent.change(screen.getByLabelText('Proxy list'), { target: { value: 'socks5://alice:pw@1.2.3.4:1080' } })
    await userClick(screen.getByRole('button', { name: 'Check all' }))
    const addBtn = await screen.findByRole('button', { name: 'Add working (1)' }) as HTMLButtonElement
    await waitFor(() => assert.equal(addBtn.disabled, false))

    await userClick(addBtn)
    assert.equal(importCalls, 1)

    // While saving: Cancel and Add working are disabled, Close button & Escape do not close dialog.
    const cancelBtn = screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement
    assert.equal(cancelBtn.disabled, true, 'Cancel must be disabled while saving')
    assert.equal(addBtn.disabled, true, 'Add button must be disabled while saving')
    await userClick(screen.getByRole('button', { name: 'Close' }))
    const dialog = screen.getByRole('dialog')
    await act(async () => { fireEvent.keyDown(dialog, { key: 'Escape', bubbles: true }) })
    assert.deepEqual(openEvents, [], 'closing must be ignored while saving is true')

    // Settling importProxyList notifies onImported and closes dialog.
    const saved: SavedProxyView = {
      id: 'px-added', kind: 'socks5', endpoint: '1.2.3.4:1080', user: 'alice',
      hasPassword: true, names: 'proxy', profileCount: 0, profiles: [],
    }
    await act(async () => {
      resolveImport({ added: [saved], skippedDuplicates: 0 })
      await Promise.resolve()
    })
    assert.equal(imported.length, 1)
    assert.deepEqual(openEvents, [false])
  })
})

describe('Finding #3 (P2): NewProfileDialog cancel-during-probe reopen & stale finally race', () => {
  it('re-enables Create buttons on reopen and prevents stale probe finally from clearing fresh creating lock', async () => {
    setupNewProfileDefaults()
    api.listProxies = async () => []
    const probeResolvers: ((res: ProbeProxyProtocolResult) => void)[] = []
    let resolveCreate!: (profile: ProfileSummary) => void
    let createCalls = 0
    api.parseProxyLine = async line => ({ endpoint: line.trim() })
    api.probeProxyProtocol = () => new Promise<ProbeProxyProtocolResult>(resolve => {
      probeResolvers.push(resolve)
    })
    api.createProfile = () => {
      createCalls += 1
      return new Promise<ProfileSummary>(resolve => { resolveCreate = resolve })
    }
    api.setExit = async () => sampleProfile()

    const createdIds: string[] = []
    function Host() {
      const [open, setOpen] = useState(true)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setOpen(true) }, 'Reopen dialog'),
        h(NewProfileDialog, { open, onOpenChange: setOpen, onCreated: id => { createdIds.push(id) } }),
      )
    }

    renderUi(h(Host))
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))

    // Session 1: start inline proxy probe, then Cancel while probe #1 is pending.
    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '203.0.113.44:8080' } })
    await userClick(screen.getByRole('button', { name: 'Create & Start' }))
    await waitFor(() => assert.equal(probeResolvers.length, 1))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))

    // Session 2: reopen while probe #1 is STILL pending — Create buttons must be enabled!
    await userClick(await screen.findByRole('button', { name: 'Reopen dialog' }))
    assert.ok(await screen.findByText('Auto (4 GB · 4 cores · 64 GB)'))
    const createBtn = screen.getByRole('button', { name: 'Create' }) as HTMLButtonElement
    const createStartBtn = screen.getByRole('button', { name: 'Create & Start' }) as HTMLButtonElement
    await waitFor(() => {
      assert.equal(createBtn.disabled, false, 'Create button must not stay stuck disabled on reopen')
      assert.equal(createStartBtn.disabled, false, 'Create & Start button must not stay stuck disabled on reopen')
    })

    // Start fresh submission #2 (probe #2 in flight).
    await pickOption('Network', 'Proxy (HTTP / SOCKS5)')
    fireEvent.change(screen.getByLabelText('Paste a proxy line'), { target: { value: '198.51.100.55:8080' } })
    await userClick(createStartBtn)
    await waitFor(() => assert.equal(probeResolvers.length, 2))
    assert.equal(createStartBtn.disabled, true)

    // NOW settle stale probe #1 while submission #2 is still probing!
    await act(async () => {
      probeResolvers[0]({ result: 'socks5', fromScheme: false })
      await Promise.resolve()
    })
    assert.equal(createCalls, 0, 'stale probe #1 must never reach createProfile')
    assert.equal(createStartBtn.disabled, true, 'stale probe finally must NOT unlock submission #2 creating state')
    assert.equal(createBtn.disabled, true, 'stale probe finally must NOT unlock Create button')
    assert.equal((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled, false)

    // Settle fresh probe #2 -> enters commit phase and creates profile cleanly.
    await act(async () => {
      probeResolvers[1]({ result: 'http', fromScheme: false })
      await Promise.resolve()
    })
    await waitFor(() => assert.equal(createCalls, 1))
    assert.equal((screen.getByRole('button', { name: 'Cancel' }) as HTMLButtonElement).disabled, true)

    await act(async () => {
      resolveCreate({
        id: 'p-fresh', name: 'Fresh', state: 'stopped', exit: 'none', projects: 0, browserCap: 'ready',
        hardware: { cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 },
      } as ProfileSummary)
      await Promise.resolve()
    })
    await waitFor(() => assert.deepEqual(createdIds, ['p-fresh']))
  })
})
