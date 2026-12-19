/* Structural skeleton primitives and composite page/workspace preloaders. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { h, renderUi, screen } from './render.ts'
import { ProcessWindow } from '../src/features/profile/ProcessWindow.tsx'
import { ProfilePage } from '../src/features/profile/ProfilePage.tsx'
import { SettingsPage } from '../src/features/settings/components/SettingsPage.tsx'
import { api } from '../src/shared/api.ts'
import { removeStored, STORAGE_KEYS, writeStored } from '../src/shared/storage.ts'
import {
  BrowserSettingsSkeleton,
  BrowserWorkspaceSkeleton,
  FilesWorkspaceSkeleton,
  MachineRowsSkeleton,
  ProcessMonitorSkeleton,
  ProfilePageSkeleton,
  SessionTransferSkeleton,
  SettingsPageSkeleton,
  TerminalDrawerSkeleton,
  TerminalSettingsSkeleton,
} from '../src/shared/ui/page-skeletons.tsx'
import {
  RowsSkeleton,
  SettingsGroupSkeleton,
  SettingsRowsSkeleton,
  StatStripSkeleton,
  TableRowsSkeleton,
} from '../src/shared/ui/skeleton.tsx'
import {
  BrowserCanvasSkeleton,
  CodeLinesSkeleton,
  TerminalLinesSkeleton,
} from '../src/shared/ui/surface-skeletons.tsx'

const saved = {
  getProfile: api.getProfile,
  processWindowProfile: api.processWindowProfile,
  onProfiles: api.onProfiles,
  appSettings: api.appSettings,
  terminalSettings: api.terminalSettings,
  terminalFonts: api.terminalFonts,
}

afterEach(() => {
  Object.assign(api, saved)
  removeStored(STORAGE_KEYS.profileMetricsCollapsed)
  removeStored(STORAGE_KEYS.profileBrowserCollapsed)
  removeStored(STORAGE_KEYS.profileProjectsCollapsed)
  removeStored(STORAGE_KEYS.profileModulesCollapsed)
  window.location.hash = ''
})

describe('shared skeleton primitives', () => {
  it('renders StatStripSkeleton with exact card counts for 3-col and 4-col layouts', () => {
    const three = renderUi(h(StatStripSkeleton, { cols: 3 }))
    const strip3 = three.container.querySelector('[data-slot="stat-strip-skeleton"]')
    assert.ok(strip3)
    assert.equal(strip3.children.length, 3)
    three.unmount()

    const four = renderUi(h(StatStripSkeleton, { cols: 4 }))
    const strip4 = four.container.querySelector('[data-slot="stat-strip-skeleton"]')
    assert.ok(strip4)
    assert.equal(strip4.children.length, 4)
  })

  it('renders SettingsGroupSkeleton and SettingsRowsSkeleton with accessible status role and supports decorative mode', () => {
    const group = renderUi(h(SettingsGroupSkeleton, { rows: 3, title: true, headerAction: true, label: 'Loading section' }))
    const groupStatus = screen.getByRole('status', { name: 'Loading section' })
    assert.equal(groupStatus.getAttribute('aria-busy'), 'true')
    assert.equal(group.container.querySelectorAll('[data-slot="settings-row-skeleton"]').length, 3)
    group.unmount()

    const rows = renderUi(h(SettingsRowsSkeleton, { rows: 2, control: 'actions', rowClassName: 'px-0', label: 'Loading rows' }))
    assert.equal(screen.getByRole('status', { name: 'Loading rows' }).getAttribute('aria-busy'), 'true')
    assert.equal(rows.container.querySelectorAll('[data-slot="settings-row-skeleton"]').length, 2)
    rows.unmount()

    const decorative = renderUi(h(SettingsGroupSkeleton, { rows: 2, decorative: true }))
    assert.equal(decorative.container.querySelector('[role="status"]'), null)
    assert.equal(decorative.container.querySelector('[data-slot="settings-group-skeleton"]')?.getAttribute('aria-hidden'), 'true')
  })

  it('renders TableRowsSkeleton, TerminalLinesSkeleton, CodeLinesSkeleton, BrowserCanvasSkeleton and tab RowsSkeleton', () => {
    const table = renderUi(h(TableRowsSkeleton, { rows: 4, columns: 5, header: true, label: 'Loading table' }))
    assert.equal(screen.getByRole('status', { name: 'Loading table' }).getAttribute('aria-busy'), 'true')
    table.unmount()

    const term = renderUi(h(TerminalLinesSkeleton, { lines: 4, label: 'Loading terminal' }))
    assert.ok(term.container.querySelector('[data-slot="terminal-skeleton"]'))
    term.unmount()

    const code = renderUi(h(CodeLinesSkeleton, { lines: 5, withHeader: true, label: 'Loading code' }))
    assert.ok(code.container.querySelector('[data-slot="code-skeleton"]'))
    code.unmount()

    const browser = renderUi(h(BrowserCanvasSkeleton, { label: 'Starting browser' }))
    assert.ok(browser.container.querySelector('[data-slot="browser-skeleton"]'))
    browser.unmount()

    const tabs = renderUi(h(RowsSkeleton, { rows: 2, size: 'tab', label: 'Loading tabs' }))
    assert.ok(tabs.container.querySelector('[data-slot="rows-skeleton"]'))
  })
})

describe('composite page & workspace skeletons', () => {
  it('renders every composite preloader with exactly one role=status live region and no nested status regions', () => {
    const cases: Array<[string, ReturnType<typeof h>]> = [
      ['profile-page-skeleton', h(ProfilePageSkeleton)],
      ['rows-skeleton', h(MachineRowsSkeleton, { rows: 3 })],
      ['settings-page-skeleton', h(SettingsPageSkeleton)],
      ['files-workspace-skeleton', h(FilesWorkspaceSkeleton)],
      ['browser-workspace-skeleton', h(BrowserWorkspaceSkeleton)],
      ['terminal-drawer-skeleton', h(TerminalDrawerSkeleton, { maximized: false })],
      ['process-monitor-skeleton', h(ProcessMonitorSkeleton, { withCharts: true })],
      ['session-transfer-skeleton', h(SessionTransferSkeleton)],
      ['browser-settings-skeleton', h(BrowserSettingsSkeleton)],
      ['terminal-settings-skeleton', h(TerminalSettingsSkeleton)],
    ]
    for (const [slot, node] of cases) {
      const view = renderUi(node)
      assert.ok(view.container.querySelector(`[data-slot="${slot}"]`), `expected [data-slot="${slot}"]`)
      assert.ok(view.container.querySelector('[data-slot="skeleton"]'), `expected skeleton elements inside ${slot}`)
      const statuses = view.container.querySelectorAll('[role="status"]')
      assert.equal(statuses.length, 1, `expected exactly one role="status" inside ${slot}, found ${statuses.length}`)
      assert.equal(statuses[0]?.getAttribute('aria-busy'), 'true', `expected aria-busy="true" on ${slot}`)
      view.unmount()
    }
  })

  it('includes macOS traffic-light spacer in SettingsPageSkeleton', () => {
    const { container } = renderUi(h(SettingsPageSkeleton))
    assert.ok(container.querySelector('[data-settings-nav-drag]'))
  })

  it('omits each collapsed section body in ProfilePageSkeleton while keeping its header skeleton', () => {
    writeStored(STORAGE_KEYS.profileMetricsCollapsed, '1')
    writeStored(STORAGE_KEYS.profileBrowserCollapsed, '1')
    writeStored(STORAGE_KEYS.profileProjectsCollapsed, '1')
    writeStored(STORAGE_KEYS.profileModulesCollapsed, '1')
    const { container } = renderUi(h(ProfilePageSkeleton))
    assert.ok(container.querySelector('[data-slot="profile-page-skeleton"]'))
    assert.ok(container.querySelector('[data-skeleton-section="resources"]'))
    assert.ok(container.querySelector('[data-skeleton-section="browser"]'))
    assert.ok(container.querySelector('[data-skeleton-section="projects"]'))
    assert.ok(container.querySelector('[data-skeleton-section="modules"]'))
    assert.equal(container.querySelector('[data-slot="stat-strip-skeleton"]'), null)
    assert.equal(container.querySelector('[data-skeleton-body="browser"]'), null)
    assert.equal(container.querySelector('[data-slot="settings-group-skeleton"]'), null)
  })

  it('renders ProfilePageSkeleton with 3-col stat strip while ProfilePage loads', () => {
    api.getProfile = () => new Promise(() => {})
    const { container } = renderUi(h(ProfilePage, {
      id: 'p-loading',
      view: 'overview',
      onView: () => {},
      onDeleted: () => {},
    }))
    assert.ok(container.querySelector('[data-slot="profile-page-skeleton"]'))
    const strip = container.querySelector('[data-slot="stat-strip-skeleton"]')
    assert.ok(strip)
    assert.equal(strip.children.length, 3)
  })

  it('renders ProcessMonitorSkeleton while ProcessWindow loads its profile', () => {
    api.processWindowProfile = () => new Promise(() => {})
    api.onProfiles = () => () => {}
    const { container } = renderUi(h(ProcessWindow))
    assert.ok(container.querySelector('[data-slot="process-monitor-skeleton"]'))
  })

  it('renders structured settings skeletons on #settings/terminal and #settings/machines while loading', () => {
    api.appSettings = () => new Promise(() => {})
    api.terminalSettings = () => new Promise(() => {})
    api.terminalFonts = () => new Promise(() => {})

    window.location.hash = '#settings/terminal'
    const termView = renderUi(h(SettingsPage))
    assert.ok(termView.container.querySelector('[data-slot="terminal-settings-skeleton"]'))
    termView.unmount()

    window.location.hash = '#settings/machines'
    const machView = renderUi(h(SettingsPage))
    assert.ok(machView.container.querySelector('[data-slot="settings-group-skeleton"]'))
  })
})
