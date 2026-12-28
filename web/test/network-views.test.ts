/* Paginated inline cards and full-workspace filtered views for «Agent access»
   and «Connection log» on the profile Network tab (`AgentAccessSection.tsx`,
   `AgentAccessFullView.tsx`, `ConnectionLog.tsx`, `ConnectionsFullView.tsx`,
   `NetworkSection.tsx`, `network-views-model.ts`). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor, within } from './render.ts'
import { api, type ConnectionRow, type ExitReach, type ReachHost } from '../src/shared/api.ts'
import { AgentAccessFullView } from '../src/features/profile/AgentAccessFullView.tsx'
import { AgentAccessSection } from '../src/features/profile/AgentAccessSection.tsx'
import { ConnectionLogSection } from '../src/features/profile/ConnectionLog.tsx'
import { ConnectionsFullView } from '../src/features/profile/ConnectionsFullView.tsx'
import { NetworkSection } from '../src/features/profile/NetworkSection.tsx'
import {
  ALL_PROVIDERS, connectionCounts, filterConnections, filterReachHosts, reachCounts, reachProviders,
} from '../src/features/profile/network-views-model.ts'

const NOW = 1_765_000_000

const saved = {
  exitReach: api.exitReach,
  onExitReach: api.onExitReach,
  listConnections: api.listConnections,
  onConnections: api.onConnections,
}

afterEach(() => {
  Object.assign(api, saved)
})

const reachHost = (
  host: string,
  outcome: ReachHost['outcome'] = 'open',
  harness = 'claude-code',
  detail?: string,
): ReachHost => ({ host, port: 443, outcome, harnesses: [harness], endpoints: [], detail })

const connRow = (
  i: number,
  host: string,
  verdict: ConnectionRow['verdict'] = 'allowed',
  extra: Partial<ConnectionRow> = {},
): ConnectionRow => ({
  at: NOW - i * 10,
  host,
  port: 443,
  bytes: verdict === 'allowed' ? 1024 : 0,
  verdict,
  ...extra,
})

describe('network views pure filtering helpers', () => {
  it('filters agent hosts by status, provider, and search query', () => {
    const hosts: ReachHost[] = [
      reachHost('api.anthropic.com', 'refused', 'claude-code', 'proxy answered 2'),
      reachHost('claude.ai', 'open', 'claude-code'),
      reachHost('api.openai.com', 'timedOut', 'codex'),
      reachHost('chatgpt.com', 'open', 'codex'),
    ]

    assert.deepEqual(reachCounts(hosts), { all: 4, reachable: 2, unreachable: 2 })
    assert.deepEqual(reachProviders(hosts), [
      { id: 'claude-code', label: 'Claude Code' },
      { id: 'codex', label: 'Codex CLI' },
    ])

    assert.deepEqual(
      filterReachHosts(hosts, { query: '', status: 'reachable', provider: ALL_PROVIDERS, exit: 'socks5' }).map(x => x.host),
      ['claude.ai', 'chatgpt.com'],
    )
    assert.deepEqual(
      filterReachHosts(hosts, { query: '', status: 'unreachable', provider: 'codex', exit: 'socks5' }).map(x => x.host),
      ['api.openai.com'],
    )
    assert.deepEqual(
      filterReachHosts(hosts, { query: 'answered 2', status: 'all', provider: ALL_PROVIDERS, exit: 'socks5' }).map(x => x.host),
      ['api.anthropic.com'],
    )
  })

  it('counts and filters grouped connections by verdict and search query', () => {
    const groups = [
      { row: connRow(1, 'api.anthropic.com', 'allowed'), count: 1 },
      { row: connRow(2, 'statsig.anthropic.com', 'refused', { why: 'blockedByPreset', preset: 'Claude Code' }), count: 3 },
      { row: connRow(3, 'api.openai.com', 'failed', { why: 'proxyUnreachable' }), count: 1 },
    ]

    assert.deepEqual(connectionCounts(groups), { all: 3, allowed: 1, blocked: 2 })
    assert.deepEqual(
      filterConnections(groups, { query: '', status: 'allowed' }).map(g => g.row.host),
      ['api.anthropic.com'],
    )
    assert.deepEqual(
      filterConnections(groups, { query: '', status: 'blocked' }).map(g => g.row.host),
      ['statsig.anthropic.com', 'api.openai.com'],
    )
    assert.deepEqual(
      filterConnections(groups, { query: 'claude code', status: 'all' }).map(g => g.row.host),
      ['statsig.anthropic.com'],
    )
  })
})

describe('AgentAccessSection inline pagination and expansion', () => {
  it('paginates inline hosts at 10 rows per page and opens full view via View all and summary row', async () => {
    const hosts = Array.from({ length: 13 }, (_, i) =>
      reachHost(`host-${i + 1}.example.com`, i % 2 === 0 ? 'open' : 'refused', i < 6 ? 'claude-code' : 'codex'),
    )
    const reach: ExitReach = { state: 'checked', at: NOW, hosts }
    api.exitReach = () => Promise.resolve(reach)
    api.onExitReach = () => () => {}

    const profile = await api.getProfile('personal')
    let opened = 0
    renderUi(h(AgentAccessSection, {
      profile: { ...profile, exitView: { kind: 'socks5', hasPassword: true } },
      onOpenAll: () => { opened += 1 },
    }))

    await waitFor(() => assert.ok(screen.getByText('1–10 / 13')))
    assert.ok(screen.getByText('host-1.example.com'))
    assert.ok(screen.getByText('host-10.example.com'))
    assert.equal(screen.queryByText('host-11.example.com'), null)

    await userClick(screen.getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('11–13 / 13'))
    assert.ok(screen.getByText('host-11.example.com'))
    assert.ok(screen.getByText('host-13.example.com'))
    assert.equal(screen.queryByText('host-1.example.com'), null)

    await userClick(screen.getByRole('button', { name: 'View all' }))
    assert.equal(opened, 1)

    await userClick(screen.getByRole('button', { name: /Last check/ }))
    assert.equal(opened, 2)
  })

  it('hides pagination when 10 or fewer hosts are checked', async () => {
    const hosts = Array.from({ length: 10 }, (_, i) => reachHost(`small-${i + 1}.example.com`, 'open'))
    api.exitReach = () => Promise.resolve({ state: 'checked', at: NOW, hosts })
    api.onExitReach = () => () => {}

    const profile = await api.getProfile('personal')
    renderUi(h(AgentAccessSection, { profile }))

    await waitFor(() => assert.ok(screen.getByText('small-10.example.com')))
    assert.equal(screen.queryByRole('navigation', { name: 'Agent access pages' }), null)
  })
})

describe('AgentAccessFullView filtering, pagination, and empty states', () => {
  it('filters by search, status, and provider, resets empty filter state, and paginates past 10 rows', async () => {
    const hosts: ReachHost[] = Array.from({ length: 14 }, (_, i) => reachHost(
      `svc-${String(i + 1).padStart(2, '0')}.example.com`,
      i < 8 ? 'open' : 'refused',
      i < 7 ? 'claude-code' : 'codex',
      i === 13 ? 'blocked by upstream policy' : undefined,
    ))
    api.exitReach = () => Promise.resolve({ state: 'checked', at: NOW, hosts })
    api.onExitReach = () => () => {}

    const profile = await api.getProfile('personal')
    let backCalls = 0
    renderUi(h(AgentAccessFullView, {
      profile: { ...profile, exitView: { kind: 'socks5', hasPassword: true } },
      onClose: () => { backCalls += 1 },
    }))

    await waitFor(() => assert.ok(screen.getByText('1–10 / 14')))
    assert.ok(screen.getByText('svc-01.example.com'))
    assert.equal(screen.queryByText('svc-14.example.com'), null)

    // Page 2 shows rows 11..14.
    await userClick(screen.getByRole('button', { name: 'Page 2' }))
    assert.ok(screen.getByText('11–14 / 14'))
    assert.ok(screen.getByText('svc-14.example.com'))
    assert.ok(screen.getByText('blocked by upstream policy'))

    // Status filter pills show live counts and narrow rows cleanly.
    const statusGroup = screen.getByRole('group', { name: 'Filter by status' })
    const unreachableBtn = within(statusGroup).getByRole('button', { name: /Unreachable/ })
    assert.match(unreachableBtn.textContent ?? '', /6/)
    await userClick(unreachableBtn)
    assert.ok(screen.getByText('svc-09.example.com'))
    assert.equal(screen.queryByText('svc-01.example.com'), null)

    // Search filter with no match shows empty filter state and Reset filters recovers.
    const search = screen.getByLabelText('Filter hosts')
    fireEvent.change(search, { target: { value: 'nonexistent-domain' } })
    assert.ok(screen.getByText('No hosts match the current filters.'))

    await userClick(screen.getByRole('button', { name: 'Reset filters' }))
    assert.ok(screen.getByText('1–10 / 14'))

    // Search by detail text finds svc-14.
    fireEvent.change(search, { target: { value: 'upstream policy' } })
    assert.ok(screen.getByText('svc-14.example.com'))
    assert.equal(screen.queryByText('svc-01.example.com'), null)

    await userClick(screen.getByRole('button', { name: 'Close' }))
    assert.equal(backCalls, 1)
    // Esc closes the full view while it is the top panel.
    await act(async () => { window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
    assert.equal(backCalls, 2)
  })
})

describe('ConnectionLogSection and ConnectionsFullView', () => {
  it('paginates inline connections at 10 rows per page and opens full view', async () => {
    const rows = Array.from({ length: 12 }, (_, i) => connRow(i, `conn-${i + 1}.example.com`, i === 0 ? 'refused' : 'allowed', {
      why: i === 0 ? 'blockedByUser' : undefined,
    }))
    api.listConnections = () => Promise.resolve(rows)
    api.onConnections = () => () => {}

    let opened = 0
    renderUi(h(ConnectionLogSection, { profileId: 'personal', onOpenAll: () => { opened += 1 } }))

    await waitFor(() => assert.ok(screen.getByText('1–10 / 12')))
    assert.ok(screen.getByText('conn-1.example.com:443'))
    assert.equal(screen.queryByText('conn-11.example.com:443'), null)

    await userClick(screen.getByRole('button', { name: 'Next page' }))
    assert.ok(screen.getByText('11–12 / 12'))
    assert.ok(screen.getByText('conn-11.example.com:443'))

    await userClick(screen.getByRole('button', { name: 'View all' }))
    assert.equal(opened, 1)
  })

  it('filters full-workspace connections by status and search, handles empty state, and paginates past 10 rows', async () => {
    const rows: ConnectionRow[] = Array.from({ length: 13 }, (_, i) => connRow(
      i,
      `net-${String(i + 1).padStart(2, '0')}.example.com`,
      i < 10 ? 'allowed' : i === 10 ? 'refused' : 'failed',
      i === 10 ? { why: 'blockedByPreset', preset: 'Claude Code' } : i > 10 ? { why: 'proxyUnreachable' } : {},
    ))
    api.listConnections = () => Promise.resolve(rows)
    api.onConnections = () => () => {}

    renderUi(h(ConnectionsFullView, { profileId: 'personal', onClose: () => {} }))

    await waitFor(() => assert.ok(screen.getByText('1–10 / 13')))
    assert.ok(screen.getByText('net-01.example.com:443'))
    assert.equal(screen.queryByText('net-11.example.com:443'), null)

    const statusGroup = screen.getByRole('group', { name: 'Filter by status' })
    const blockedBtn = within(statusGroup).getByRole('button', { name: /Blocked/ })
    assert.match(blockedBtn.textContent ?? '', /3/)
    await userClick(blockedBtn)
    assert.ok(screen.getByText('net-11.example.com:443'))
    assert.ok(screen.getByText('net-12.example.com:443'))
    assert.equal(screen.queryByText('net-01.example.com:443'), null)

    const search = screen.getByLabelText('Filter connections')
    fireEvent.change(search, { target: { value: 'does-not-exist' } })
    assert.ok(screen.getByText('No connections match the current filters.'))

    await userClick(screen.getByRole('button', { name: 'Reset filters' }))
    assert.ok(screen.getByText('1–10 / 13'))
  })

  it('renders empty state when there are no connections yet', async () => {
    api.listConnections = () => Promise.resolve([])
    api.onConnections = () => () => {}

    renderUi(h(ConnectionsFullView, { profileId: 'scratch', onClose: () => {} }))
    await waitFor(() => assert.ok(screen.getByText('No connections yet.')))
  })
})

describe('NetworkSection full-workspace navigation', () => {
  it('navigates into Agent access and Connection log full views and returns via Back', async () => {
    const hosts = [reachHost('api.anthropic.com', 'open', 'claude-code')]
    const rows = [connRow(1, 'registry.npmjs.org', 'allowed')]
    api.exitReach = () => Promise.resolve({ state: 'checked', at: NOW, hosts })
    api.onExitReach = () => () => {}
    api.listConnections = () => Promise.resolve(rows)
    api.onConnections = () => () => {}

    const profile = await api.getProfile('personal')
    renderUi(h(NetworkSection, { profile, agentsEnabled: true, onChange: () => {} }))

    await waitFor(() => assert.ok(screen.getByText('api.anthropic.com')))
    const viewAllButtons = screen.getAllByRole('button', { name: 'View all' })
    assert.equal(viewAllButtons.length, 2)

    // Open Agent access full view and return.
    await userClick(viewAllButtons[0])
    assert.ok(await screen.findByLabelText('Filter hosts'))
    assert.equal(screen.queryByRole('button', { name: 'Back' }), null)
    await userClick(screen.getByRole('button', { name: 'Close' }))
    await waitFor(() => assert.equal(screen.getAllByRole('button', { name: 'View all' }).length, 2))

    // Open Connection log full view via View all (no duplicate Recent activity row) and return.
    assert.equal(screen.queryByRole('button', { name: /Recent activity/ }), null)
    const freshViewAll = screen.getAllByRole('button', { name: 'View all' })
    await userClick(freshViewAll[1])
    assert.ok(await screen.findByLabelText('Filter connections'))
    await act(async () => { window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })) })
    await waitFor(() => assert.equal(screen.getAllByRole('button', { name: 'View all' }).length, 2))
  })
})
