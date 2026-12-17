/* The keys bound to each action right now, for a hint's keycap
   (`shared/ui/hint.tsx`). Kept apart from `use-keybindings` (which saves
   through the core) so the plain controls that show keys need nothing of the
   core: `ui-settings` publishes the kept rebindings before the first render,
   `useKeybindings` every change. A hint reads it when it opens. */
import { readOverrides, resolveBindings, type Overrides } from './keybindings'

let overrides: Overrides = {}

export function publishKeyOverrides(next: Record<string, string>): void {
  overrides = readOverrides(JSON.stringify(next))
}

/** The raw shortcut bound to `action` («mod+shift+s»); empty — none. */
export function boundKeys(action: string): string {
  return resolveBindings(overrides)[action] ?? ''
}
