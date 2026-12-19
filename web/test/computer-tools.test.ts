/* The computer's tools (ADR 0038): pure words, sections (sets, tools, runs,
   hidden-char visibility, pending-ask reload, races & profile switch), adding
   a custom tool (close reset, stale picker ignore, busy-safe apply) and the
   ask card (actions, changed scripts, queue count, push-vs-fetch ordering). */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'
import { useState } from 'react'

import { act, fireEvent, h, renderUi, screen, userClick, waitFor } from './render.ts'
import { sampleTools } from './host-build-fixtures.ts'
import { api, type ComputerToolsStatus, type ToolAnswer, type ToolAsk, type ToolRun } from '../src/shared/api.ts'
import { AddComputerToolDialog } from '../src/features/profile/AddComputerToolDialog.tsx'
import { ComputerToolsSection } from '../src/features/profile/ComputerToolsSection.tsx'
import { ToolRunsSection } from '../src/features/profile/ToolRunsSection.tsx'
import { ToolAskDialog } from '../src/app/ToolAskDialog.tsx'
import {
  allowedGrants, commandLine, effectiveGrant, setSummary, setSwitch, toolGrantHint,
} from '../src/features/profile/computer-tools-words.ts'

const saved = {
  computerTools: api.computerTools,
  setToolSetEnabled: api.setToolSetEnabled,
  chooseCustomToolPath: api.chooseCustomToolPath,
  addCustomTool: api.addCustomTool,
  toolRuns: api.toolRuns,
  toolAsks: api.toolAsks,
  onToolAsks: api.onToolAsks,
  answerToolAsk: api.answerToolAsk,
}

afterEach(() => {
  Object.assign(api, saved)
})

function sampleAsk(overrides: Partial<ToolAsk> = {}): ToolAsk {
  return {
    id: 'ask-1', profileId: 'work', kind: 'run', toolId: 'apple/xcodebuild', toolName: 'xcodebuild',
    project: 'web-shop', args: ['-scheme', 'Shop', 'build'], sandboxed: true, longest: 'always',
    askedAt: 1_700_000_000, waitsFor: 120, ...overrides,
  }
}

function sampleRun(overrides: Partial<ToolRun> = {}): ToolRun {
  return {
    id: 'r1', toolName: 'cargo', project: 'anclav', args: ['test'],
    at: 1_700_000_000, result: 'succeeded', allowedBy: 'once', ...overrides,
  }
}

describe('computer tools words', () => {
  it('opens «always» only inside a sandbox and only «ask» with no sandbox on this computer', () => {
    assert.deepEqual(allowedGrants('restricted', 'seatbelt'), ['ask', 'session', 'always'])
    assert.deepEqual(allowedGrants('restricted', 'bubblewrap'), ['ask', 'session', 'always'])
    assert.deepEqual(allowedGrants('full', 'seatbelt'), ['ask', 'session'])
    assert.deepEqual(allowedGrants('restricted', 'none'), ['ask'])
    assert.equal(effectiveGrant('always', ['ask', 'session']), 'session')
    assert.equal(effectiveGrant('always', ['ask']), 'ask')
    assert.equal(effectiveGrant('session', ['ask', 'session', 'always']), 'session')
  })

  it('shows a set half on when some of it is on, and names what is on', () => {
    const [apple, blender] = sampleTools().sets
    assert.ok(apple && blender)
    assert.deepEqual(setSwitch(apple), { checked: false, mixed: true })
    assert.deepEqual(setSwitch(blender), { checked: false, mixed: false })
    assert.equal(setSummary(apple), '1 of 2 on: xcodebuild 16.2')
    assert.equal(setSummary(blender), 'Blender 4.3.2')
  })

  it('writes a command as the person reads it, quoting arguments with spaces', () => {
    assert.equal(commandLine('xcodebuild', ['-scheme', 'App', 'build']), 'xcodebuild -scheme App build')
    assert.equal(commandLine('xcrun', ['simctl', 'boot', 'iPhone 16']), 'xcrun simctl boot "iPhone 16"')
  })

  it('explains each tool grant level clearly', () => {
    assert.equal(toolGrantHint('ask'), 'Ask before every run')
    assert.equal(toolGrantHint('session'), 'Allow without asking until the machine stops')
    assert.equal(toolGrantHint('always'), 'Allow permanently for this profile (re-asks if build files change)')
  })
})

describe('ComputerToolsSection & ToolRunsSection', () => {
  it('lists sets, enables a whole set, and says honestly when this computer has no sandbox', async () => {
    const calls: Array<[string, boolean]> = []
    api.computerTools = () => Promise.resolve(sampleTools())
    api.setToolSetEnabled = (_id, setId, on) => { calls.push([setId, on]); return Promise.resolve(sampleTools()) }
    api.toolAsks = () => Promise.resolve([])
    api.onToolAsks = () => () => {}
    const v1 = renderUi(h(ComputerToolsSection, { profileId: 'work', mode: 'full' }))
    await waitFor(() => assert.ok(screen.getByText('Development for Apple')))
    assert.ok(screen.getByText('Even in Unrestricted mode, agents can only run the tools you turn on below — everything else on this computer stays hidden.'))
    assert.ok(screen.getByText('Blender'))
    await userClick(screen.getByRole('switch', { name: 'Enable all of Blender' }))
    await waitFor(() => assert.deepEqual(calls, [['blender', true]]))
    v1.unmount()

    api.computerTools = () => Promise.resolve(sampleTools({ cage: 'none' }))
    renderUi(h(ComputerToolsSection, { profileId: 'work', mode: 'restricted' }))
    await waitFor(() => assert.ok(screen.getByText('Only the tools you turn on below are exposed to agents in the sandbox.')))
    assert.ok(screen.getByText('This computer has no sandbox: every run asks you first.'))
  })

  it('renders hidden bidi characters visibly in ComputerToolsSection summaries and ToolAskDialog', async () => {
    const bidiTools = sampleTools({
      sets: [{
        id: 'blender',
        tools: [{ id: 'blender/x', name: 'Ble\u202Ender', kind: 'program', version: '4.\u202E3', path: '/bin/b', enabled: false, grant: 'ask' }],
      }],
    })
    api.computerTools = () => Promise.resolve(bidiTools)
    api.toolAsks = () => Promise.resolve([sampleAsk({ kind: 'enable', toolId: 'blender/x', toolName: 'Ble\u202Ender', version: '4.\u202E3' })])
    api.onToolAsks = () => () => {}
    const sec = renderUi(h(ComputerToolsSection, { profileId: 'work', mode: 'restricted' }))
    await waitFor(() => assert.ok(sec.container.querySelector('[data-slot="hidden-char"]')))
    sec.unmount()

    renderUi(h(ToolAskDialog, { armMs: 0 }))
    await waitFor(() => assert.ok(document.querySelectorAll('[data-slot="hidden-char"]').length >= 2))
  })

  it('reloads tools and runs when an ask already pending before mount is answered', async () => {
    const listeners = new Set<(asks: ToolAsk[]) => void>()
    let toolsCalls = 0
    let runsCalls = 0
    api.computerTools = () => { toolsCalls += 1; return Promise.resolve(sampleTools()) }
    api.toolRuns = () => { runsCalls += 1; return Promise.resolve([]) }
    api.toolAsks = () => Promise.resolve([sampleAsk({ id: 'pre-existing', profileId: 'work' })])
    api.onToolAsks = listener => { listeners.add(listener); return () => { listeners.delete(listener) } }

    renderUi(h('div', null,
      h(ComputerToolsSection, { profileId: 'work', mode: 'restricted' }),
      h(ToolRunsSection, { profileId: 'work' }),
    ))
    await waitFor(() => assert.ok(toolsCalls === 1 && runsCalls === 1))
    await act(async () => { for (const l of listeners) l([]) })
    await waitFor(() => assert.equal(toolsCalls, 2))
    await waitFor(() => assert.equal(runsCalls, 2))
  })

  it('ignores out-of-order toolRuns responses and resets cleanly when profileId changes', async () => {
    const listeners = new Set<(asks: ToolAsk[]) => void>()
    let resolveFirst: (list: ToolRun[]) => void = () => {}
    let calls = 0
    api.toolAsks = () => Promise.resolve([sampleAsk({ id: 'a1', profileId: 'p1' })])
    api.onToolAsks = listener => { listeners.add(listener); return () => { listeners.delete(listener) } }
    api.toolRuns = id => {
      calls += 1
      if (id === 'p1' && calls === 1) return new Promise(resolve => { resolveFirst = resolve })
      if (id === 'p1') return Promise.resolve([sampleRun({ id: 'newer', toolName: 'swift', project: 'p1-new' })])
      return Promise.resolve([sampleRun({ id: 'p2-run', toolName: 'cmake', project: 'p2-proj' })])
    }

    const view = renderUi(h(ToolRunsSection, { profileId: 'p1' }))
    await waitFor(() => assert.equal(calls, 1))
    await act(async () => { for (const l of listeners) l([]) })
    await waitFor(() => assert.ok(screen.getByText('p1-new')))
    await act(async () => { resolveFirst([sampleRun({ id: 'stale', toolName: 'old-cmd', project: 'stale-proj' })]) })
    assert.equal(screen.queryByText('stale-proj'), null)
    assert.ok(screen.getByText('p1-new'))

    view.unmount()

    let resolveOldRuns: (list: ToolRun[]) => void = () => {}
    let resolveOldTools: (s: ComputerToolsStatus) => void = () => {}
    api.toolAsks = () => Promise.resolve([])
    api.onToolAsks = () => () => {}
    api.toolRuns = id => id === 'p1'
      ? new Promise(resolve => { resolveOldRuns = resolve })
      : Promise.resolve([sampleRun({ id: 'p2-only', toolName: 'cmake', project: 'p2-only' })])
    api.computerTools = id => id === 'p1'
      ? new Promise(resolve => { resolveOldTools = resolve })
      : Promise.resolve(sampleTools({ cage: 'none' }))
    const switched = renderUi(h('div', null,
      h(ComputerToolsSection, { profileId: 'p1', mode: 'restricted' }),
      h(ToolRunsSection, { profileId: 'p1' }),
    ))
    switched.rerender(h('div', null,
      h(ComputerToolsSection, { profileId: 'p2', mode: 'restricted' }),
      h(ToolRunsSection, { profileId: 'p2' }),
    ))
    await waitFor(() => assert.ok(screen.getByText('p2-only')))
    await waitFor(() => assert.ok(screen.getByText('This computer has no sandbox: every run asks you first.')))
    await act(async () => {
      resolveOldRuns([sampleRun({ id: 'late-p1', toolName: 'late', project: 'late-p1' })])
      resolveOldTools(sampleTools({ cage: 'seatbelt' }))
    })
    assert.equal(screen.queryByText('late-p1'), null)
    assert.ok(screen.getByText('This computer has no sandbox: every run asks you first.'))
  })

  it('disables sibling tool rows while busy and applies newly added custom tool without dropping it', async () => {
    let finishToggle: (s: ComputerToolsStatus) => void = () => {}
    const withCustom = sampleTools({
      sets: [...sampleTools().sets, {
        id: 'custom',
        tools: [{ id: 'custom/packer', name: 'packer', kind: 'program', path: '/opt/packer', enabled: true, grant: 'ask', custom: true }],
      }],
    })
    api.computerTools = () => Promise.resolve(sampleTools())
    api.setToolSetEnabled = () => new Promise(resolve => { finishToggle = resolve })
    api.addCustomTool = () => Promise.resolve(withCustom)
    api.toolAsks = () => Promise.resolve([])
    api.onToolAsks = () => () => {}

    renderUi(h(ComputerToolsSection, { profileId: 'work', mode: 'restricted' }))
    await waitFor(() => assert.ok(screen.getByText('Development for Apple')))
    await userClick(screen.getByRole('button', { name: 'Development for Apple' }))
    await waitFor(() => assert.ok(screen.getByRole('switch', { name: 'Enable xcodebuild' })))

    await userClick(screen.getByRole('switch', { name: 'Enable all of Blender' }))
    assert.equal(screen.getByRole('switch', { name: 'Enable xcodebuild' }).getAttribute('aria-disabled'), 'true')

    await userClick(screen.getByRole('button', { name: 'Add your own' }))
    await waitFor(() => assert.ok(screen.getByText('Add your own tool')))
    const [pathInput] = screen.getAllByRole('textbox') as HTMLInputElement[]
    await act(async () => { fireEvent.change(pathInput, { target: { value: '/opt/packer' } }) })
    await userClick(screen.getByRole('button', { name: 'Add' }))
    await waitFor(() => assert.ok(screen.getByText('Your own')))

    await act(async () => { finishToggle(sampleTools()) })
    assert.ok(screen.getByText('Your own'), 'stale in-flight toggle must not overwrite added custom tool')
  })
})

describe('AddComputerToolDialog', () => {
  it('resets form state on close and ignores stale file-picker resolution after closing', async () => {
    let resolvePick: (p: string | null) => void = () => {}
    api.chooseCustomToolPath = () => new Promise(resolve => { resolvePick = resolve })
    function Harness() {
      const [open, setOpen] = useState(true)
      return h('div', null,
        h('button', { type: 'button', onClick: () => setOpen(true) }, 'Reopen'),
        h(AddComputerToolDialog, { open, profileId: 'work', onClose: () => setOpen(false), onAdded: () => {} }),
      )
    }
    renderUi(h(Harness))
    await waitFor(() => assert.ok(screen.getByText('Add your own tool')))
    await userClick(screen.getByRole('radio', { name: /SDK folder/ }))
    const [pathInput, nameInput] = screen.getAllByRole('textbox') as HTMLInputElement[]
    await act(async () => {
      fireEvent.change(pathInput, { target: { value: '/opt/sdks/custom' } })
      fireEvent.change(nameInput, { target: { value: 'my-sdk' } })
    })
    await userClick(screen.getByRole('button', { name: 'Choose…' }))
    await userClick(screen.getByRole('button', { name: 'Cancel' }))
    await waitFor(() => assert.equal(screen.queryByText('Add your own tool'), null))

    await userClick(screen.getByRole('button', { name: 'Reopen' }))
    await waitFor(() => assert.ok(screen.getByText('Add your own tool')))
    await act(async () => { resolvePick('/stale/picked/path') })
    const [reopenedPath, reopenedName] = screen.getAllByRole('textbox') as HTMLInputElement[]
    assert.equal(reopenedPath.value, '')
    assert.equal(reopenedName.value, '')
    assert.equal(screen.getByRole('radio', { name: /^Program\b/ }).getAttribute('aria-checked'), 'true')
  })
})

describe('ToolAskDialog', () => {
  it('asks to run with project and command, shows changed scripts + queue, and answers', async () => {
    const answers: Array<[string, ToolAnswer]> = []
    let push: (asks: ToolAsk[]) => void = () => {}
    api.toolAsks = () => Promise.resolve([
      sampleAsk({ changedScripts: ['Cargo.toml', 'build.rs'] }),
      sampleAsk({ id: 'ask-2' }),
    ])
    api.onToolAsks = listener => { push = listener; return () => {} }
    api.answerToolAsk = (id, answer) => { answers.push([id, answer]); push([]); return Promise.resolve() }
    renderUi(h(ToolAskDialog, { armMs: 0 }))
    await waitFor(() => assert.ok(screen.getByText('work: the agent wants to run xcodebuild')))
    const popup = document.querySelector<HTMLElement>('[data-slot="dialog-popup"]')
    assert.ok(popup)
    assert.equal(popup.hasAttribute('data-fixed-height'), false)
    assert.equal(popup.classList.contains('max-w-dialog-sm'), true)
    assert.equal(popup.classList.contains('dialog-h-sm'), false)
    assert.ok(screen.getByText('web-shop'))
    assert.ok(screen.getByText('xcodebuild -scheme Shop build'))
    assert.ok(screen.getByText('In the sandbox: offline, on a copy of the project'))
    assert.ok(screen.getByText(/The project’s build files changed:/))
    assert.ok(screen.getByText('Cargo.toml, build.rs'))
    assert.ok(screen.getByText('1 more ask waits'))
    await userClick(screen.getByRole('button', { name: 'Allow always' }))
    await waitFor(() => assert.deepEqual(answers, [['ask-1', 'always']]))
    await waitFor(() => assert.equal(screen.queryByText('work: the agent wants to run xcodebuild'), null))
  })

  it('does not let a slow initial toolAsks() overwrite newer live onToolAsks events', async () => {
    let push: (asks: ToolAsk[]) => void = () => {}
    let resolveInitial: (asks: ToolAsk[]) => void = () => {}
    api.toolAsks = () => new Promise(resolve => { resolveInitial = resolve })
    api.onToolAsks = listener => { push = listener; return () => {} }

    renderUi(h(ToolAskDialog, { armMs: 0 }))
    await act(async () => { push([sampleAsk({ id: 'live-1', toolName: 'swift' })]) })
    await waitFor(() => assert.ok(screen.getByText('work: the agent wants to run swift')))
    await act(async () => { resolveInitial([sampleAsk({ id: 'stale-1', toolName: 'oldtool' })]) })
    assert.ok(screen.getByText('work: the agent wants to run swift'))
    assert.equal(screen.queryByText('work: the agent wants to run oldtool'), null)
  })

  it('offers «for this session» without sandbox, only «once» with no sandbox, and 1-click enable', async () => {
    api.toolAsks = () => Promise.resolve([sampleAsk({ sandboxed: false, longest: 'session' })])
    api.onToolAsks = () => () => {}
    const v1 = renderUi(h(ToolAskDialog, { armMs: 0 }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Allow for this session' })))
    assert.equal(screen.queryByRole('button', { name: 'Allow always' }), null)
    assert.ok(screen.getByText('As you, with your files and internet'))
    v1.unmount()

    api.toolAsks = () => Promise.resolve([sampleAsk({ longest: null })])
    const v2 = renderUi(h(ToolAskDialog, { armMs: 0 }))
    await waitFor(() => assert.ok(screen.getByRole('button', { name: 'Allow once' })))
    assert.equal(screen.queryByRole('button', { name: 'Allow for this session' }), null)
    assert.equal(screen.queryByRole('button', { name: 'Allow always' }), null)
    v2.unmount()

    const answers: ToolAnswer[] = []
    api.toolAsks = () => Promise.resolve([sampleAsk({ kind: 'enable', toolId: 'blender/Blender', toolName: 'Blender', version: '4.3.2' })])
    api.answerToolAsk = (_id, answer) => { answers.push(answer); return Promise.resolve() }
    renderUi(h(ToolAskDialog, { armMs: 0 }))
    await waitFor(() => assert.ok(screen.getByText('work: the agent asks for Blender')))
    assert.ok(screen.getByText('Blender 4.3.2 is on this computer but not enabled for this profile.'))
    await userClick(screen.getByRole('button', { name: 'Enable' }))
    await waitFor(() => assert.deepEqual(answers, ['always']))
  })
})
