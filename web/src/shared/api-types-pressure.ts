/* Host RAM, CPU, and disk pressure telemetry (`host_pressure` command). */

export type PressureLevel = 'none' | 'elevated' | 'severe'

export type PressureKind = 'memory' | 'cpu' | 'disk'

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
  heaviestProfiles: HeavyMachine[]
  severeSince: Partial<Record<PressureKind, number>>
}

export type HostPressureApi = {
  /** Reads current host memory, CPU, and disk pressure plus heaviest local VMs. */
  hostPressure(): Promise<HostPressure>
}
