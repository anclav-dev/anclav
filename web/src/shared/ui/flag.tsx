/* A country's flag, drawn (no emoji in the interface): the bundled flat SVG
   of its two-letter code (`shared/flag-svgs.ts`, loaded the first time it
   shows, then kept), 3:2 at the size of the icons beside it — 21 × 14 —
   with 2 px corners and a faint hairline so a white flag does not melt into
   the dark. A code it does not know draws nothing: the code or the country's
   name beside it still says it. Decorative: the words next to it are what a
   screen reader reads.

       <Flag code="US" /> US */
import { useEffect, useState } from 'react'

import { FLAG_SVGS } from '~/shared/flag-svgs'
import { cn } from '~/shared/lib/cn'

/** Flags already loaded, by code: a second one of the same country draws at once. */
const loaded = new Map<string, string>()

function urlOf(svg: string): string {
  return `data:image/svg+xml,${encodeURIComponent(svg)}`
}

export function Flag({ code, className }: { code: string | null | undefined; className?: string }) {
  const key = code?.trim().toUpperCase() ?? ''
  const load = FLAG_SVGS[key]
  const [svg, setSvg] = useState<{ key: string; url: string } | null>(null)
  useEffect(() => {
    if (!load || loaded.has(key)) return
    let live = true
    load().then(m => {
      loaded.set(key, urlOf(m.default))
      if (live) setSvg({ key, url: urlOf(m.default) })
    }, () => undefined)
    return () => { live = false }
  }, [key, load])
  if (!load) return null
  const url = loaded.get(key) ?? (svg?.key === key ? svg.url : null)
  return (
    <span aria-hidden data-flag={key}
      className={cn('inline-flex h-3.5 w-[21px] shrink-0 overflow-hidden rounded-xs bg-muted outline outline-1 -outline-offset-1 outline-border', className)}>
      {url ? <img src={url} alt="" draggable={false} className="size-full object-cover" /> : null}
    </span>
  )
}
