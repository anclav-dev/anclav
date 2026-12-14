/* Markdown from a machine shown as a page (veil's `chat/Markdown.tsx`):
   headings, lists, quotes, tables and code blocks in their colours, built as
   React elements from `lib/markdown.ts` — never HTML. A link is its words
   with the address beside them, not a link; an image is its description;
   hidden characters show by their codes. */
import { useMemo, type ReactNode } from 'react'

import { fenceLanguage } from '~/shared/lib/code-language'
import { blocks, splitInline, type Block, type Part } from '~/shared/lib/markdown'
import { useHighlight } from '~/shared/lib/use-highlight'
import { t } from '~/shared/i18n'
import { PaintedText } from '~/shared/ui/code-lines'
import { InlineCode } from '~/shared/ui/code'
import { Table, TableBody, TableCell, TableHead, TableHeader, TableRow } from '~/shared/ui/table'
import { VisibleText } from '~/shared/ui/visible-text'

const HEADING: Record<number, string> = {
  1: 'text-2xl font-medium', 2: 'text-base font-medium', 3: 'text-sm font-medium',
}

function inline(parts: Part[]): ReactNode[] {
  return parts.map((p, i) => {
    switch (p.kind) {
      case 'code': return <InlineCode key={i}><VisibleText text={p.text} /></InlineCode>
      case 'bold': return <strong key={i} className="font-medium">{inline(p.parts)}</strong>
      case 'italic': return <em key={i}>{inline(p.parts)}</em>
      case 'link': return (
        <span key={i}>
          <VisibleText text={p.text} />
          {p.dest && p.dest !== p.text ? <span className="text-muted-foreground"> (<VisibleText text={p.dest} />)</span> : null}
        </span>
      )
      case 'image': return (
        <span key={i} className="text-muted-foreground">[{t('Image', undefined, 'picture')}{p.text ? ': ' : ''}<VisibleText text={p.text} />]</span>
      )
      default: return <VisibleText key={i} text={p.text} />
    }
  })
}

const text = (raw: string) => inline(splitInline(raw))

function CodeBlock({ code, lang }: { code: string; lang: string }) {
  const painted = useHighlight(code, fenceLanguage(lang)?.id ?? null)
  return (
    <pre
      className="overflow-x-auto rounded-md border border-border/60 px-3 py-2 font-mono text-xs [tab-size:4]"
      style={{
        fontSize: 'var(--code-font-size, var(--text-xs))',
        backgroundColor: 'var(--code-surface, var(--card))',
        color: 'var(--code-fg, var(--foreground))',
      }}
    >
      <PaintedText lines={code.split('\n')} painted={painted} />
    </pre>
  )
}

function BlockView({ block }: { block: Block }) {
  switch (block.kind) {
    case 'code': return <CodeBlock code={block.lines.join('\n')} lang={block.lang} />
    case 'rule': return <hr className="border-border/60" />
    case 'head': {
      const Tag = `h${Math.min(block.level, 6)}` as 'h1'
      return <Tag className={HEADING[block.level] ?? 'text-sm font-medium'}>{text(block.text)}</Tag>
    }
    case 'list': {
      const items = block.items.map((item, k) => <li key={k} className="whitespace-pre-wrap">{text(item)}</li>)
      return block.ordered
        ? <ol start={block.start} className="flex list-decimal flex-col gap-1 ps-5">{items}</ol>
        : <ul className="flex list-disc flex-col gap-1 ps-5">{items}</ul>
    }
    case 'quote': return <blockquote className="border-s-2 border-border ps-3 text-muted-foreground">{text(block.lines.join(' '))}</blockquote>
    case 'table': return (
      <Table>
        <TableHeader>
          <TableRow>{block.head.map((h, k) => <TableHead key={k} style={{ textAlign: block.align[k] || undefined }}>{text(h)}</TableHead>)}</TableRow>
        </TableHeader>
        <TableBody>
          {block.rows.map((row, r) => (
            <TableRow key={r}>{row.map((c, k) => <TableCell key={k} style={{ textAlign: block.align[k] || undefined }}>{text(c)}</TableCell>)}</TableRow>
          ))}
        </TableBody>
      </Table>
    )
    default: return <p className="whitespace-pre-wrap">{text(block.lines.join('\n'))}</p>
  }
}

export function MarkdownView({ source }: { source: string }) {
  const parsed = useMemo(() => blocks(source), [source])
  return (
    <div className="flex max-w-3xl min-w-0 flex-col gap-3 px-4 py-3 text-sm break-words text-foreground">
      {parsed.map((block, i) => <BlockView key={i} block={block} />)}
    </div>
  )
}
