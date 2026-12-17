/* Sample processes for the preview (`api-preview.ts`): a machine with an
   agent at work, numbers that move a little each second, a process that
   ends when asked and one that does not until it is ended at once; the
   further numbers of the views a watch names. */
import type { CoreApi, ProcessDetail, ProcessRow, ProcessSample } from './api-types'
import { GIB, MIB } from './format'

const TICK_MS = 1000
const CORES = 4
const MEMORY_TOTAL = 4 * GIB

type Base = Pick<ProcessRow, 'pid' | 'name' | 'args' | 'user' | 'cpu' | 'memory' | 'kind'>
type Seed = Base & { up: number; stubborn?: boolean }

const SEEDS: Seed[] = [
  { pid: 1, name: 'systemd', args: '', user: 'root', cpu: 2, memory: 12 * MIB, up: 7_500, kind: 'protected' },
  { pid: 214, name: 'systemd-journald', args: '', user: 'root', cpu: 1, memory: 9 * MIB, up: 7_498, kind: 'system' },
  { pid: 240, name: 'systemd-udevd', args: '', user: 'root', cpu: 0, memory: 6 * MIB, up: 7_498, kind: 'system' },
  { pid: 402, name: 'guest-agent', args: '', user: 'root', cpu: 3, memory: 4 * MIB, up: 7_497, kind: 'protected' },
  { pid: 418, name: 'sshd', args: '-i', user: 'root', cpu: 0, memory: 7 * MIB, up: 7_497, kind: 'system' },
  { pid: 503, name: 'cron', args: '-f', user: 'root', cpu: 0, memory: 3 * MIB, up: 7_496, kind: 'system' },
  { pid: 1180, name: 'bash', args: '-l', user: 'dev', cpu: 0, memory: 5 * MIB, up: 3_620, kind: 'user' },
  { pid: 1204, name: 'claude', args: '--resume', user: 'dev', cpu: 180, memory: 412 * MIB, up: 3_580, kind: 'user' },
  { pid: 1231, name: 'node', args: '/home/dev/work/app/node_modules/.bin/vite --port 5173', user: 'dev', cpu: 64, memory: 236 * MIB, up: 2_400, kind: 'user' },
  { pid: 1302, name: 'esbuild', args: '--service=0.25.0 --ping', user: 'dev', cpu: 12, memory: 41 * MIB, up: 2_399, kind: 'user', stubborn: true },
  { pid: 1440, name: 'python3', args: '-m pytest -q tests/test_api.py', user: 'dev', cpu: 420, memory: 128 * MIB, up: 46, kind: 'user' },
  { pid: 1502, name: 'sleep', args: '300', user: 'dev', cpu: 0, memory: 1 * MIB, up: 12, kind: 'user' },
]

let live = SEEDS.map(s => ({ ...s }))
/** Asked to end: gone at the next tick, unless stubborn. */
const ending = new Set<number>()

function jitter(v: number): number {
  return Math.max(0, Math.round(v * (0.6 + Math.random() * 0.8)))
}

const KB = 1024
const MS_PER_S = 1000
/** A process's further numbers in the preview, made from its pid and age. */
function further(p: Seed, details: readonly ProcessDetail[]): Omit<ProcessRow, keyof Base | 'started' | 'up'> {
  const has = (d: ProcessDetail) => details.includes(d)
  const net = has('network') && p.kind === 'user'
  return {
    cpuTime: Math.round(p.up * p.cpu * MS_PER_S / 1000 / 4),
    threads: 1 + (p.pid % 9),
    wakeups: has('cpu') ? jitter(p.pid % 40) : null,
    openFiles: has('memory') ? 4 + (p.pid % 60) : null,
    diskRead: has('disk') ? p.memory * 3 : null,
    diskWritten: has('disk') ? (p.pid % 7) * 512 * KB : null,
    netSent: has('network') ? (net ? p.up * 900 : 0) : null,
    netReceived: has('network') ? (net ? p.up * 12_000 : 0) : null,
    packetsOut: has('network') ? (net ? p.up * 3 : 0) : null,
    packetsIn: has('network') ? (net ? p.up * 9 : 0) : null,
  }
}

function sample(details: readonly ProcessDetail[]): ProcessSample {
  live = live.filter(p => !ending.has(p.pid) || p.stubborn)
  ending.clear()
  for (const p of live) p.up += 1
  const processes: ProcessRow[] = live.map(p => ({
    pid: p.pid, started: p.pid * 7, name: p.name, args: p.args, user: p.user,
    cpu: jitter(p.cpu), memory: p.memory, up: p.up, kind: p.kind, ...further(p, details),
  }))
  const used = processes.reduce((m, p) => m + p.memory, 0) + 600 * MIB
  return {
    cpu: Math.min(CORES * 1000, processes.reduce((c, p) => c + p.cpu, 0)),
    cores: CORES,
    memoryUsed: used,
    memoryTotal: MEMORY_TOTAL,
    processes,
    reads: { times: true, details: [...details], networkUnsupported: false },
  }
}

export const previewProcessesApi: Pick<CoreApi, 'watchProcesses' | 'signalProcess' | 'trayFit' | 'trayClose' | 'trayOpenMain'
  | 'trayOpenSettings' | 'trayOpenProfile' | 'trayQuit' | 'onOpenProfile' | 'onOpenSettings' | 'processWindowShow'
  | 'processWindowProfile' | 'processWindowClose'> = {
  processWindowShow: () => Promise.resolve(),
  processWindowProfile: () => Promise.resolve({ id: 'client-a', name: 'Client A', state: 'running' }),
  processWindowClose: () => Promise.resolve(),
  trayFit: () => Promise.resolve(),
  trayClose: () => Promise.resolve(),
  trayOpenMain: () => Promise.resolve(),
  trayOpenSettings: () => Promise.resolve(),
  trayOpenProfile: () => Promise.resolve(),
  trayQuit: () => Promise.resolve(),
  onOpenProfile: () => () => {},
  onOpenSettings: () => () => {},
  watchProcesses(_id, details, onEvent) {
    const timer = setInterval(() => onEvent({ kind: 'sample', sample: sample(details) }), TICK_MS)
    return Promise.resolve({ close: () => Promise.resolve(clearInterval(timer)) })
  },
  signalProcess(_id, pid, _started, force) {
    const p = live.find(x => x.pid === pid)
    if (!p) return Promise.resolve('gone')
    if (p.kind === 'protected') return Promise.resolve('protected')
    if (force) live = live.filter(x => x.pid !== pid)
    else ending.add(pid)
    return Promise.resolve('sent')
  },
}
