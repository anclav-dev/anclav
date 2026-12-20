/* Locale-agnostic inline tokenizer for external app guide steps: highlights host
   aliases, paths, CLI commands, UI menu trails, and click-to-copy install commands. */
import { Fragment, type ReactNode } from 'react'

import { t } from '~/shared/i18n'
import { InlineButton } from '~/shared/ui/button'
import { VisibleText } from '~/shared/ui/visible-text'

const NODEJS_INSTALL_CMD = 'sudo apt-get update && sudo apt-get install -y nodejs'

const UI_MENU_TRAILS = [
  'Settings → Environments → Add environment → SSH',
  'Server Settings → Add SSH Server',
  'Settings → Remote Hosts',
  'Settings → Connections',
  'Settings → Providers',
  'Settings → Machines',
  'Settings → SSH',
  'Settings → MCP',
]

const CODE_LITERALS = ['/usr/local/bin', '~/.ssh/config', '%USERPROFILE%\\.ssh\\config', 'antigravity-acp', 'Ctrl+`', 'Ctrl+Shift+P', '⌘⇧P', '⇧⌘P']
const CLI_WORD_PATTERN = '(?<![A-Za-z0-9_/-])(?:claude|codex|opencode|agy)(?![A-Za-z0-9_/-])'

type TokenKind = 'copy' | 'accent-host' | 'accent-anclav' | 'ui' | 'ui-host' | 'code-untrusted' | 'code'
type TokenMatcher = { kind: TokenKind; literal: string; boundary?: 'host' | 'path' }

function escapeRegExp(value: string): string {
  return value.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

function buildMatchers(host: string, path: string): TokenMatcher[] {
  const list: TokenMatcher[] = [
    { kind: 'copy', literal: NODEJS_INSTALL_CMD },
    { kind: 'accent-anclav', literal: `anclav → ${t('AI Agents')}` },
  ]
  const localizedSettingsMcp = `${t('Settings')} → MCP`
  if (localizedSettingsMcp !== 'Settings → MCP') list.push({ kind: 'ui', literal: localizedSettingsMcp })
  for (const trail of UI_MENU_TRAILS) list.push({ kind: 'ui', literal: trail })
  if (host) {
    list.push(
      { kind: 'code-untrusted', literal: `hc machine add ${host}` },
      { kind: 'code-untrusted', literal: `cmux ssh ${host}` },
      { kind: 'code-untrusted', literal: `ssh ${host}` },
      { kind: 'ui-host', literal: `${host} → Providers`, boundary: 'host' },
      { kind: 'accent-host', literal: host, boundary: 'host' },
    )
  }
  if (path && (path.startsWith('/') || path.startsWith('~'))) {
    list.push({ kind: 'code-untrusted', literal: `cd ${path}`, boundary: 'path' })
    if (path !== '/') list.push({ kind: 'code-untrusted', literal: path, boundary: 'path' })
  }
  for (const literal of CODE_LITERALS) list.push({ kind: 'code', literal })
  return list.sort((a, b) => b.literal.length - a.literal.length)
}

function renderToken(
  token: string,
  kind: TokenKind,
  host: string,
  key: number,
  onCopy: (value: string, toast: string) => void,
): ReactNode {
  if (kind === 'copy') {
    return (
      <InlineButton
        key={key}
        className="guide-chip inline whitespace-normal font-normal text-left no-underline hover:no-underline any-hover:bg-accent/60"
        title={t('Copy')}
        onClick={() => onCopy(token, t('Copied {command}', { command: token }))}
      >
        {token}
      </InlineButton>
    )
  }
  if (kind === 'accent-host') {
    return <span key={key} className="guide-chip-accent font-mono"><VisibleText text={token} /></span>
  }
  if (kind === 'accent-anclav') return <span key={key} className="guide-chip-accent">{token}</span>
  if (kind === 'ui-host') {
    return (
      <span key={key} className="guide-chip-ui">
        <span className="font-mono"><VisibleText text={host} /></span>
        {' → Providers'}
      </span>
    )
  }
  if (kind === 'ui') return <span key={key} className="guide-chip-ui">{token}</span>
  if (kind === 'code-untrusted') return <code key={key} className="guide-chip"><VisibleText text={token} /></code>
  return <code key={key} className="guide-chip">{token}</code>
}

export function GuideStepText({ text, host, path, onCopy }: {
  text: string
  host: string
  path: string
  onCopy: (value: string, toast: string) => void
}) {
  const kindByLiteral = new Map<string, TokenKind>()
  const parts: string[] = []
  for (const m of buildMatchers(host, path)) {
    if (!kindByLiteral.has(m.literal)) {
      kindByLiteral.set(m.literal, m.kind)
      const escaped = escapeRegExp(m.literal)
      if (m.boundary === 'host') parts.push(`(?<![A-Za-z0-9_-])${escaped}(?![A-Za-z0-9_-]|\\.[A-Za-z0-9_])`)
      else if (m.boundary === 'path') parts.push(`(?<![A-Za-z0-9_/~-])${escaped}(?![A-Za-z0-9_/-]|\\.[A-Za-z0-9_])`)
      else parts.push(escaped)
    }
  }
  parts.push(CLI_WORD_PATTERN)
  const regex = new RegExp(parts.join('|'), 'g')

  const nodes: ReactNode[] = []
  let lastIndex = 0
  let key = 0
  for (const match of text.matchAll(regex)) {
    const start = match.index ?? 0
    if (start > lastIndex) {
      nodes.push(<Fragment key={key++}><VisibleText text={text.slice(lastIndex, start)} /></Fragment>)
    }
    const token = match[0]
    nodes.push(renderToken(token, kindByLiteral.get(token) ?? 'code', host, key++, onCopy))
    lastIndex = start + token.length
  }
  if (lastIndex < text.length) {
    nodes.push(<Fragment key={key++}><VisibleText text={text.slice(lastIndex)} /></Fragment>)
  }
  return <>{nodes}</>
}
