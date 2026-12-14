/* The browser preview's request journal: a few rows of each kind, one new
   streamed request every few seconds while a machine «runs», settings per
   profile in memory. */
import type { JournalApi, JournalEntry, JournalRow } from './api-types-journal'

type Later = <T>(value: T) => Promise<T>

const settings = new Map<string, { on: boolean; keep: boolean }>()
const rows = new Map<string, JournalRow[]>()
/** A new row appears this often while the section is open. */
const EVERY_MS = 4000

const SAMPLES: Omit<JournalRow, 'id' | 'atMs'>[] = [
  {
    durationMs: 8420, tool: 'Claude Code', provider: 'Anthropic', host: 'api.anthropic.com', method: 'POST',
    path: '/v1/messages?beta=true', model: 'claude-opus-5', input: 12, output: 1840, cacheRead: 48210, cacheWrite: 2310,
    outcome: 'done', status: 200, stream: true, stop: 'tool_use', note: null, sent: 182_400, received: 9_120,
  },
  {
    durationMs: 3110, tool: 'Codex CLI', provider: 'OpenAI', host: 'api.openai.com', method: 'POST',
    path: '/v1/responses', model: 'gpt-5.1-codex', input: 2210, output: 412, cacheRead: 19_840, cacheWrite: null,
    outcome: 'done', status: 200, stream: true, stop: 'completed', note: null, sent: 96_300, received: 4_410,
  },
  {
    durationMs: 640, tool: 'OpenCode', provider: 'deepseek', host: 'api.deepseek.com', method: 'POST',
    path: '/v1/chat/completions', model: 'deepseek-chat', input: 3020, output: 0, cacheRead: null, cacheWrite: null,
    outcome: 'done', status: 429, stream: false, stop: null, note: null, sent: 21_000, received: 180,
  },
  {
    durationMs: 61_200, tool: 'unknown', provider: 'ChatGPT', host: 'chatgpt.com', method: '', path: '',
    model: null, input: null, output: null, cacheRead: null, cacheWrite: null,
    outcome: 'passed', status: null, stream: false, stop: null, note: 'listed', sent: 310_000, received: 42_000,
  },
  {
    durationMs: 12_900, tool: 'Claude Code', provider: 'Anthropic', host: 'api.anthropic.com', method: 'POST',
    path: '/v1/messages?beta=true', model: 'claude-opus-5', input: 8, output: 220, cacheRead: 50_110, cacheWrite: 0,
    outcome: 'broken', status: 200, stream: true, stop: null, note: null, sent: 190_200, received: 1_020,
  },
]

function list(id: string): JournalRow[] {
  let r = rows.get(id)
  if (!r) {
    const now = Date.now()
    r = SAMPLES.map((s, i) => ({ ...s, id: i + 1, atMs: now - (SAMPLES.length - i) * 47_000 }))
    rows.set(id, r)
  }
  return r
}

let lastAdded = 0
function grow(id: string): void {
  const r = list(id)
  if (Date.now() - lastAdded < EVERY_MS) return
  lastAdded = Date.now()
  const s = SAMPLES[r.length % 2]
  r.push({ ...s, id: (r.at(-1)?.id ?? 0) + 1, atMs: Date.now() })
}

const REQUEST = {
  model: 'claude-opus-5',
  max_tokens: 32000,
  stream: true,
  system: [{ type: 'text', text: 'You are Claude Code, an interactive CLI tool…' }],
  messages: [{ role: 'user', content: [{ type: 'text', text: 'Read src/main.rs and explain the boot order.' }] }],
}

const ANSWER = {
  id: 'msg_01', type: 'message', role: 'assistant', model: 'claude-opus-5',
  content: [
    { type: 'text', text: 'Let me read the file first.' },
    { type: 'tool_use', id: 'toolu_01', name: 'Read', input: { file_path: '/home/dev/work/app/src/main.rs' } },
  ],
  stop_reason: 'tool_use',
  usage: { input_tokens: 12, cache_creation_input_tokens: 2310, cache_read_input_tokens: 48210, output_tokens: 1840 },
}

function entry(row: JournalRow): JournalEntry {
  const read = row.outcome !== 'passed'
  return {
    row,
    request: read ? {
      headers: [['user-agent', 'claude-cli/2.1.337 (external, cli)'], ['x-api-key', '[redacted]'],
        ['anthropic-version', '2023-06-01'], ['content-type', 'application/json']],
      text: JSON.stringify(REQUEST, null, 2), json: true, cut: false, events: null,
    } : { headers: [], text: '', json: false, cut: false, events: null },
    response: read ? {
      headers: [['content-type', 'text/event-stream; charset=utf-8'], ['request-id', 'req_011']],
      text: JSON.stringify(ANSWER, null, 2), json: true, cut: false, events: row.stream ? 214 : null,
    } : { headers: [], text: '', json: false, cut: false, events: null },
  }
}

export function previewJournalApi(later: Later, running: (id: string) => boolean): JournalApi {
  return {
    journalRows(id, after) {
      const s = settings.get(id) ?? { on: true, keep: false }
      const run = running(id)
      if (run && s.on) grow(id)
      return later({
        settings: s, tunnel: false, running: run, reading: run && s.on,
        rows: list(id).filter(r => r.id > after),
      })
    },
    journalEntry: (id, row) => {
      const r = list(id).find(x => x.id === row)
      return later(r ? entry(r) : null)
    },
    journalClear(id) {
      rows.set(id, [])
      return later(undefined)
    },
    setJournal(id, s) {
      settings.set(id, s)
      return later(undefined)
    },
  }
}
