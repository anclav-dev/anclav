/* A machine's processor as a share of its own cores, from the app's meter
   (`api.usage`): the meter counts each process's share of ALL of this
   computer's logical cores, and tells how many there are (`Usage.cores`; the
   page cannot count them — WebKit caps `navigator.hardwareConcurrency`). One
   function for every place that shows it (the menu bar window, the top bar's
   memory popover). */

const PERCENT = 100

/** `cpu`: the meter's percent of the computer; `machineCores`: what the machine
 *  was given; `hostCores`: the computer's (0 when not told: then the meter's
 *  share is taken as it is). Clamped to 0..1. */
export function machineCpuShare(cpu: number, machineCores: number, hostCores: number): number {
  const machine = Math.max(1, machineCores)
  const share = (cpu / PERCENT) * (hostCores > 0 ? hostCores : machine) / machine
  return Math.min(1, Math.max(0, share))
}
