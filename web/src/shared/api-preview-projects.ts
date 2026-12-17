/* Sample projects for the preview (`api-preview.ts`): a running profile with one
   project in each state the core reports (synced, syncing, conflicts, failed),
   a stopped one whose project waits, and one without projects. A project syncs
   only while its sample machine runs. Never used by the app with its core. */
import type { CoreApi, HostDirEntry, HostDirListing, ProfileState, ProjectView, ProjectsChanged } from './api-types'
import { previewMachineProjectsApi } from './api-preview-machine-projects'
import { CoreError } from './core-errors'

type Live = Omit<ProjectView, 'state' | 'conflictCount' | 'heldBackCount' | 'guestKeptCount' | 'toReviewCount'> & {
  live: 'synced' | 'syncing' | 'error'
}

/** Paths of each kind a view lists, as the core cuts them (`REPORT_PATHS`). */
const VIEW_PATHS = 20

/** The sample folder the panel «picks», by the token the page gets for it. */
const PICKED = { token: 'sample-token', path: '/Users/you/Code/new-app' }
const SAMPLE_HOME = '/Users/you'
const SAMPLE_QUICK_ROOTS = [
  { label: '~', path: '/Users/you' },
  { label: '~/Code', path: '/Users/you/Code' },
  { label: '~/Projects', path: '/Users/you/Projects' },
  { label: '~/Desktop', path: '/Users/you/Desktop' },
]
const SAMPLE_TREE: Record<string, HostDirEntry[]> = {
  '/Users/you': [
    { name: 'Code', path: '/Users/you/Code', isGitRepo: false },
    { name: 'Desktop', path: '/Users/you/Desktop', isGitRepo: false },
    { name: 'Projects', path: '/Users/you/Projects', isGitRepo: false },
    { name: '.config', path: '/Users/you/.config', isGitRepo: false },
  ],
  '/Users/you/Code': [
    { name: 'anclav', path: '/Users/you/Code/anclav', isGitRepo: true },
    { name: 'web-console', path: '/Users/you/Code/web-console', isGitRepo: true },
    { name: 'Rust', path: '/Users/you/Code/Rust', isGitRepo: false },
    { name: '.scratch', path: '/Users/you/Code/.scratch', isGitRepo: false },
  ],
  '/Users/you/Code/anclav': [],
  '/Users/you/Code/web-console': [],
  '/Users/you/Code/new-app': [],
  '/Users/you/Code/.scratch': [],
  '/Users/you/Code/Rust': [
    { name: 'sync-engine', path: '/Users/you/Code/Rust/sync-engine', isGitRepo: true },
    { name: 'krun-patch', path: '/Users/you/Code/Rust/krun-patch', isGitRepo: true },
  ],
  '/Users/you/Code/Rust/sync-engine': [],
  '/Users/you/Code/Rust/krun-patch': [],
  '/Users/you/Projects': [
    { name: 'client-portal', path: '/Users/you/Projects/client-portal', isGitRepo: true },
  ],
  '/Users/you/Projects/client-portal': [],
  '/Users/you/Desktop': [],
  '/Users/you/.config': [],
}
const chosenTokens = new Map<string, string>([[PICKED.token, PICKED.path]])
let nextToken = 1

function sampleListing(raw?: string | null, showHidden = false): HostDirListing | null {
  const trimmed = (raw ?? '').trim()
  const resolved = !trimmed
    ? '/Users/you/Code'
    : trimmed === '~'
      ? SAMPLE_HOME
      : trimmed.startsWith('~/')
        ? `${SAMPLE_HOME}/${trimmed.slice(2)}`
        : trimmed
  const current = resolved.length > 1 && resolved.endsWith('/') ? resolved.slice(0, -1) : resolved
  const rawEntries = SAMPLE_TREE[current]
  if (!rawEntries) return null
  const displayCurrent = current === SAMPLE_HOME ? '~' : current.startsWith(`${SAMPLE_HOME}/`) ? `~/${current.slice(SAMPLE_HOME.length + 1)}` : current
  const slash = current.lastIndexOf('/')
  const parent = current === '/' ? null : (slash <= 0 ? '/' : current.slice(0, slash))
  const entries = showHidden ? rawEntries : rawEntries.filter(e => !e.name.startsWith('.'))
  return { current, displayCurrent, parent, home: SAMPLE_HOME, quickRoots: SAMPLE_QUICK_ROOTS, entries, truncated: false }
}

const USERS: Record<string, string> = { 'client-a': 'admin', personal: 'sam', scratch: 'debian' }

function project(id: string, name: string, live: Live['live'], more: Partial<Live> = {}): Live {
  return {
    name, live, hostPath: `/Users/you/code/${name}`, guestPath: `/home/${USERS[id] ?? 'debian'}/work/${name}`, ignore: [],
    pending: 0, files: 0, conflicts: [], heldBack: [], guestKept: [], toReview: [], notSynced: 0, putBack: 0, ...more,
  }
}

const bound: Record<string, Live[]> = {
  'client-a': [
    project('client-a', 'app', 'synced', {
      files: 1234, ignore: ['*.log', 'dist'], heldBack: ['notes/setup.md'], toReview: ['.mcp.json', 'src/route.ts'],
    }),
    project('client-a', 'site', 'syncing', { files: 812, pending: 12 }),
    project('client-a', 'docs', 'synced', {
      files: 96,
      conflicts: ['guide/intro.md.conflict-guest-20261208-153012', 'README.md.conflict-host-20261208-160401'],
    }),
    project('client-a', 'api', 'error', {
      files: 40,
      error: { kind: 'failed', code: 'syncBroke', params: { detail: "the guest's sync stopped: connection reset" } },
    }),
    // More conflict copies than a view lists: the rest come with «Show all».
    project('client-a', 'monorepo', 'synced', {
      files: 5210,
      conflicts: Array.from({ length: 45 }, (_, i) => `packages/p${i}/index.ts.conflict-guest-20261208-1530${String(i).padStart(2, '0')}`),
    }),
  ],
  personal: [project('personal', 'dotfiles', 'synced', { files: 58 })],
  scratch: [],
}

const listeners = new Set<(change: ProjectsChanged) => void>()

function view(p: Live, machine: ProfileState): ProjectView {
  const { live, error, conflicts, heldBack, guestKept, toReview, ...rest } = p
  const state = machine === 'running' ? live : machine === 'starting' ? 'starting' : 'off'
  const files = {
    conflicts: conflicts.slice(0, VIEW_PATHS), conflictCount: conflicts.length,
    heldBack: heldBack.slice(0, VIEW_PATHS), heldBackCount: heldBack.length,
    guestKept: guestKept.slice(0, VIEW_PATHS), guestKeptCount: guestKept.length,
    toReview: toReview.slice(0, VIEW_PATHS), toReviewCount: toReview.length,
  }
  return state === 'error' ? { ...rest, ...files, state, error } : { ...rest, ...files, state }
}

export function sampleProjects(id: string, machine: ProfileState): ProjectView[] {
  return (bound[id] ?? []).map(p => view(p, machine))
}

export function projectCount(id: string): number {
  return bound[id]?.length ?? 0
}

/** The sample machine changed state: its projects follow. */
export function machineChanged(id: string, machine: ProfileState) {
  const change = { id, projects: sampleProjects(id, machine) }
  for (const l of listeners) l(change)
}

type ProjectsApi = Pick<CoreApi,
  'listProjects' | 'listHostDirs' | 'chooseHostDir' | 'chooseProjectFolder' | 'addProject' | 'removeProject'
  | 'revealProject' | 'projectFiles' | 'projectReview' | 'projectAccept' | 'onProjects'
  | 'machineFolders' | 'planMachineProject' | 'saveMachineProject'>

/** How long a sample project saved from the machine takes its first copy. */
const FIRST_COPY_MS = 6000

/** Realistic multi-hunk sample diffs for local preview inspection. */
const SAMPLE_MCP_DIFF = [
  '--- a/.mcp.json',
  '+++ b/.mcp.json',
  '@@ -1,9 +1,13 @@',
  ' {',
  '   "mcpServers": {',
  '     "github": {',
  '-      "command": "npx",',
  '-      "args": ["-y", "@modelcontextprotocol/server-github@0.5.0"]',
  '+      "command": "npx",',
  '+      "args": ["-y", "@modelcontextprotocol/server-github@0.6.2"],',
  '+      "env": { "GITHUB_READ_ONLY": "true" }',
  '     },',
  '+    "tracker": {',
  '+      "command": "npx",',
  '+      "args": ["tracker-mcp", "--strict"]',
  '+    }',
  '   }',
  ' }',
  '',
].join('\n')

const SAMPLE_TS_DIFF = [
  '--- a/src/route.ts',
  '+++ b/src/route.ts',
  '@@ -10,10 +10,12 @@ export function resolveExit(profile: Profile): ExitTarget {',
  '   if (profile.exit === "none") {',
  '     return { kind: "blocked", reason: "offline" }',
  '   }',
  '-  const host = "127.0.0.1"',
  '-  const port = 8080',
  '-  return connect(host, port, { timeoutMs: 3000 })',
  '+  const host = profile.exitHost ?? "10.0.0.1"',
  '+  const port = profile.exitPort ?? 443',
  '+  if (!isAllowedHost(host)) {',
  '+    throw new Error(`Refused non-isolated host: ${host}`)',
  '+  }',
  '+  return connect(host, port, { timeoutMs: 5000, failClosed: true })',
  ' }',
  '@@ -42,7 +44,7 @@ export function probeEndpoint(url: string): Promise<boolean> {',
  '   const controller = new AbortController()',
  '-  const timer = setTimeout(() => controller.abort(), 4000)',
  '+  const timer = setTimeout(() => controller.abort(), 8000)',
  '   try {',
  '     const res = await fetch(url, { signal: controller.signal })',
  '     return res.ok',
  '',
].join('\n')

function sampleReviewDiff(path: string): string {
  if (path.endsWith('.ts') || path.endsWith('.tsx')) return SAMPLE_TS_DIFF
  return SAMPLE_MCP_DIFF
}


export function previewProjectsApi(
  stateOf: (id: string) => ProfileState,
  later: <T>(value: T) => Promise<T>,
  /** A project was added or removed. */
  onCount: () => void,
): ProjectsApi {
  const changed = (id: string) => {
    onCount()
    return later(sampleProjects(id, stateOf(id)))
  }
  const notify = (id: string) => {
    const change = { id, projects: sampleProjects(id, stateOf(id)) }
    for (const l of listeners) l(change)
  }
  const fromMachine = (id: string, name: string, parent: string | null) => {
    const place = parent ? chosenTokens.get(parent) : `/Users/you/anclav/${id}`
    if (!place) return Promise.reject(new CoreError({ kind: 'invalid', code: 'chooseFolderAgain' }))
    if (parent) chosenTokens.delete(parent)
    const copying = project(id, name, 'syncing', { hostPath: `${place}/${name}`, files: 0, pending: 1480 })
    bound[id] = [...(bound[id] ?? []), copying]
    setTimeout(() => {
      Object.assign(copying, { live: 'synced', files: 1480, pending: 0 })
      notify(id)
    }, FIRST_COPY_MS)
    return changed(id)
  }
  return {
    ...previewMachineProjectsApi(stateOf, later, fromMachine),
    listProjects: id => later(sampleProjects(id, stateOf(id))),
    listHostDirs(path, showHidden) {
      const listing = sampleListing(path, showHidden)
      if (!listing) return Promise.reject(new CoreError({ kind: 'notFound', code: 'missing', params: { path: path ?? '' } }))
      return later(listing)
    },
    chooseHostDir(_id, path) {
      const listing = sampleListing(path, true)
      const resolved = listing ? listing.current : path
      if (resolved === '/' || resolved === SAMPLE_HOME) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'projectHome', params: { folder: resolved } }))
      }
      const token = `sample-host-${nextToken++}`
      chosenTokens.set(token, resolved)
      return later({ token, path: resolved, name: resolved.split('/').pop() ?? 'project' })
    },
    chooseProjectFolder: () => {
      chosenTokens.set(PICKED.token, PICKED.path)
      return later({ ...PICKED, name: 'new-app' })
    },
    addProject(id, token, name, ignore) {
      const folder = chosenTokens.get(token)
      if (!folder) return Promise.reject(new CoreError({ kind: 'invalid', code: 'chooseFolderAgain' }))
      chosenTokens.delete(token)
      const named = name || (folder.split('/').pop() ?? 'project')
      if ((bound[id] ?? []).some(p => p.name === named)) {
        return Promise.reject(new CoreError({ kind: 'invalid', code: 'projectExists', params: { name: named } }))
      }
      bound[id] = [...(bound[id] ?? []), project(id, named, 'synced', { hostPath: folder, ignore })]
      return changed(id)
    },
    removeProject(id, name) {
      bound[id] = (bound[id] ?? []).filter(p => p.name !== name)
      return changed(id)
    },
    revealProject: () => later(undefined),
    projectFiles(id, name) {
      const p = (bound[id] ?? []).find(q => q.name === name)
      return later({ conflicts: p?.conflicts ?? [], heldBack: p?.heldBack ?? [], guestKept: p?.guestKept ?? [], toReview: p?.toReview ?? [] })
    },
    projectReview: (_id, _name, path) => {
      const diff = sampleReviewDiff(path)
      return later({ path, hash: 'sample', size: diff.length, diff })
    },
    projectAccept(id, name, path) {
      const p = (bound[id] ?? []).find(q => q.name === name)
      if (p) p.toReview = p.toReview.filter(f => f !== path)
      notify(id)
      return later(undefined)
    },
    onProjects(listener) {
      listeners.add(listener)
      return () => listeners.delete(listener)
    },
  }
}
