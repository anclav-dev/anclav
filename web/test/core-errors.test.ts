/* The core fails with codes (`apps/desktop/src/error.rs`); the page words each
   one in the person's language and never shows the core's sentences. */
import { strict as assert } from 'node:assert'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, describe, it } from 'node:test'

import { CoreError, describe as words, errorDetail, errorField } from '../src/shared/core-errors.ts'
import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'

const ROOT = join(import.meta.dirname, '..', '..')
const camel = (name: string) => name[0].toLowerCase() + name.slice(1)

/** The variants of `enum Code` in the core, as serde names them. */
function coreCodes(): string[] {
  const source = readFileSync(join(ROOT, 'apps/desktop/src/error_code.rs'), 'utf8')
  const body = /pub enum Code \{([\s\S]*?)\n\}/.exec(source)?.[1] ?? ''
  return [...body.matchAll(/^ {4}([A-Z]\w*),$/gm)].map(m => camel(m[1]))
}

/** The codes the page knows (`CoreErrorCode` in `core-error-types.ts`). */
function pageCodes(): string[] {
  const types = readFileSync(join(ROOT, 'web/src/shared/core-error-types.ts'), 'utf8')
  const union = /export type CoreErrorCode =([\s\S]*?)\n\n/.exec(types)?.[1] ?? ''
  return [...union.matchAll(/'(\w+)'/g)].map(m => m[1])
}

describe('the core\'s failures', () => {
  afterEach(() => setLangForTests('en'))

  it('the page knows every code the core sends, and no other', () => {
    const core = coreCodes()
    assert.ok(core.length > 50, `${core.length} codes read from error.rs`)
    assert.deepEqual(pageCodes().sort(), [...core].sort())
  })

  it('reads as a sentence with its values, in either language', () => {
    const shrink = new CoreError({ kind: 'diskShrink', code: 'diskShrink', params: { have: '65536', want: '32768' } })
    assert.equal(shrink.message, 'The disk is 64 GB and cannot shrink to 32 GB: what was written to it stays.')
    const space = new CoreError({ kind: 'failed', code: 'imageRelease', params: { why: 'noSpace', need: '5500000000', free: '1200000000' } })
    assert.equal(space.message, 'Not enough free disk space for the VM runtime: 5.5 GB needed, 1.2 GB free.')
    setLangForTests('ru', ru)
    const long = new CoreError({ kind: 'invalid', code: 'nameTooLong', params: { max: '64' }, field: 'name' })
    assert.equal(long.message, 'Имя профиля — не длиннее 64 символов.')
    assert.equal(errorField(long), 'name')
    assert.equal(errorField(new Error('x')), null)
  })

  it('says nothing of commands, crates or the command line', () => {
    const shown = coreCodes().map(code => words(code as never, { detail: 'd' }))
    for (const text of shown) {
      assert.doesNotMatch(
        text,
        /`|anclav (?:[a-z]+-[a-z]+|start|stop|new|list|delete|check|cpus|ssh|exec)\b|cargo|_[a-z]+\(|crate|Mac\b/,
        text,
      )
    }
  })

  it('words server values, server-part steps without raw stderr, and host build scan errors', () => {
    assert.equal(
      words('serverValue', { why: 'id' }),
      'A server identifier must be 16 lowercase hexadecimal characters.',
    )
    assert.equal(
      words('serverValue', { why: 'publicKey' }),
      'The SSH public key must be a single line starting with ssh-ed25519.',
    )
    const partErr = new CoreError({
      kind: 'failed',
      code: 'serverPartFailed',
      params: { name: 'box-1', step: 'unpacking', detail: 'tar: unexpected EOF' },
    })
    assert.equal(partErr.message, 'Could not unpack the server part on “box-1”.')
    assert.ok(!partErr.message.includes('tar: unexpected EOF'))
    assert.equal(errorDetail(partErr), 'tar: unexpected EOF')

    for (const why of ['symlink', 'hardlink', 'specialFile', 'invalidPath', 'unreadable']) {
      const msg = words('hostBuildScan', { why })
      assert.notEqual(msg, 'Something went wrong inside the app.')
      assert.ok(msg.length > 20, why)
    }
  })

  it('words dedicated sshExit jump validation error in English and Russian', () => {
    assert.equal(words('sshExit', { why: 'jump' }), 'The jump host configuration is not valid.')
    setLangForTests('ru', ru)
    assert.equal(words('sshExit', { why: 'jump' }), 'Настройки промежуточного сервера некорректны.')
  })

  it('falls back to a non-empty message for an unknown CoreError code', () => {
    const err = new CoreError({
      kind: 'failed',
      code: 'unknownFutureCode' as never,
      params: { detail: 'raw detail' },
    })
    assert.equal(err.message, 'Something went wrong.')
    assert.equal(errorDetail(err), 'raw detail')
  })
})
