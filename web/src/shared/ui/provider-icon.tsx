/* Real brand marks for API key providers (`ProviderKeysPanel` dropdown, saved
   key rows, and auto-detected host configs). Reuses the canonical marks from
   `harness-icon.tsx` where a harness and provider share a brand (Anthropic,
   OpenAI, Kimi, GitHub Copilot, Cursor) and adds crisp SVG marks for Google
   Gemini, xAI, OpenRouter, NEAR AI, and DeepSeek. Unknown providers fall back
   to `KeyRoundIcon`. */
import { useId } from 'react'
import { KeyRoundIcon } from 'lucide-react'

import { cn } from '~/shared/lib/cn'

import { HarnessIcon } from './harness-icon'

function GeminiMark() {
  const gradId = useId()
  return (
    <svg aria-hidden="true" className="size-full" viewBox="0 0 24 24" fill="none">
      <defs>
        <linearGradient id={gradId} x1="2" y1="2" x2="22" y2="22" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stopColor="var(--tag-5)" />
          <stop offset="55%" stopColor="var(--tag-6)" />
          <stop offset="100%" stopColor="var(--tag-7)" />
        </linearGradient>
      </defs>
      <path
        fill={`url(#${gradId})`}
        d="M12 1.5c.38 5.26 4.74 9.62 10 10-5.26.38-9.62 4.74-10 10-.38-5.26-4.74-9.62-10-10 5.26-.38 9.62-4.74 10-10Z"
      />
    </svg>
  )
}

function XaiMark() {
  return (
    <svg aria-hidden="true" className="size-full fill-current" viewBox="0 0 24 24">
      <path d="M3.2 8.7h3.4l5.3 7.5-1.7 2.4L3.2 8.7Zm13.8 11.8h2.9V9.6l-2.9 4.1v6.8ZM3.2 20.5h3.5l13.9-19h-3.5l-13.9 19Z" />
    </svg>
  )
}

function OpenRouterMark() {
  return (
    <svg aria-hidden="true" className="size-full" viewBox="0 0 24 24" fill="none">
      <path
        d="M3 12h4.2c1.6 0 2.9-.8 3.9-2.1l1.8-2.3c1-1.3 2.3-2.1 3.9-2.1H20M7.2 12c1.6 0 2.9.8 3.9 2.1l1.8 2.3c1 1.3 2.3 2.1 3.9 2.1H20"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <path
        d="m17.5 3 3.2 2.5-3.2 2.5M17.5 16l3.2 2.5-3.2 2.5"
        stroke="currentColor"
        strokeWidth="2.1"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
    </svg>
  )
}

function NearAiMark() {
  return (
    <svg aria-hidden="true" className="size-full fill-current" viewBox="0 0 24 24">
      <path d="M18.65 3.1a2.1 2.1 0 0 0-3.26.44l-3.9 5.79a.45.45 0 0 0 .68.58l3.78-3.28a.35.35 0 0 1 .58.27v9.96a.35.35 0 0 1-.62.23L6.68 3.74A2.15 2.15 0 0 0 5 2.95h-.45A2.1 2.1 0 0 0 2.5 5.05v13.9a2.1 2.1 0 0 0 3.76 1.28l3.9-5.79a.45.45 0 0 0-.68-.58l-3.78 3.28a.35.35 0 0 1-.58-.27V6.91a.35.35 0 0 1 .62-.23l9.23 13.35a2.15 2.15 0 0 0 1.68.79h.45a2.1 2.1 0 0 0 2.05-2.1V5.05a2.1 2.1 0 0 0-.5-1.95Z" />
    </svg>
  )
}

function DeepSeekMark() {
  return (
    <svg aria-hidden="true" className="size-full" viewBox="0 0 24 24" fill="none">
      <path
        d="M3.5 13.2c1.2 3.8 4.9 6.3 9.2 6.3 4.1 0 7.4-2.1 8.6-5.2.3-.8-.5-1.6-1.3-1.2-1.1.5-2.4.7-3.8.5.7-1.1 1-2.5.7-3.9-.5-2.4-2.8-4.2-5.4-4.2-2.9 0-5.1 1.9-5.8 4.4-.9-.6-1.9-1.1-2.9-1.3-.7-.2-1.3.5-1 1.2.4 1.1 1 2.3 1.7 3.4Z"
        stroke="currentColor"
        strokeWidth="1.9"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <circle cx="13.5" cy="11.2" r="1.25" className="fill-current" />
    </svg>
  )
}

const HARNESS_BACKED: Readonly<Record<string, { canonical: string; harnessId: string; title: string }>> = {
  anthropic: { canonical: 'anthropic', harnessId: 'claude-code', title: 'Anthropic' },
  claude: { canonical: 'anthropic', harnessId: 'claude-code', title: 'Anthropic' },
  'claude-code': { canonical: 'anthropic', harnessId: 'claude-code', title: 'Anthropic' },
  openai: { canonical: 'openai', harnessId: 'codex', title: 'OpenAI' },
  codex: { canonical: 'openai', harnessId: 'codex', title: 'OpenAI' },
  moonshot: { canonical: 'moonshot', harnessId: 'kimi', title: 'Moonshot (Kimi)' },
  kimi: { canonical: 'moonshot', harnessId: 'kimi', title: 'Moonshot (Kimi)' },
  github: { canonical: 'github', harnessId: 'copilot', title: 'GitHub Copilot' },
  copilot: { canonical: 'github', harnessId: 'copilot', title: 'GitHub Copilot' },
  cursor: { canonical: 'cursor', harnessId: 'cursor', title: 'Cursor' },
}

const VAR_PREFIX_PROVIDERS: readonly { prefixes: readonly string[]; iconId: string; title: string }[] = [
  { prefixes: ['NEARAI_', 'NEAR_AI_'], iconId: 'nearai', title: 'NEAR AI' },
  { prefixes: ['OPENROUTER_'], iconId: 'openrouter', title: 'OpenRouter' },
  { prefixes: ['DEEPSEEK_'], iconId: 'deepseek', title: 'DeepSeek' },
  { prefixes: ['ANTHROPIC_', 'CLAUDE_'], iconId: 'anthropic', title: 'Anthropic' },
  { prefixes: ['OPENAI_'], iconId: 'openai', title: 'OpenAI' },
  { prefixes: ['GEMINI_', 'GOOGLE_', 'CLOUD_ML_'], iconId: 'google', title: 'Google Gemini' },
  { prefixes: ['XAI_', 'GROK_'], iconId: 'xai', title: 'xAI' },
  { prefixes: ['MOONSHOT_', 'KIMI_'], iconId: 'moonshot', title: 'Moonshot (Kimi)' },
  { prefixes: ['GITHUB_', 'COPILOT_'], iconId: 'github', title: 'GitHub Copilot' },
  { prefixes: ['CURSOR_'], iconId: 'cursor', title: 'Cursor' },
  { prefixes: ['HF_', 'HUGGINGFACE_'], iconId: 'custom', title: 'Hugging Face' },
  { prefixes: ['AWS_'], iconId: 'custom', title: 'AWS Bedrock' },
]

/** Maps an environment variable name (e.g. `NEARAI_API_KEY`) to a canonical
 *  provider icon id and human title while keeping the original `varName`. */
export function providerDisplayForVar(varName: string): { iconId: string; title: string; varName: string } {
  const upper = varName.trim().toUpperCase()
  for (const entry of VAR_PREFIX_PROVIDERS) {
    if (entry.prefixes.some(prefix => upper.startsWith(prefix))) {
      return { iconId: entry.iconId, title: entry.title, varName }
    }
  }
  return { iconId: 'custom', title: varName, varName }
}

/** Infers the best provider icon id for an endpoint or discovered host config. */
export function providerIconIdForHint(subject: {
  id?: string
  label?: string
  name?: string
  url?: string | null
  hints?: readonly string[]
}): string {
  for (const hint of subject.hints ?? []) {
    const fromVar = providerDisplayForVar(hint)
    if (fromVar.iconId !== 'custom') return fromVar.iconId
  }
  const haystack = [subject.id, subject.label, subject.name, subject.url].filter(Boolean).join(' ').toLowerCase()
  if (haystack.includes('nearai') || haystack.includes('near-ai') || haystack.includes('near_ai') || haystack.includes('near.ai') || haystack.includes('near ai') || haystack.includes('near-cloud')) return 'nearai'
  if (haystack.includes('openrouter')) return 'openrouter'
  if (haystack.includes('deepseek')) return 'deepseek'
  if (haystack.includes('anthropic') || haystack.includes('claude')) return 'anthropic'
  if (haystack.includes('openai') || haystack.includes('codex')) return 'openai'
  if (haystack.includes('gemini') || haystack.includes('google')) return 'google'
  if (haystack.includes('xai') || haystack.includes('x.ai') || haystack.includes('grok')) return 'xai'
  if (haystack.includes('moonshot') || haystack.includes('kimi')) return 'moonshot'
  if (haystack.includes('github') || haystack.includes('copilot')) return 'github'
  if (haystack.includes('cursor')) return 'cursor'
  return 'custom'
}

function normalizeProviderId(id: string): string {
  const trimmed = id.trim()
  const lower = trimmed.toLowerCase()
  if (lower in HARNESS_BACKED) return lower
  if (lower === 'google' || lower === 'gemini') return 'google'
  if (lower === 'xai') return 'xai'
  if (lower === 'openrouter') return 'openrouter'
  if (lower === 'nearai' || lower === 'near' || lower === 'near-ai' || lower === 'near_ai' || lower === 'near-cloud') return 'nearai'
  if (lower === 'deepseek') return 'deepseek'
  if (trimmed.includes('_')) return providerDisplayForVar(trimmed).iconId
  return 'custom'
}

/** Real brand icon for an AI provider id or credential variable name. */
export function ProviderIcon({ id, className = 'size-4' }: { id: string; className?: string }) {
  const key = normalizeProviderId(id)
  const harness = HARNESS_BACKED[key]
  const canonical = harness?.canonical ?? key
  return (
    <span aria-hidden="true" data-provider-icon={canonical} className={cn('inline-flex shrink-0 items-center justify-center', className)}>
      {harness ? <HarnessIcon id={harness.harnessId} title={harness.title} className="size-full" />
        : key === 'google' ? <GeminiMark />
          : key === 'xai' ? <XaiMark />
            : key === 'openrouter' ? <OpenRouterMark />
              : key === 'nearai' ? <NearAiMark />
                : key === 'deepseek' ? <DeepSeekMark />
                  : <KeyRoundIcon aria-hidden="true" className="size-full" />}
    </span>
  )
}
