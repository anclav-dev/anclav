/* Characters that change how text looks without showing themselves: controls,
   bidi overrides and isolates (U+202E turns «gpj.exe» around), zero-width and
   other format characters, line and paragraph separators. Text that comes
   from a machine (a diff, a path) shows each of them as its code, so nothing
   hides in it. A tab stays a tab. */

const HIDDEN = /[\p{Cc}\p{Cf}\p{Zl}\p{Zp}]/u
const TAB = '\t'

/** A run of plain text, or one hidden character shown by its code. */
export type TextPart = { text: string; hidden: false } | { text: string; hidden: true; code: string }

/** «U+202E». */
export function codeOf(ch: string): string {
  return `U+${(ch.codePointAt(0) ?? 0).toString(16).toUpperCase().padStart(4, '0')}`
}

export function isHidden(ch: string): boolean {
  return ch !== TAB && HIDDEN.test(ch)
}

export function textParts(text: string): TextPart[] {
  if (!text) return []
  if (!HIDDEN.test(text)) return [{ text, hidden: false }]
  const parts: TextPart[] = []
  let plain = ''
  for (const ch of text) {
    if (!isHidden(ch)) {
      plain += ch
      continue
    }
    if (plain) parts.push({ text: plain, hidden: false })
    plain = ''
    parts.push({ text: ch, hidden: true, code: codeOf(ch) })
  }
  if (plain) parts.push({ text: plain, hidden: false })
  return parts
}

/** Plain-string form for attributes (`aria-label`, `title`) where JSX cannot be used. */
export function visibleText(text: string): string {
  if (!HIDDEN.test(text)) return text
  return textParts(text).map(part => (part.hidden ? `[${part.code}]` : part.text)).join('')
}
