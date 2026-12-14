/* Markdown read into blocks and inline parts (veil's `chat/md.ts`), pure, no
   React. The text comes from a machine, so it is data: nothing here becomes
   HTML, a link is its words (the address is kept only to be shown), an image
   is its description — nothing is fetched and nothing opens. */

/** `text` is what shows; bold and italic can hold more parts. */
export type Part =
  | { kind: 'text'; text: string }
  | { kind: 'code'; text: string }
  | { kind: 'bold' | 'italic'; text: string; parts: Part[] }
  | { kind: 'link'; text: string; dest: string }
  | { kind: 'image'; text: string }

// A link's address may hold balanced brackets (`app/(main)/page.tsx`).
const INLINE = /(`[^`]+`|\*\*[^*]+\*\*|\*[^*\n]+\*|!?\[[^\]\n]*\]\((?:[^()\s]|\([^()\s]*\))*\))/g

/** An escaped markup character (`\*`) is the character itself. While the
 *  text is read it stands in the private use area, so `\*` opens nothing;
 *  in code it is put back with its backslash, as written. */
const ESCAPED = /\\([\\`*_{}[\]()#+\-.!|>~])/g
const PRIVATE = 0xE000
const STOOD_IN = /[\uE000-\uE0FF]/g

function hideEscapes(text: string): string {
  return text.replace(ESCAPED, (_, c: string) => String.fromCharCode(PRIVATE + c.charCodeAt(0)))
}

function back(text: string, code: boolean): string {
  return text.replace(STOOD_IN, c => (code ? '\\' : '') + String.fromCharCode(c.charCodeAt(0) - PRIVATE))
}

function showEscapes(parts: Part[]): Part[] {
  return parts.map(p => {
    if (p.kind === 'code') return { ...p, text: back(p.text, true) }
    if (p.kind === 'bold' || p.kind === 'italic') return { ...p, text: back(p.text, false), parts: showEscapes(p.parts) }
    if (p.kind === 'link') return { ...p, text: back(p.text, false), dest: back(p.dest, false) }
    return { ...p, text: back(p.text, false) }
  })
}

/** Inline markup; `code` is stronger than the rest, so `*` inside it stays. */
export function splitInline(text: string): Part[] {
  return showEscapes(splitHidden(hideEscapes(text)))
}

function splitHidden(text: string): Part[] {
  const out: Part[] = []
  const nested = (inner: string) => {
    const parts = splitHidden(inner)
    return { text: parts.map(p => p.text).join(''), parts }
  }
  for (const part of text.split(INLINE)) {
    if (!part) continue
    if (part.startsWith('`') && part.endsWith('`') && part.length > 2) {
      out.push({ kind: 'code', text: part.slice(1, -1) })
    } else if (part.startsWith('**') && part.endsWith('**') && part.length > 4) {
      out.push({ kind: 'bold', ...nested(part.slice(2, -2)) })
    } else if (part.startsWith('*') && part.endsWith('*') && part.length > 2) {
      out.push({ kind: 'italic', ...nested(part.slice(1, -1)) })
    } else if (/^!?\[/.test(part) && part.includes('](')) {
      const image = part.startsWith('!')
      const cut = part.indexOf('](')
      const label = part.slice(image ? 2 : 1, cut)
      out.push(image ? { kind: 'image', text: label } : { kind: 'link', text: label, dest: part.slice(cut + 2, -1) })
    } else {
      out.push({ kind: 'text', text: part })
    }
  }
  return out
}

export type Align = 'left' | 'center' | 'right' | ''

export type Block =
  | { kind: 'code'; lang: string; lines: string[] }
  | { kind: 'quote' | 'para'; lines: string[] }
  | { kind: 'head'; level: number; text: string }
  | { kind: 'list'; ordered: boolean; start: number; items: string[] }
  | { kind: 'rule' }
  | { kind: 'table'; head: string[]; align: Align[]; rows: string[][] }

const BULLET = /^\s*([-*+]|\d+[.)])\s+/
const FENCE = /^(`{3,}|~{3,})\s*([\w+#.-]*)/

/** A table row → cells: the outer `|` make no empty cells, `\|` is text. */
function cells(line: string): string[] {
  const inner = line.trim().replace(/^\|/, '').replace(/(?<!\\)\|$/, '')
  return inner.split(/(?<!\\)\|/).map(c => c.trim().replace(/\\\|/g, '|'))
}

const TABLE_RULE = /^\s*\|?\s*:?-+:?\s*(\|\s*:?-+:?\s*)*\|?\s*$/

function isTableStart(lines: string[], i: number): boolean {
  const next = lines[i + 1]
  return lines[i]!.includes('|') && next !== undefined && TABLE_RULE.test(next)
    && cells(lines[i]!).length === cells(next).length
}

function alignOf(c: string): Align {
  if (c.startsWith(':') && c.endsWith(':')) return 'center'
  if (c.endsWith(':')) return 'right'
  return c.startsWith(':') ? 'left' : ''
}

const ENDS_PARA = (line: string) => BULLET.test(line) || FENCE.test(line.trim()) || /^#{1,6}\s/.test(line)
  || line.trimStart().startsWith('>')

/** Text → blocks. A code block takes its lines whole: nothing in it is read. */
export function blocks(text: string): Block[] {
  const lines = text.replace(/\r\n/g, '\n').split('\n')
  const out: Block[] = []
  let i = 0
  while (i < lines.length) {
    const line = lines[i]!
    const fence = FENCE.exec(line.trim())
    if (fence) {
      const code: string[] = []
      i += 1
      while (i < lines.length && !lines[i]!.trim().startsWith(fence[1]!)) code.push(lines[i++]!)
      i += 1
      out.push({ kind: 'code', lang: fence[2] ?? '', lines: code })
      continue
    }
    if (!line.trim()) { i += 1; continue }
    if (isTableStart(lines, i)) {
      const head = cells(line)
      const align = cells(lines[i + 1]!).map(alignOf)
      const rows: string[][] = []
      i += 2
      while (i < lines.length && lines[i]!.trim() && lines[i]!.includes('|')) {
        const row = cells(lines[i]!)
        rows.push(head.map((_, k) => row[k] ?? ''))
        i += 1
      }
      out.push({ kind: 'table', head, align, rows })
      continue
    }
    if (/^ {0,3}(-{3,}|\*{3,}|_{3,})\s*$/.test(line)) { out.push({ kind: 'rule' }); i += 1; continue }
    const head = /^(#{1,6})\s+(.*)$/.exec(line)
    if (head) {
      out.push({ kind: 'head', level: head[1]!.length, text: head[2]!.replace(/\s+#+\s*$/, '') })
      i += 1
      continue
    }
    if (BULLET.test(line)) {
      const ordered = /^\s*\d/.test(line)
      const start = ordered ? parseInt(line.trim(), 10) || 1 : 1
      const items: string[] = []
      while (i < lines.length) {
        if (BULLET.test(lines[i]!)) {
          // An item's next lines are its own text.
          let item = lines[i]!.replace(BULLET, '')
          i += 1
          while (i < lines.length && lines[i]!.trim() && !ENDS_PARA(lines[i]!)) item += '\n' + lines[i++]!.trim()
          items.push(item)
          continue
        }
        // An empty line between items does not end the list.
        if (!lines[i]!.trim() && i + 1 < lines.length && BULLET.test(lines[i + 1]!)) { i += 1; continue }
        break
      }
      out.push({ kind: 'list', ordered, start, items })
      continue
    }
    if (line.trimStart().startsWith('>')) {
      const quote: string[] = []
      while (i < lines.length && lines[i]!.trimStart().startsWith('>')) quote.push(lines[i++]!.replace(/^\s*>\s?/, ''))
      out.push({ kind: 'quote', lines: quote })
      continue
    }
    const para: string[] = []
    while (i < lines.length && lines[i]!.trim() && !isTableStart(lines, i) && !ENDS_PARA(lines[i]!)) para.push(lines[i++]!)
    out.push({ kind: 'para', lines: para })
  }
  return out
}
