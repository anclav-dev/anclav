/* The sizes a device is offered in, for a profile's page: every count of cores the computer can give, memory up to all
   of the computer's memory and disk in the usual steps, all within what the
   core accepts now (`Sizes`). A value a profile already has stays in its list
   even when it is not a step. Memory above what the computer gives
   comfortably, a disk larger than the free space and every core are offered
   with a warning. */
import type { Sizes } from './api-types'
import { tn } from './i18n'
import { MIB_PER_GB, sizeWords } from './size-words'
import type { SelectOption } from './ui/option-select'

const MEMORY_GB = [1, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128]
const DISK_GB = [8, 16, 32, 64, 128, 256, 512, 1024, 2048, 4096, 8192, 16384]
const RECOMMENDED_CORE_STEPS = [1, 2, 4, 6, 8]
const RECOMMENDED_MEMORY_GB = [1, 2, 3, 4, 6, 8, 12, 16]
const RECOMMENDED_DISK_GB = [16, 32, 64, 128, 256]

/** Hardware-aware default resources matching `anclav_domain::Resources::recommended`. */
export function recommendedResources(sizes: Sizes): { cores: number; memoryMib: number; diskMib: number } {
  const maxCores = Math.max(1, sizes.maxCores)
  const safeMaxCores = maxCores > 1 ? maxCores - 1 : 1
  const coreTarget = Math.min(safeMaxCores, Math.max(maxCores >= 4 ? 2 : 1, Math.floor(maxCores / 2)))
  const cores = [...RECOMMENDED_CORE_STEPS].reverse().find(c => c <= coreTarget) ?? 1

  const maxMem = Math.max(sizes.minMemoryMib, sizes.maxMemoryMib)
  const safeMem = Math.min(sizes.comfortableMemoryMib, maxMem)
  const memTarget = Math.min(Math.floor(maxMem / 4), safeMem)
  const memStep = [...RECOMMENDED_MEMORY_GB].reverse().find(g => g * MIB_PER_GB <= memTarget)
  const memoryMib = memStep !== undefined
    ? memStep * MIB_PER_GB
    : MIB_PER_GB <= safeMem
      ? MIB_PER_GB
      : Math.max(sizes.minMemoryMib, Math.min(safeMem, maxMem))

  const maxDisk = Math.max(sizes.minDiskMib, sizes.maxDiskMib)
  const safeDisk = Math.min(sizes.comfortableDiskMib, maxDisk)
  let diskMib: number
  if (safeDisk < sizes.minDiskMib) {
    diskMib = sizes.minDiskMib
  } else {
    const diskTarget = Math.floor(safeDisk / 2)
    const diskStep = [...RECOMMENDED_DISK_GB].reverse().find(g => g * MIB_PER_GB <= diskTarget)
    if (diskStep !== undefined) diskMib = diskStep * MIB_PER_GB
    else if (RECOMMENDED_DISK_GB[0] * MIB_PER_GB <= safeDisk) diskMib = RECOMMENDED_DISK_GB[0] * MIB_PER_GB
    else diskMib = Math.max(sizes.minDiskMib, Math.floor(safeDisk / MIB_PER_GB) * MIB_PER_GB)
  }

  return { cores, memoryMib, diskMib }
}

/** The steps within `min`–`max`, with `extra` values (the current one, the
 *  largest the computer gives) kept, in order. */
function within(steps: number[], min: number, max: number, ...extra: number[]): number[] {
  const offered = steps.filter(v => v >= min && v <= max)
  for (const v of extra) if (!offered.includes(v)) offered.push(v)
  return offered.sort((a, b) => a - b)
}

const option = (value: number, label: string, warning = false): SelectOption<string> =>
  ({ value: String(value), label, ...(warning ? { warning } : {}) })

/** Whether this much memory is more than the computer gives without slowing
 *  down (the core's rule, `ResourceLimits::memory_above_comfortable`). */
export const memoryAboveComfort = (sizes: Sizes, memoryMib: number): boolean => memoryMib > sizes.comfortableMemoryMib

/** Whether this disk is larger than the computer has free (the core's rule,
 *  `ResourceLimits::disk_above_free`). */
export const diskAboveFree = (sizes: Sizes, diskMib: number): boolean => diskMib > sizes.comfortableDiskMib

/** Whether this is every core the computer has (`ResourceLimits::is_all_cores`). */
export const isAllCores = (sizes: Sizes, cores: number): boolean => cores >= sizes.maxCores

export function coreOptions(sizes: Sizes, current: number): SelectOption<string>[] {
  const all = Array.from({ length: sizes.maxCores }, (_, i) => i + 1)
  return within(all, 1, sizes.maxCores, current)
    .map(n => option(n, tn(n, { one: '{n} core', other: '{n} cores' }), isAllCores(sizes, n)))
}

export function memoryOptions(sizes: Sizes, currentMib: number): SelectOption<string>[] {
  const steps = MEMORY_GB.map(n => n * MIB_PER_GB)
  return within(steps, sizes.minMemoryMib, sizes.maxMemoryMib, currentMib, sizes.maxMemoryMib)
    .map(m => option(m, sizeWords(m), memoryAboveComfort(sizes, m)))
}

export function diskOptions(sizes: Sizes, currentMib: number): SelectOption<string>[] {
  const steps = DISK_GB.map(n => n * MIB_PER_GB)
  return within(steps, sizes.minDiskMib, sizes.maxDiskMib, currentMib).map(n => option(n, sizeWords(n), diskAboveFree(sizes, n)))
}
