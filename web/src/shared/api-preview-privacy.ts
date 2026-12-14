/* Sample no-telemetry presets for the preview (`api-preview.ts`): every preset on
   for a new profile, one turned off and a host of the person's own on others.
   Never used by the app with its core. */
import type { PresetChange, PresetView, PrivacyView } from './api-types'
import { CoreError } from './core-errors'

/** The core's catalog (`crates/domain/src/privacy/catalog.rs`). */
const CATALOG: Omit<PresetView, 'on'>[] = [
  { id: 'claude-code', title: 'Claude Code' },
  { id: 'codex', title: 'Codex CLI' },
  { id: 'copilot', title: 'GitHub Copilot CLI' },
  { id: 'cursor', title: 'Cursor agent' },
  { id: 'kimi', title: 'Kimi Code' },
  { id: 'opencode', title: 'OpenCode' },
]

type Kept = { off: Set<string>; blocked: string[] }

const kept: Record<string, Kept> = {
  'client-a': { off: new Set(), blocked: ['metrics.example.com'] },
  personal: { off: new Set(['cursor']), blocked: [] },
}

function of(id: string): Kept {
  kept[id] ??= { off: new Set(), blocked: [] }
  return kept[id]
}

export function privacyOf(id: string): PrivacyView {
  const k = of(id)
  return {
    presets: CATALOG.map(p => ({ ...p, on: !k.off.has(p.id) })),
    blocked: k.blocked.map(name => ({ name, shown: name })),
  }
}

/** As the core: lowercase, no trailing dot, two labels or more, not an address. */
function hostOf(text: string): string {
  const name = text.trim().toLowerCase().replace(/\.$/, '')
  if (!/^([a-z0-9_-]{1,63}\.)+[a-z0-9_-]{1,63}$/.test(name) || /\.\d+$/.test(name)) {
    throw new CoreError({ kind: 'invalid', code: 'blockedHost' })
  }
  return name
}

export function changePresets(id: string, changes: PresetChange[]) {
  const k = of(id)
  for (const c of changes) {
    if (c.kind === 'set') {
      if (c.on) k.off.delete(c.preset)
      else k.off.add(c.preset)
    } else if (c.kind === 'block') {
      const name = hostOf(c.host)
      if (!k.blocked.includes(name)) k.blocked = [...k.blocked, name].sort()
    } else {
      k.blocked = k.blocked.filter(h => h !== c.host)
    }
  }
}
