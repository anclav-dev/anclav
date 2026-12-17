/* Host harness cache UI tests: Settings → Storage navigation, StorageSection
   render + 1-click clear, and cached/from_cache harness install feedback. */
import { describe, it } from 'node:test'
import assert from 'node:assert/strict'

import { installLine, toolSubtitle, type ToolRow } from '../src/features/profile/tool-rows.ts'
import { SETTINGS_GROUPS, hashOfSection, searchSections, sectionFromHash } from '../src/features/settings/model.ts'

describe('Settings → Machines & Storage navigation', () => {
  it('registers Machines & Storage under Environment and remaps #settings/storage', () => {
    const env = SETTINGS_GROUPS.find(g => g.heading === 'Environment')
    assert.ok(env?.items.some(i => i.id === 'machines'))
    assert.equal(sectionFromHash('#settings/storage'), 'machines')
    assert.equal(sectionFromHash('#settings/machines'), 'machines')
    assert.equal(hashOfSection('machines'), '#settings/machines')
    assert.ok(searchSections('cache').some(i => i.id === 'machines'))
  })
})

describe('Harness cache feedback in Providers', () => {
  const baseRow: ToolRow = {
    id: 'claude-code',
    title: 'Claude Code',
    harness: {
      id: 'claude-code',
      title: 'Claude Code',
      version: '2.1.337',
      installed: null,
      outdated: false,
      cached: true,
      providers: ['anthropic'],
      signsIn: false,
      login: 'claude auth login',
      tellsSignIn: true,
      updateFailed: null,
    },
  }

  it('shows cached status in subtitle for uncached vs cached harnesses', () => {
    const loading = { status: 'loading' } as const
    assert.equal(toolSubtitle(baseRow, [], loading), 'Installs 2.1.337 · Cached locally')
    assert.equal(
      toolSubtitle({ ...baseRow, harness: { ...baseRow.harness, cached: false } }, [], loading),
      'Installs 2.1.337',
    )
    assert.equal(
      toolSubtitle({
        ...baseRow,
        harness: { ...baseRow.harness, installed: '2.1.300', outdated: true, cached: true },
      }, [], loading),
      '2.1.337 available · Cached locally',
    )
  })

  it('renders from_cache progress step clearly', () => {
    const line = installLine({
      package: 'claude-code',
      step: 'from_cache',
      done: 50_000_000,
      total: 100_000_000,
    })
    assert.equal(line.value, 0.5)
    assert.equal(line.text, 'Installing from local cache · 50 MB of 100 MB')
  })
})
