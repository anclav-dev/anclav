/* The rows of «Providers» (ADR 0011, ADR 0007): one per coding tool Anclav
   installs, with its status dot, its one summary line and its one action. */
import type {
  EndpointRow, HarnessRow, InstallProgress, PresetView, ProviderRow,
} from '~/shared/api'
import { CoreError } from '~/shared/core-errors'
import { t, tn } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'
import { sizeText } from '~/shared/format'

import { type AccountsCheck, accountLine, activeAccountLine, signInState } from './account-words'

export type HarnessExtras = {
  endpoints?: readonly EndpointRow[]
  variables?: readonly string[]
  claudeCode?: string | null
}

export type ToolRow = {
  id: string
  title: string
  harness: HarnessRow
  preset?: PresetView
  extras?: HarnessExtras
}
export type ToolBadge = { label: string; variant: 'success' | 'warning' | 'quiet' }

const CREDENTIAL_VAR_SUFFIXES = [
  '_API_KEY',
  '_API_TOKEN',
  '_ACCESS_TOKEN',
  '_AUTH_TOKEN',
  '_TOKEN',
  '_SECRET_KEY',
  '_KEY',
] as const

const CODEX_CREDENTIAL_VARS = new Set(['AWS_BEARER_TOKEN_BEDROCK'])
const CURSOR_CREDENTIAL_VARS = new Set(['CURSOR_API_KEY'])
const CLAUDE_CREDENTIAL_VARS = new Set([
  'CLAUDE_CODE_USE_BEDROCK',
  'CLAUDE_CODE_USE_VERTEX',
  'AWS_BEARER_TOKEN_BEDROCK',
  'AWS_ACCESS_KEY_ID',
  'AWS_SECRET_ACCESS_KEY',
  'AWS_SESSION_TOKEN',
  'AWS_REGION',
  'ANTHROPIC_BEDROCK_BASE_URL',
  'CLOUD_ML_REGION',
  'ANTHROPIC_VERTEX_PROJECT_ID',
])

/** Maps each HarnessRow instance to its parent HarnessesView extras so callers
 *  passing only `(harness, providers, accounts)` see imported endpoints/vars. */
const rowExtras = new WeakMap<HarnessRow, HarnessExtras>()

function isProviderKeyVar(name: string): boolean {
  return CREDENTIAL_VAR_SUFFIXES.some(suffix => name.endsWith(suffix))
}

function isOpenAiEndpoint(ep: EndpointRow): boolean {
  return ep.kind !== 'anthropic-compatible' && ep.kind !== 'gemini-compatible'
}

/** Secret variables that look like provider API keys or tokens for this harness. */
export function extraCredentialVars(h: HarnessRow, extras?: HarnessExtras): string[] {
  const resolved = extras ?? rowExtras.get(h)
  if (!resolved) return []
  const vars = resolved.variables ?? []
  switch (h.id) {
    case 'opencode': return vars.filter(isProviderKeyVar)
    case 'codex': return vars.filter(v => CODEX_CREDENTIAL_VARS.has(v))
    case 'claude-code': return vars.filter(v => CLAUDE_CREDENTIAL_VARS.has(v))
    case 'cursor': return vars.filter(v => CURSOR_CREDENTIAL_VARS.has(v))
    default: return []
  }
}

/** Custom model endpoints usable by this harness. */
export function extraEndpoints(h: HarnessRow, extras?: HarnessExtras): EndpointRow[] {
  const resolved = extras ?? rowExtras.get(h)
  if (!resolved) return []
  const endpoints = resolved.endpoints ?? []
  switch (h.id) {
    case 'opencode': return [...endpoints]
    case 'codex': return endpoints.filter(isOpenAiEndpoint)
    case 'kimi': return endpoints.filter(ep => ep.kind !== 'gemini-compatible')
    case 'claude-code': return endpoints.filter(ep => ep.kind === 'anthropic-compatible')
    default: return []
  }
}

function extraKeyLabels(h: HarnessRow, extras?: HarnessExtras): string[] {
  const resolved = extras ?? rowExtras.get(h)
  if (!resolved) return []
  const labels = [
    ...extraEndpoints(h, resolved).map(ep => ep.name),
    ...extraCredentialVars(h, resolved),
  ]
  if (h.id === 'claude-code' && resolved.claudeCode && !labels.includes(resolved.claudeCode)) {
    labels.unshift(resolved.claudeCode)
  }
  return labels
}

function cursorHasKey(h: HarnessRow, extras?: HarnessExtras): boolean {
  return h.id === 'cursor' && extraCredentialVars(h, extras).length > 0
}

function configuredKeyLabels(h: HarnessRow, providers: ProviderRow[], extras?: HarnessExtras): string[] {
  const builtin = keysOf(h, providers).filter(p => p.hasKey).map(p => p.title)
  return [...builtin, ...extraKeyLabels(h, extras)]
}

export function toolRows(
  harnesses: HarnessRow[],
  presets: PresetView[],
  extras?: HarnessExtras,
): ToolRow[] {
  return harnesses.map(h => {
    if (extras) rowExtras.set(h, extras)
    return {
      id: h.id,
      title: h.title,
      harness: h,
      preset: presets.find(p => p.id === h.id),
      extras,
    }
  })
}

/** The providers whose keys the harness reads, with whether each is kept. */
export function keysOf(h: HarnessRow, providers: ProviderRow[]): ProviderRow[] {
  return providers.filter(p => h.providers.includes(p.id))
}

/** Installed and working, behind the catalog or needing auth/key, or not here. */
export function toolTone(
  { harness: h, extras: rowExtra }: ToolRow,
  providers: ProviderRow[],
  accounts: AccountsCheck = { status: 'loading' },
  extras?: HarnessExtras,
): DotTone {
  if (!h.installed) return 'off'
  const effectiveExtras = extras ?? rowExtra
  const state = h.signsIn ? signInState(h, accounts) : null
  if (
    h.outdated
    || h.updateFailed
    || (h.signsIn
      ? (state === 'needed' || state === 'unreadable') && !cursorHasKey(h, effectiveExtras)
      : configuredKeyLabels(h, providers, effectiveExtras).length === 0)
  ) {
    return 'attention'
  }
  return 'ok'
}

/** «Not installed»; «Installed · 2.1.337 · Anthropic key»; behind the catalog: «Installed ·
 *  0.170.2, 0.174.0 available · Signs in to its account». */
export function toolSummary(
  { harness: h, extras: rowExtra }: ToolRow,
  providers: ProviderRow[],
  extras?: HarnessExtras,
): string {
  if (!h.installed) return t('Not installed')
  if (h.updateFailed) return t('Could not update: {reason}', { reason: new CoreError(h.updateFailed).message })
  return `${t('Installed')} · ${versionLine(h)} · ${access(h, providers, extras ?? rowExtra)}`
}

/** The action the row offers now: an install, again an automatic update that
 *  failed, or an update the person makes. */
export function toolAction(h: HarnessRow): string | null {
  if (!h.installed) return t('Install')
  if (h.updateFailed) return t('Retry')
  return h.outdated ? t('Update') : null
}

/** What is installed, against what Anclav installs. */
export function versionLine(h: HarnessRow): string {
  if (!h.installed) return t('Installs {version}', { version: h.version })
  if (h.outdated) return t('{installed}, {version} available', { installed: h.installed, version: h.version })
  return h.installed
}

function access(h: HarnessRow, providers: ProviderRow[], extras?: HarnessExtras): string {
  if (h.signsIn) {
    if (cursorHasKey(h, extras)) return t('{provider} key', { provider: extraCredentialVars(h, extras)[0] })
    return t('Signs in to its account')
  }
  const kept = configuredKeyLabels(h, providers, extras)
  if (kept.length === 0) return t('No key')
  if (kept.length === 1) return t('{provider} key', { provider: kept[0] })
  return tn(kept.length, { one: '{n} key', other: '{n} keys' })
}

/** Right-aligned status pill for a harness row: scannable state at a glance. */
export function toolStatusBadge(
  h: HarnessRow,
  providers: ProviderRow[],
  accounts: AccountsCheck,
  extras?: HarnessExtras,
): ToolBadge {
  if (!h.installed) return { label: t('Not installed'), variant: 'quiet' }
  if (h.outdated || h.updateFailed) return { label: t('Update available'), variant: 'warning' }
  if (h.signsIn) {
    const state = signInState(h, accounts)
    if (typeof state === 'object' && state !== null) return { label: t('Signed in'), variant: 'success' }
    if (cursorHasKey(h, extras)) return { label: t('API key set'), variant: 'success' }
    if (state === 'needed') return { label: t('Needs a sign-in'), variant: 'warning' }
    if (state === 'unreadable') return { label: t('Could not check'), variant: 'warning' }
    return { label: t('Installed'), variant: 'quiet' }
  }
  const kept = configuredKeyLabels(h, providers, extras)
  if (kept.length === 0) return { label: t('No key'), variant: 'warning' }
  if (kept.length === 1) return { label: t('API key set'), variant: 'success' }
  return { label: tn(kept.length, { one: '{n} key', other: '{n} keys' }), variant: 'success' }
}

/** Concise one-line subtitle under the harness name without repeating version or badge. */
export function toolSubtitle(
  { harness: h, extras: rowExtra }: ToolRow,
  providers: ProviderRow[],
  accounts: AccountsCheck,
  extras?: HarnessExtras,
): string | null {
  if (!h.installed) {
    return h.cached
      ? t('Installs {version} · Cached locally', { version: h.version })
      : t('Installs {version}', { version: h.version })
  }
  if (h.updateFailed) return t('Could not update: {reason}', { reason: new CoreError(h.updateFailed).message })
  if (h.outdated) {
    return h.cached
      ? t('{version} available · Cached locally', { version: h.version })
      : t('{version} available', { version: h.version })
  }
  if (h.signsIn) {
    const state = signInState(h, accounts)
    if (typeof state === 'object' && state !== null) {
      const told = state.signedIn.who || state.signedIn.plan ? accountLine(state.signedIn) : null
      // With several accounts, which one is in use comes first (ADR 0037).
      return h.accountsApart ? activeAccountLine(h.accounts ?? null, told) : told
    }
    const effectiveExtras = extras ?? rowExtra
    if (cursorHasKey(h, effectiveExtras)) {
      return extraCredentialVars(h, effectiveExtras).join(' · ')
    }
    if (state === 'unreadable') {
      return h.accountsApart && h.accounts
        ? activeAccountLine(h.accounts, t('Could not check'))
        : t('Could not check sign-in')
    }
    return h.accountsApart && h.accounts
      ? activeAccountLine(h.accounts, t('Signs in to its account'))
      : t('Signs in to its account')
  }
  const kept = configuredKeyLabels(h, providers, extras ?? rowExtra)
  return kept.length > 0 ? kept.join(' · ') : null
}

/** An install's progress as its row shows it: how far (null: no known end)
 *  and what it does now. */
export function installLine(p: InstallProgress): { value: number | null; text: string } {
  switch (p.step) {
    case 'downloading':
      return p.total
        ? { value: p.done / p.total, text: t('Downloading · {done} of {total}', { done: sizeText(p.done), total: sizeText(p.total) }) }
        : { value: null, text: t('Downloading · {done}', { done: sizeText(p.done) }) }
    case 'from_cache':
      return {
        value: p.total ? p.done / p.total : null,
        text: t('Installing from local cache · {done} of {total}', { done: sizeText(p.done), total: sizeText(p.total) }),
      }
    case 'verifying': return { value: null, text: t('Checking the download') }
    case 'unpacking': return { value: null, text: t('Unpacking') }
    case 'linking': return { value: null, text: t('Linking its commands') }
  }
}
