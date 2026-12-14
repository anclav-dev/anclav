/* The frame every terminal screen sits in (a profile's pane, its own window, the
   settings' preview): the theme's background, a border, the padding; in a
   pane (`flush`) it fills the pane edge to edge, the pane's hairlines its
   border. Loads no xterm. */
import { useMemo, type CSSProperties, type ReactNode } from 'react'

import type { TerminalSettings } from '~/shared/api'
import { cn } from '~/shared/lib/cn'
import { useAppearance } from '~/shared/useAppearance'

import { themeColours } from './themes'

export function TerminalFrame({ theme, flush = false, className, style, children }: {
  theme: TerminalSettings['theme']
  flush?: boolean
  className?: string
  style?: CSSProperties
  children: ReactNode
}) {
  const { colors } = useAppearance()
  const background = useMemo(() => {
    void colors.background
    return themeColours(theme).background
  }, [theme, colors.background])
  return (
    <div className={cn('relative flex min-h-0 flex-col overflow-hidden p-3 overscroll-contain', !flush && 'rounded-lg border border-border', className)}
      style={{ ...style, ...(background ? { backgroundColor: background } : null) }}>
      {children}
    </div>
  )
}
