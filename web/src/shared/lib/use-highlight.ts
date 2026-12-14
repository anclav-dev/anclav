/* A text's coloured lines, once its grammar has loaded (`highlight.ts`).
   Until then, for a language without colours, and past `HIGHLIGHT_MAX`, the
   lines stay plain: the caller draws `null` (or the lines past the coloured
   ones) as text. */
import { useEffect, useMemo, useState } from 'react'
import type { HLJSApi } from 'highlight.js'

import type { LanguageId } from './code-language'
import { HIGHLIGHT_MAX, highlighter, paint, type Run } from './highlight'

/** The part that gets colours: whole lines, up to `HIGHLIGHT_MAX`. */
function colouredPart(text: string): string {
  if (text.length <= HIGHLIGHT_MAX) return text
  const end = text.lastIndexOf('\n', HIGHLIGHT_MAX)
  return end > 0 ? text.slice(0, end) : ''
}

export function useHighlight(text: string, id: LanguageId | null): Run[][] | null {
  const [ready, setReady] = useState<{ id: LanguageId; hljs: HLJSApi } | null>(null)
  useEffect(() => {
    if (!id) return
    let alive = true
    // A grammar that did not load leaves the text plain.
    highlighter(id).then(hljs => { if (alive) setReady({ id, hljs }) }, () => {})
    return () => { alive = false }
  }, [id])
  const part = colouredPart(text)
  return useMemo(
    () => (ready && ready.id === id && part ? paint(ready.hljs, part, ready.id) : null),
    [ready, id, part],
  )
}
