/* Sample computer tools for browser preview (`api-preview.ts`, ADR 0038): what
   a computer with Xcode, Rust, Python, Node and Blender would show, Client A's
   choices, its runs, and on-demand triggers (`triggerPreviewToolAsk`,
   `togglePreviewToolCage`) so every request card and cage state can be tested
   live without interrupting the user automatically. */
import type {
  ComputerTool, ComputerToolsApi, ComputerToolsStatus, CustomToolKind, ToolAnswer, ToolAsk, ToolCage, ToolGrant,
  ToolKind, ToolRun, ToolSetId,
} from './api-types-computer-tools'
import type { HostBuildMode } from './api-types-host-build'

type Found = { set: ToolSetId; name: string; kind: ToolKind; version?: string; path: string; custom?: boolean }

const APPS = '/Applications'
const XCODE_DEV = `${APPS}/Xcode.app/Contents/Developer`
const SDKS = `${XCODE_DEV}/Platforms`

let catalogue: Found[] = [
  { set: 'apple', name: 'Xcode', kind: 'program', version: '16.2', path: `${APPS}/Xcode.app` },
  { set: 'apple', name: 'xcodebuild', kind: 'program', version: '16.2', path: `${XCODE_DEV}/usr/bin/xcodebuild` },
  { set: 'apple', name: 'swift', kind: 'program', version: '6.0.3', path: '/usr/bin/swift' },
  { set: 'apple', name: 'Simulator', kind: 'program', version: '16.0', path: `${XCODE_DEV}/Applications/Simulator.app` },
  { set: 'apple', name: 'macOS SDK', kind: 'sdk', version: '15.2', path: `${SDKS}/MacOSX.platform/Developer/SDKs/MacOSX15.2.sdk` },
  { set: 'apple', name: 'iOS SDK', kind: 'sdk', version: '18.2', path: `${SDKS}/iPhoneOS.platform/Developer/SDKs/iPhoneOS18.2.sdk` },
  { set: 'rust', name: 'rustup', kind: 'manager', version: '1.28.1', path: '~/.rustup' },
  { set: 'rust', name: 'cargo', kind: 'program', version: '1.86.0', path: '~/.cargo/bin/cargo' },
  { set: 'rust', name: 'rustc', kind: 'program', version: '1.86.0', path: '~/.cargo/bin/rustc' },
  { set: 'python', name: 'pyenv', kind: 'manager', version: '2.5.0', path: '~/.pyenv' },
  { set: 'python', name: 'python3', kind: 'program', version: '3.11.11', path: '~/.pyenv/versions/3.11.11/bin/python3' },
  { set: 'python', name: 'python3.13', kind: 'program', version: '3.13.1', path: '/opt/homebrew/bin/python3.13' },
  { set: 'node', name: 'nvm', kind: 'manager', version: '0.40.1', path: '~/.nvm' },
  { set: 'node', name: 'node', kind: 'program', version: '22.12.0', path: '~/.nvm/versions/node/v22.12.0/bin/node' },
  { set: 'node', name: 'npm', kind: 'program', version: '10.9.0', path: '~/.nvm/versions/node/v22.12.0/bin/npm' },
  { set: 'node', name: 'pnpm', kind: 'program', version: '9.15.0', path: '/opt/homebrew/bin/pnpm' },
  { set: 'blender', name: 'Blender', kind: 'program', version: '4.3.2', path: `${APPS}/Blender.app` },
  { set: 'common', name: 'Homebrew', kind: 'manager', version: '4.4.15', path: '/opt/homebrew' },
  { set: 'common', name: 'git', kind: 'program', version: '2.47.1', path: '/opt/homebrew/bin/git' },
  { set: 'common', name: 'cmake', kind: 'program', version: '3.31.2', path: '/opt/homebrew/bin/cmake' },
  { set: 'custom', name: 'vendor-sdk', kind: 'library', path: '~/SDKs/vendor-sdk', custom: true },
]

const SET_ORDER: readonly ToolSetId[] = ['apple', 'rust', 'python', 'node', 'go', 'java', 'blender', 'common', 'custom']

const idOf = (f: Found) => `${f.set}/${f.name}`

type Choice = { enabled: boolean; grant: ToolGrant }

const choices = new Map<string, Map<string, Choice>>([
  ['client-a', new Map<string, Choice>([
    ['apple/Xcode', { enabled: true, grant: 'ask' }],
    ['apple/xcodebuild', { enabled: true, grant: 'always' }],
    ['apple/swift', { enabled: true, grant: 'session' }],
    ['apple/Simulator', { enabled: true, grant: 'ask' }],
    ['apple/macOS SDK', { enabled: true, grant: 'ask' }],
    ['apple/iOS SDK', { enabled: true, grant: 'ask' }],
    ['rust/cargo', { enabled: true, grant: 'always' }],
    ['rust/rustup', { enabled: true, grant: 'ask' }],
  ])],
])

const scannedAt = Math.floor(Date.now() / 1000) - 3 * 60
let simulatedCage: ToolCage = 'seatbelt'

function choicesOf(profileId: string): Map<string, Choice> {
  let own = choices.get(profileId)
  if (!own) {
    own = new Map()
    choices.set(profileId, own)
  }
  return own
}

function statusOf(profileId: string): ComputerToolsStatus {
  const own = choicesOf(profileId)
  const sets = SET_ORDER.map(id => ({
    id,
    tools: catalogue.filter(f => f.set === id).map((f): ComputerTool => {
      const choice = own.get(idOf(f))
      return {
        id: idOf(f), name: f.name, kind: f.kind, version: f.version, path: f.path,
        enabled: choice?.enabled ?? false, grant: choice?.grant ?? 'ask', custom: f.custom,
      }
    }),
  })).filter(set => set.tools.length > 0)
  return { cage: simulatedCage, sets, scannedAt }
}

function choose(profileId: string, toolId: string, change: Partial<Choice>): void {
  const own = choicesOf(profileId)
  const prev = own.get(toolId) ?? { enabled: false, grant: 'ask' as ToolGrant }
  own.set(toolId, { ...prev, ...change })
}

const now = () => Math.floor(Date.now() / 1000)

const runs = new Map<string, ToolRun[]>([
  ['client-a', [
    { id: 'r6', toolName: 'xcodebuild', project: 'web-shop', args: ['-scheme', 'Shop', 'build'], at: now() - 4 * 60, durationMs: 48_200, result: 'succeeded', allowedBy: 'always' },
    { id: 'r5', toolName: 'swift', project: 'web-shop', args: ['test'], at: now() - 22 * 60, durationMs: 12_900, result: 'failed', allowedBy: 'session' },
    { id: 'r4', toolName: 'Simulator', project: 'web-shop', args: ['boot', 'iPhone 16'], at: now() - 41 * 60, result: 'denied' },
    { id: 'r3', toolName: 'cargo', project: 'anclav', args: ['build', '--release', '--target', 'aarch64-apple-darwin'], at: now() - 2 * 3600, durationMs: 151_000, result: 'succeeded', allowedBy: 'always' },
    { id: 'r2', toolName: 'xcodebuild', project: 'web-shop', args: ['-scheme', 'Shop', 'archive'], at: now() - 5 * 3600, durationMs: 300_000, result: 'timedOut', allowedBy: 'once' },
    { id: 'r1', toolName: 'cargo', project: 'anclav', args: ['test'], at: now() - 26 * 3600, durationMs: 64_000, result: 'stopped', allowedBy: 'once' },
  ]],
])

const ASK_WAIT_S = 120
let asks: ToolAsk[] = []
let askSeq = 0
const listeners = new Set<(asks: ToolAsk[]) => void>()

function publish(): void {
  for (const l of listeners) l(asks.map(a => ({ ...a })))
}

export type PreviewToolScenario = 'run' | 'changedScripts' | 'enable'

/** Triggers a sample ask card on demand in preview builds (`VITE_PREVIEW=1`). */
export function triggerPreviewToolAsk(
  profileId: string,
  scenario: PreviewToolScenario,
  mode: Exclude<HostBuildMode, 'off'>,
): void {
  const sandboxed = mode === 'restricted' && simulatedCage !== 'none'
  const longest: ToolAsk['longest'] = mode === 'full' ? 'session' : simulatedCage === 'none' ? null : 'always'
  const id = `ask-${++askSeq}`
  const base = { id, profileId, askedAt: now(), waitsFor: ASK_WAIT_S }
  let ask: ToolAsk
  if (scenario === 'enable') {
    ask = { ...base, kind: 'enable', toolId: 'blender/Blender', toolName: 'Blender', version: '4.3.2', longest: 'always' }
  } else if (scenario === 'changedScripts') {
    ask = {
      ...base, kind: 'run', toolId: 'rust/cargo', toolName: 'cargo', version: '1.86.0',
      project: 'anclav', args: ['test'], changedScripts: ['Cargo.toml', 'build.rs'], sandboxed, longest,
    }
  } else {
    ask = {
      ...base, kind: 'run', toolId: 'apple/xcodebuild', toolName: 'xcodebuild', version: '16.2',
      project: 'web-shop', args: ['-scheme', 'Shop', 'build'], sandboxed, longest,
    }
  }
  asks = [...asks, ask]
  publish()
}

/** Toggles the preview's simulated OS sandbox (`seatbelt` vs `none`). */
export function togglePreviewToolCage(): ToolCage {
  simulatedCage = simulatedCage === 'none' ? 'seatbelt' : 'none'
  return simulatedCage
}

function recordAnswer(ask: ToolAsk, answer: ToolAnswer): void {
  if (ask.kind === 'enable') {
    if (answer !== 'deny') choose(ask.profileId, ask.toolId, { enabled: true })
    return
  }
  if (answer === 'always') choose(ask.profileId, ask.toolId, { grant: 'always' })
  if (answer === 'session') choose(ask.profileId, ask.toolId, { grant: 'session' })
  const list = runs.get(ask.profileId) ?? []
  const allowed = answer !== 'deny'
  runs.set(ask.profileId, [{
    id: `run-${ask.id}`, toolName: ask.toolName, project: ask.project ?? '', args: ask.args ?? [], at: now(),
    durationMs: allowed ? 3_400 : undefined, result: allowed ? 'succeeded' : 'denied',
    allowedBy: answer === 'deny' ? undefined : answer,
  }, ...list])
}

const SAMPLE_CUSTOM_PATHS: Record<CustomToolKind, string> = {
  program: '~/bin/asset-packer',
  library: '~/SDKs/render-libs',
  sdk: '~/SDKs/console-sdk-2.1',
}

export function previewComputerToolsApi(later: <T>(value: T) => Promise<T>): ComputerToolsApi {
  return {
    computerTools: id => later(statusOf(id)),
    rescanComputerTools: id => later(statusOf(id)),
    setToolEnabled(id, toolId, enabled) {
      choose(id, toolId, { enabled })
      return later(statusOf(id))
    },
    setToolSetEnabled(id, setId, enabled) {
      for (const f of catalogue.filter(c => c.set === setId)) choose(id, idOf(f), { enabled })
      return later(statusOf(id))
    },
    setToolGrant(id, toolId, grant) {
      choose(id, toolId, { grant })
      return later(statusOf(id))
    },
    chooseCustomToolPath: kind => later(SAMPLE_CUSTOM_PATHS[kind]),
    addCustomTool(id, kind, path, name) {
      const found: Found = { set: 'custom', name, kind, path, custom: true }
      catalogue = [...catalogue.filter(f => idOf(f) !== idOf(found)), found]
      choose(id, idOf(found), { enabled: true })
      return later(statusOf(id))
    },
    removeCustomTool(id, toolId) {
      catalogue = catalogue.filter(f => !(f.custom && idOf(f) === toolId))
      return later(statusOf(id))
    },
    toolRuns: id => later([...(runs.get(id) ?? [])]),
    toolAsks: () => later(asks.map(a => ({ ...a }))),
    answerToolAsk(askId, answer) {
      const ask = asks.find(a => a.id === askId)
      asks = asks.filter(a => a.id !== askId)
      if (ask) recordAnswer(ask, answer)
      publish()
      return later(undefined)
    },
    onToolAsks(listener) {
      listeners.add(listener)
      return () => { listeners.delete(listener) }
    },
  }
}
