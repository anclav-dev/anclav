/* The words and states of «Own models» (ADR 0016), kept apart from the
   components so they are tested alone. */
import type { EndpointKind, EndpointRow } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import type { DotTone } from '~/shared/ui/dot'

export const KINDS: readonly EndpointKind[] = [
  'openai-compatible', 'anthropic-compatible', 'gemini-compatible', 'openrouter', 'local', 'lan',
]

export type ModelPreset = {
  readonly id: string
  readonly label: string
  readonly name: string
  readonly kind: EndpointKind
  readonly url: string
}

/** Common model endpoints filled in one click (no API key is ever invented). */
export const MODEL_PRESETS: readonly ModelPreset[] = [
  { id: 'deepseek', label: 'DeepSeek', name: 'deepseek', kind: 'openai-compatible', url: 'https://api.deepseek.com/v1' },
  { id: 'openrouter', label: 'OpenRouter', name: 'openrouter', kind: 'openrouter', url: 'https://openrouter.ai/api/v1' },
  { id: 'claude-gw', label: 'Claude gateway', name: 'claude-gw', kind: 'anthropic-compatible', url: 'https://api.anthropic.com' },
  { id: 'kimi', label: 'Kimi', name: 'kimi-custom', kind: 'openai-compatible', url: 'https://api.moonshot.ai/v1' },
  { id: 'gemini', label: 'Gemini gateway', name: 'gemini-gw', kind: 'gemini-compatible', url: 'https://generativelanguage.googleapis.com' },
  { id: 'ollama', label: 'Ollama', name: 'ollama', kind: 'local', url: 'http://127.0.0.1:11434/v1' },
  { id: 'lm-studio', label: 'LM Studio', name: 'lm-studio', kind: 'local', url: 'http://127.0.0.1:1234/v1' },
]

/** The preset id whose kind, name and URL match the form right now, if any. */
export function matchingPreset(kind: EndpointKind, name: string, url: string): string | null {
  const n = name.trim()
  const u = url.trim()
  return MODEL_PRESETS.find(p => p.kind === kind && p.name === n && p.url === u)?.id ?? null
}

export function kindTitle(kind: EndpointKind): string {
  switch (kind) {
    case 'openai-compatible': return t('OpenAI-compatible API')
    case 'anthropic-compatible': return t('Anthropic-compatible API')
    case 'gemini-compatible': return t('Gemini-compatible API')
    case 'openrouter': return 'OpenRouter'
    case 'local': return t('Server on this computer')
    case 'lan': return t('Server in my network')
  }
}

/** What the URL field starts with for a kind: OpenRouter's own, Ollama's port
 *  on this computer. */
export function kindUrl(kind: EndpointKind): string {
  switch (kind) {
    case 'openrouter': return 'https://openrouter.ai/api/v1'
    case 'local': return 'http://127.0.0.1:11434/v1'
    default: return ''
  }
}

export function urlPlaceholder(kind: EndpointKind): string {
  switch (kind) {
    case 'anthropic-compatible': return 'https://api.example.com/anthropic'
    case 'gemini-compatible': return 'https://generativelanguage.googleapis.com'
    case 'lan': return 'http://192.168.1.20:11434/v1'
    case 'local': return 'http://127.0.0.1:11434/v1'
    default: return 'https://api.example.com/v1'
  }
}

/** Parses one header per line (`Header-Name: value`) into structured rows. */
export function parseHeadersInput(raw: string): { name: string; value: string }[] {
  const out: { name: string; value: string }[] = []
  for (const line of raw.split('\n')) {
    const trimmed = line.trim()
    if (!trimmed) continue
    const idx = trimmed.indexOf(':')
    if (idx <= 0) continue
    const name = trimmed.slice(0, idx).trim()
    const value = trimmed.slice(idx + 1).trim()
    if (name && value) out.push({ name, value })
  }
  return out
}

/** A server of this computer or its network: the machine reaches it through
 *  the one port the profile opens for it, and it may take no key. */
export function isLocal(kind: EndpointKind): boolean {
  return kind === 'local' || kind === 'lan'
}

/** «OpenAI-compatible API · 2 models · key»; a local one names what it opens;
 *  a blocked host says so first. */
export function endpointSummary(e: EndpointRow): string {
  const parts = [kindTitle(e.kind), tn(e.models.length, { one: '{n} model', other: '{n} models' })]
  if (e.opens) parts.push(t('opens {address}', { address: e.opens }))
  else parts.push(e.hasKey ? t('key') : t('No key'))
  if (e.blocked) parts.unshift(t('Its host is blocked'))
  return parts.join(' · ')
}

export function endpointTone(e: EndpointRow): DotTone {
  if (e.blocked || e.models.length === 0) return 'attention'
  if (!e.hasKey && !isLocal(e.kind)) return 'attention'
  return 'ok'
}

/** The host of the list that refuses the host of `url`, if any: the machine would
 *  never reach it. */
export function blockedHost(url: string, hosts: readonly string[]): string | null {
  const host = /^https?:\/\/([^/:]+)/i.exec(url.trim())?.[1]?.toLowerCase()
  if (!host) return null
  return hosts.find(h => host === h || host.endsWith(`.${h}`)) ?? null
}
