/* Syntax scope styling mapped to `:root` `--code-*` custom properties
   (`shared/code-themes.ts`), so every open file and Markdown code block
   updates immediately when Settings → Appearance → Code theme changes. */
import type { CSSProperties } from 'react'

const KEYWORD = 'var(--code-keyword, #ff678d)'
const STRING = 'var(--code-string, #5ecc71)'
const NUMBER = 'var(--code-number, #68cdf2)'
const ATTR = 'var(--code-attr, #ffa359)'
const PARAM = 'var(--code-fg, var(--foreground))'
const TITLE = 'var(--code-title, #9d6afb)'
const TYPE = 'var(--code-type, #d568ea)'
const META = 'var(--code-meta, #ffab16)'
const COMMENT = 'var(--code-comment, #737373)'
const ADDED = 'var(--code-added-fg, #5ecc71)'
const REMOVED = 'var(--code-removed-fg, #ff678d)'

const COLOURS: Record<string, string> = {
  keyword: KEYWORD, 'selector-tag': KEYWORD, name: KEYWORD, operator: KEYWORD,
  deletion: REMOVED,
  addition: ADDED,
  literal: NUMBER, number: NUMBER,
  string: STRING, regexp: STRING, 'template-variable': STRING,
  symbol: META, bullet: META, 'selector-id': META, meta: META,
  attr: ATTR, attribute: ATTR, property: ATTR, variable: ATTR,
  params: PARAM,
  title: TITLE, built_in: TITLE, section: TITLE,
  type: TYPE, 'selector-class': TYPE,
  comment: COMMENT, quote: COMMENT, doctag: COMMENT, punctuation: COMMENT,
}

const cache = new Map<string, CSSProperties | undefined>()

/** A run's look by its scopes, the innermost with a colour winning. */
export function syntaxStyle(scopes: string[]): CSSProperties | undefined {
  if (scopes.length === 0) return undefined
  const key = scopes.join(' ')
  if (cache.has(key)) return cache.get(key)
  let color: string | undefined
  for (let i = scopes.length - 1; i >= 0 && !color; i--) color = COLOURS[scopes[i]!]
  const style: CSSProperties = {
    ...(color ? { color } : {}),
    ...(scopes.includes('emphasis') ? { fontStyle: 'italic' } : {}),
    ...(scopes.includes('strong') ? { fontWeight: 530 } : {}),
  }
  const got = Object.keys(style).length > 0 ? style : undefined
  cache.set(key, got)
  return got
}
