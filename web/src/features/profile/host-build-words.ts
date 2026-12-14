/* Pure formatting helpers for `HostBuildSection`. */
import type { HostBuildProject } from '~/shared/api'
import type { DotTone } from '~/shared/ui/dot'

const SHORT_DIGEST_LEN = 8
const MAX_SHOWN_SCRIPTS = 3

export function shortDigest(digest: string): string {
  return digest.slice(0, SHORT_DIGEST_LEN)
}

export function splitChangedScripts(scripts: string[]): { shown: string[]; remaining: number } {
  const shown = scripts.slice(0, MAX_SHOWN_SCRIPTS)
  return { shown, remaining: Math.max(0, scripts.length - shown.length) }
}

export function projectDotTone(state: HostBuildProject['state']): DotTone {
  switch (state) {
    case 'approved': return 'ok'
    case 'needsApproval': return 'attention'
    case 'unreadable': return 'broken'
    case 'none': return 'off'
  }
}
