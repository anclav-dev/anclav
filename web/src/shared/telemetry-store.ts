/* In-memory pub/sub syncing opt-in telemetry state across UI surfaces
   (first-run `TelemetryPrompt` and Settings `TelemetryRow`). */
import type { TelemetryView } from './api-types-settings'

type TelemetryListener = (view: TelemetryView) => void

const listeners = new Set<TelemetryListener>()

export function publishTelemetryState(view: TelemetryView): void {
  for (const listener of listeners) listener(view)
}

export function subscribeTelemetryState(listener: TelemetryListener): () => void {
  listeners.add(listener)
  return () => { listeners.delete(listener) }
}
