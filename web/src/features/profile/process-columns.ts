/* The process monitor's views and columns as plain data (the person's
   «Activity Monitor» layout, adapted to a Linux machine): each view's
   columns in their first order, what each column shows and how it reads,
   and which further numbers it needs from the machine. A number the machine
   did not read for one process is a dash, never a zero. */
import type { ProcessDetail, ProcessReads, ProcessRow } from '~/shared/api'
import { fixedNumber, memoryText, sizeText } from '~/shared/format'
import { num, t } from '~/shared/i18n'

import { cpuWord, upWord } from './process-table'

export type ProcessTab = ProcessDetail
export const PROCESS_TABS: readonly ProcessTab[] = ['cpu', 'memory', 'disk', 'network']

export type ColumnKey =
  | 'name' | 'cpu' | 'cpuTime' | 'threads' | 'wakeups' | 'pid' | 'user' | 'memory' | 'openFiles'
  | 'diskWritten' | 'diskRead' | 'netSent' | 'netReceived' | 'packetsOut' | 'packetsIn' | 'up'

export type Column = {
  key: ColumnKey
  label: string
  /** What its numbers mean (a hover hint on its heading). */
  hint?: string
  /** Numbers sit at the right. */
  end: boolean
  /** Its width at first, in pixels; the name's is the room left. */
  width: number
  /** `times`: only a machine that reads the further numbers has it
   *  (`ProcessReads.times`); `null`: every machine has it. */
  needs: 'times' | null
  /** The costlier numbers it shows, read only while it is shown. */
  detail?: ProcessDetail
  /** What it sorts by: a number, a text, or nothing read. */
  value: (r: ProcessRow) => number | string | null
  /** What it shows. */
  text: (r: ProcessRow) => string
}

const DASH = '—'
const MS_PER_S = 1000
const S_PER_MIN = 60
const MIN_PER_H = 60

/** Processor time: «4.2 s», «12:05», «1:02:35». */
export function cpuTimeWord(ms: number): string {
  const seconds = Math.floor(ms / MS_PER_S)
  if (seconds < S_PER_MIN) return t('{n} s', { n: fixedNumber(ms / MS_PER_S, 1) })
  const s = String(seconds % S_PER_MIN).padStart(2, '0')
  const minutes = Math.floor(seconds / S_PER_MIN)
  if (minutes < MIN_PER_H) return `${minutes}:${s}`
  return `${Math.floor(minutes / MIN_PER_H)}:${String(minutes % MIN_PER_H).padStart(2, '0')}:${s}`
}

const count = (n: number | null) => (n === null ? DASH : num(n, 0))
const bytes = (n: number | null) => (n === null ? DASH : sizeText(n))

/** Every column, by its key. */
export const COLUMNS: Record<ColumnKey, Column> = {
  name: { key: 'name', label: t('Name'), end: false, width: 240, needs: null, value: r => r.name, text: r => r.name },
  cpu: {
    key: 'cpu', label: t('% CPU'), hint: t('Processor use: 100 % is one full core'), end: true, width: 76,
    needs: null, value: r => r.cpu, text: r => cpuWord(r.cpu),
  },
  cpuTime: {
    key: 'cpuTime', label: t('CPU Time'), hint: t('How long the processor has worked for it since it started'), end: true,
    width: 84, needs: 'times', value: r => r.cpuTime, text: r => (r.cpuTime === null ? DASH : cpuTimeWord(r.cpuTime)),
  },
  threads: {
    key: 'threads', label: t('Threads'), hint: t('How many threads it runs'), end: true, width: 64,
    needs: 'times', value: r => r.threads, text: r => count(r.threads),
  },
  wakeups: {
    key: 'wakeups', detail: 'cpu', label: t('Wakeups'), hint: t('How many times a second its threads went to sleep and woke up'),
    end: true, width: 96, needs: 'times', value: r => r.wakeups, text: r => count(r.wakeups),
  },
  pid: {
    key: 'pid', label: t('PID'), hint: t("The program's number in the machine"), end: true, width: 64,
    needs: null, value: r => r.pid, text: r => String(r.pid),
  },
  user: {
    key: 'user', label: t('User'), hint: t('Who the program runs as inside the machine'), end: false, width: 104,
    needs: null, value: r => r.user, text: r => r.user,
  },
  memory: {
    key: 'memory', label: t('Memory'), hint: t('Memory the program holds now'), end: true, width: 84,
    needs: null, value: r => r.memory, text: r => memoryText(r.memory),
  },
  openFiles: {
    key: 'openFiles', detail: 'memory', label: t('Open Files'), hint: t('Files, connections and pipes it holds open'), end: true,
    width: 104, needs: 'times', value: r => r.openFiles, text: r => count(r.openFiles),
  },
  diskWritten: {
    key: 'diskWritten', detail: 'disk', label: t('Bytes Written'), hint: t('Written to the disk since it started'), end: true,
    width: 112, needs: 'times', value: r => r.diskWritten, text: r => bytes(r.diskWritten),
  },
  diskRead: {
    key: 'diskRead', detail: 'disk', label: t('Bytes Read'), hint: t('Read from the disk since it started'), end: true,
    width: 112, needs: 'times', value: r => r.diskRead, text: r => bytes(r.diskRead),
  },
  netSent: {
    key: 'netSent', detail: 'network', label: t('Sent Bytes'), hint: t('Sent over its TCP connections'), end: true,
    width: 112, needs: 'times', value: r => r.netSent, text: r => bytes(r.netSent),
  },
  netReceived: {
    key: 'netReceived', detail: 'network', label: t('Received Bytes'), hint: t('Received over its TCP connections'), end: true,
    width: 120, needs: 'times', value: r => r.netReceived, text: r => bytes(r.netReceived),
  },
  packetsOut: {
    key: 'packetsOut', detail: 'network', label: t('Sent Packets'), hint: t('TCP packets it sent'), end: true,
    width: 104, needs: 'times', value: r => r.packetsOut, text: r => count(r.packetsOut),
  },
  packetsIn: {
    key: 'packetsIn', detail: 'network', label: t('Received Packets'), hint: t('TCP packets it received'), end: true,
    width: 112, needs: 'times', value: r => r.packetsIn, text: r => count(r.packetsIn),
  },
  up: {
    key: 'up', label: t('Running for'), hint: t('How long it has been running'), end: true, width: 80,
    needs: null, value: r => r.up, text: r => upWord(r.up),
  },
}

/** Each view's columns in their first order; those after `shown` start hidden. */
export const TAB_COLUMNS: Record<ProcessTab, { shown: ColumnKey[]; hidden: ColumnKey[]; sort: ColumnKey }> = {
  cpu: { shown: ['name', 'cpu', 'cpuTime', 'threads', 'wakeups', 'pid', 'user'], hidden: ['memory', 'up'], sort: 'cpu' },
  memory: { shown: ['name', 'memory', 'threads', 'openFiles', 'pid', 'user'], hidden: ['cpu', 'up'], sort: 'memory' },
  disk: { shown: ['name', 'diskWritten', 'diskRead', 'pid', 'user'], hidden: ['cpu', 'memory', 'up'], sort: 'diskWritten' },
  network: {
    shown: ['name', 'netSent', 'netReceived', 'packetsOut', 'packetsIn', 'pid', 'user'],
    hidden: ['cpu', 'memory', 'up'], sort: 'netReceived',
  },
}

export function tabLabel(tab: ProcessTab): string {
  switch (tab) {
    case 'cpu': return t('CPU', undefined, 'process view')
    case 'memory': return t('Memory')
    case 'disk': return t('Disk')
    case 'network': return t('Network')
  }
}

/** Whether the machine can give a column: an older one never reads the
 *  further numbers (before its first sample, every column is offered). */
export function columnAvailable(key: ColumnKey, reads: ProcessReads | null): boolean {
  const needs = COLUMNS[key].needs
  return needs === null || reads === null || reads.times
}

/** Whether a view has anything to show on this machine: the disk and
 *  network views need the further numbers. */
export function tabAvailable(tab: ProcessTab, reads: ProcessReads | null): boolean {
  return tab === 'cpu' || tab === 'memory' || reads === null || reads.times
}
