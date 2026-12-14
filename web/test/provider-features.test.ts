import assert from 'node:assert/strict'
import { describe, it } from 'node:test'

import { headlessLoginHints } from '../src/app/program-pages.ts'
import {
  KINDS, MODEL_PRESETS, kindTitle, parseHeadersInput, urlPlaceholder,
} from '../src/features/profile/endpoint-words.ts'
import { endpointWords } from '../src/shared/model-words.ts'

describe('expanded custom provider & endpoint setup', () => {
  it('supports gemini-compatible kind and presets for all major harnesses', () => {
    assert.ok(KINDS.includes('gemini-compatible'))
    assert.equal(kindTitle('gemini-compatible'), 'Gemini-compatible API')
    assert.equal(urlPlaceholder('gemini-compatible'), 'https://generativelanguage.googleapis.com')
    const ids = MODEL_PRESETS.map(p => p.id)
    for (const id of ['deepseek', 'openrouter', 'claude-gw', 'kimi', 'gemini', 'ollama', 'lm-studio']) {
      assert.ok(ids.includes(id), `expected preset ${id}`)
    }
  })

  it('parses custom HTTP header lines cleanly and skips blank/malformed lines', () => {
    assert.deepEqual(parseHeadersInput('X-Team: alpha\n\nbadline\nX-Region: eu-west-1:extra\n'), [
      { name: 'X-Team', value: 'alpha' },
      { name: 'X-Region', value: 'eu-west-1:extra' },
    ])
  })

  it('maps header validation error codes to plain messages', () => {
    assert.ok(endpointWords('header').includes('header'))
    assert.ok(endpointWords('headers').includes('headers'))
  })
})

describe('SSH-safe headless login hints', () => {
  it('suggests codex device-auth for OpenAI OAuth URLs', () => {
    assert.deepEqual(
      headlessLoginHints('https://auth.openai.com/oauth/authorize?redirect_uri=http://localhost:1455/cb'),
      ['codex login --device-auth'],
    )
  })

  it('suggests both codex and opencode headless commands for other OAuth hosts', () => {
    assert.deepEqual(
      headlessLoginHints('https://example.com/oauth?redirect_uri=http://127.0.0.1:8080/cb'),
      ['codex login --device-auth', 'opencode auth login --standalone'],
    )
  })
})
