/* Host RAM, CPU, and disk pressure telemetry (`host_pressure` command). */

export type PressureLevel = 'none' | 'elevated' | 'severe'

export type PressureKind = 'memory' | 'cpu' | 'disk'

/** Whose load presses on the processor or the memory: anclav's machines,
 *  other programs on this computer, or both in comparable parts. */
export type PressureCause = 'machines' | 'mixed' | 'other_programs'

/** The machines' part of one whole resource (all cores, or all memory). */
export interface LoadShare {
  cause: PressureCause
  /** 0..100 percent of this computer's whole resource. */
  machinesPercent: number
}

export interface HeavyMachine {
  id: string
  name: string
  memoryBytes: number
  cpuPercent?: number
}

export interface HostPressure {
  memory: PressureLevel
  cpu: PressureLevel
  disk: PressureLevel
  diskFreeBytes?: number
  /** Present while `cpu` is not `none` and the machines' CPU use is known. */
  cpuShare?: LoadShare
  /** Present while `memory` is not `none`. */
  memoryShare?: LoadShare
  heaviestProfiles: HeavyMachine[]
  severeSince: Partial<Record<PressureKind, number>>
}

export type HostPressureApi = {
  /** Reads current host memory, CPU, and disk pressure plus heaviest local VMs. */
  hostPressure(): Promise<HostPressure>
}
