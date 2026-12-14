/* Official brand SVG fallback marks for external apps when a native macOS `.app`
   PNG (`iconDataUrl`) is unavailable (browser preview or CLI-only tools).
   In desktop `anclav.app`, real macOS `.app` icons are always extracted and
   preferred; here we reuse only verified official `HarnessIcon` marks and fall
   back to calm neutral Lucide icons instead of hand-drawn placeholders. */
import type { ReactNode } from 'react'
import { AppWindowIcon, TerminalIcon } from 'lucide-react'

import type { ExternalAppKind } from '~/shared/api'
import { cn } from '~/shared/lib/cn'
import { HarnessIcon } from '~/shared/ui/harness-icon'

const HARNESS_MAP: Record<string, { id: string; title: string }> = {
  claude: { id: 'claude-code', title: 'Claude' },
  codex: { id: 'codex', title: 'Codex' },
  opencode: { id: 'opencode', title: 'OpenCode' },
  cursor: { id: 'cursor', title: 'Cursor' },
  antigravity: { id: 'antigravity', title: 'Antigravity' },
}

const CLI_APPS = new Set(['herdr', 'cmux'])

export function ExternalAppGlyph({ id, kind: _kind, className }: {
  id?: string
  kind: ExternalAppKind
  className?: string
}): ReactNode {
  if (id) {
    const harness = HARNESS_MAP[id]
    if (harness) {
      return (
        <span data-app-glyph={id} className={cn('inline-flex shrink-0 items-center justify-center', className)}>
          <HarnessIcon id={harness.id} title={harness.title} className="size-full" />
        </span>
      )
    }
    if (CLI_APPS.has(id)) {
      return <TerminalIcon aria-hidden data-app-glyph={id} className={cn('shrink-0 text-muted-foreground', className)} />
    }
  }
  return <AppWindowIcon aria-hidden data-app-glyph={id ?? 'app'} className={cn('shrink-0 text-muted-foreground', className)} />
}
