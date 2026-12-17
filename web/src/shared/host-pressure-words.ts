/* The words of the host pressure notice: who loads this computer — anclav's
   machines, other programs, or both — and what helps. The core tells the
   cause from the machines' share of the whole processor or memory, with
   thresholds and hysteresis (`apps/desktop/src/host_pressure_cause.rs`); the
   page only words it. Stopping a machine is offered only where the machines
   carry a real part of the load. */
import type { HeavyMachine, HostPressure, LoadShare, PressureKind } from './api-types'
import { num, t } from './i18n'
import { memoryText, sizeText } from './format'

type LoadKind = 'memory' | 'cpu'

const shareOf = (kind: LoadKind, pressure: HostPressure): LoadShare | undefined =>
  kind === 'cpu' ? pressure.cpuShare : pressure.memoryShare

/** Whether the machines carry a real part of this kind's load. */
function machinesCarry(kind: LoadKind, pressure: HostPressure): boolean {
  const cause = shareOf(kind, pressure)?.cause
  return cause === 'machines' || cause === 'mixed'
}

/** A share of a whole resource: «34%», «less than 1%». */
export function percentWord(percent: number): string {
  return percent < 1 ? t('less than 1%') : t('{n}%', { n: num(Math.round(percent), 0) })
}

/** One machine's use, every number named: «2.8 GB of memory · processor 34%». */
export function machineUseWords(machine: HeavyMachine): string {
  const memory = memoryText(machine.memoryBytes)
  return machine.cpuPercent === undefined
    ? t('{memory} of memory', { memory })
    : t('{memory} of memory · processor {cpu}', { memory, cpu: percentWord(machine.cpuPercent) })
}

/** The notice's title: whose load it is when one resource is pressed. */
export function pressureTitle(kinds: readonly PressureKind[], pressure: HostPressure): string {
  if (kinds.length > 1) return t('High system load')
  const kind = kinds[0]
  if (kind === 'disk') return t('Low disk space')
  const cause = shareOf(kind, pressure)?.cause
  if (kind === 'cpu') {
    if (cause === 'machines') return t('anclav machines are loading the processor')
    if (cause === 'other_programs') return t('Processor busy with other programs')
    return t('High CPU load')
  }
  if (cause === 'machines') return t('anclav machines are using a lot of memory')
  if (cause === 'other_programs') return t('Memory taken by other programs')
  return t('High memory usage')
}

function cpuSentence(share: LoadShare | undefined): string {
  if (!share) return t('This computer’s processor is under sustained heavy load.')
  const part = percentWord(share.machinesPercent)
  switch (share.cause) {
    case 'machines':
      return t('anclav machines are using {part} of this computer’s processor. Stop one you don’t need to restore responsiveness.', { part })
    case 'mixed':
      return t('The processor is loaded both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.', { part })
    case 'other_programs':
      return t('This computer is loaded by other programs: anclav machines use {part} of the processor. Close programs you don’t need.', { part })
  }
}

function memorySentence(share: LoadShare | undefined): string {
  if (!share) return t('This computer is running low on memory.')
  const part = percentWord(share.machinesPercent)
  switch (share.cause) {
    case 'machines':
      return t('anclav machines are holding {part} of this computer’s memory. Stop one you don’t need to free memory.', { part })
    case 'mixed':
      return t('Memory is taken both by anclav machines ({part} of it) and by other programs. Stopping a machine you don’t need will help only partly.', { part })
    case 'other_programs':
      return t('Memory is taken by other programs: anclav machines hold {part} of it. Close programs you don’t need.', { part })
  }
}

function diskSentence(diskFreeBytes?: number): string {
  return diskFreeBytes !== undefined
    ? t('Only {free} free on this computer’s disk. Free up space or stop unused machines to avoid write errors.', { free: sizeText(diskFreeBytes) })
    : t('This computer’s disk is nearly full. Free up space or stop unused machines to avoid write errors.')
}

/** One sentence per pressed resource, each saying whose load it is. */
export function pressureSentences(kinds: readonly PressureKind[], pressure: HostPressure): string[] {
  return kinds.map(kind => {
    if (kind === 'disk') return diskSentence(pressure.diskFreeBytes)
    return kind === 'cpu' ? cpuSentence(pressure.cpuShare) : memorySentence(pressure.memoryShare)
  })
}

/** The machines worth offering to stop, heaviest first (the core's order):
 *  none unless the machines carry a real part of a pressed processor or memory. */
export function machinesToOffer(kinds: readonly PressureKind[], pressure: HostPressure): HeavyMachine[] {
  const carry = kinds.some(kind => kind !== 'disk' && machinesCarry(kind, pressure))
  return carry ? pressure.heaviestProfiles : []
}
