/* Renders heavy content (a highlighted diff) only while it is near the
   scroll viewport. Far away it is replaced by an empty box of the height it
   last had, so the scrollbar does not jump. A list of hundreds of diffs then
   keeps only a screenful or two mounted instead of all of them. */
import { useEffect, useRef, useState, type ReactNode } from 'react'

/** How far beyond the viewport content is already mounted. */
const MARGIN = '1200px 0px'

export function NearView({ children, estimate, root = null }: {
  children: ReactNode
  /** Height in px before the content was ever shown. */
  estimate: number
  /** Scroll container for `IntersectionObserver` (`null` = browser viewport). */
  root?: Element | null
}) {
  const box = useRef<HTMLDivElement>(null)
  // The height the box keeps while its content is away: the last one seen.
  const [view, setView] = useState({ near: false, height: estimate })
  useEffect(() => {
    const el = box.current
    if (!el || typeof IntersectionObserver === 'undefined') {
      setView(v => ({ ...v, near: true }))
      return
    }
    const observer = new IntersectionObserver(entries => {
      for (const entry of entries) {
        const seen = !entry.isIntersecting && el.offsetHeight ? el.offsetHeight : null
        setView(v => ({ near: entry.isIntersecting, height: seen ?? v.height }))
      }
    }, { root, rootMargin: MARGIN })
    observer.observe(el)
    return () => observer.disconnect()
  }, [root])
  return (
    <div ref={box} className="shrink-0" style={view.near ? undefined : { height: view.height }}>
      {view.near ? children : null}
    </div>
  )
}
