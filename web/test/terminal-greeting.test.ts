/* The greeting a new shell opens with: Tall Monolith · Sharp near-square mark
   drawn at any width, with only the facts it is given, and the compact
   lowercase `anclav` label when narrow. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { greeting, NARROW_BELOW, type GreetingFacts } from '../src/features/terminal/greeting.ts'
import { inEnglish, setLangForTests } from '../src/shared/i18n/index.ts'
import { countryName, uptimeWords } from '../src/shared/profile-words.ts'
import { maskedAddress } from '../src/features/terminal/mask-address.ts'
import type { TerminalColours } from '../src/features/terminal/themes.ts'

const theme: TerminalColours = {
  background: '#000000', foreground: '#ededed', cursor: '#ededed', selectionBackground: '#ffffff33',
  ansi: [], accent: ['#fa934e', '#dd6300'], mark: ['#ededed', '#dd6300'],
}

const facts: GreetingFacts = {
  profile: 'Work',
  device: 'alice@build-box',
  hardware: 'Neoverse-N1 · 4 cores · 4 GB',
  exit: 'SOCKS5 proxy · 203.0.113.7 · Netherlands',
  harnesses: ['Claude Code', 'Codex CLI'],
  uptime: '2 h 5 min',
}

const ESC = '\u001b'
const COLOUR = new RegExp(`${ESC}\\[[0-9;]*m`, 'g')
const plain = (text: string) => text.replace(COLOUR, '')
const lines = (text: string) => plain(text).split('\r\n')
const widest = (text: string) => Math.max(...lines(text).map(l => Array.from(l).length))

describe('the greeting of a new shell', () => {
  it('fits the screen at 40, 80 and 120 columns', () => {
    for (const columns of [40, 80, 120]) {
      assert.ok(widest(greeting(facts, columns, theme)) <= columns, `${columns} columns`)
    }
  })

  it('draws the Tall Monolith mark beside the facts when there is room, with the flush orange cut', () => {
    const out = greeting(facts, 80, theme)
    assert.match(plain(out), /^█{16} {4}Profile {2,}Work/)
    assert.equal(lines(out).filter(l => /[█▀▄]/.test(l)).length, 7, 'Tall Monolith of seven rows')
    assert.match(lines(out)[1], /^████▀{8}████ {4}Device/)
    assert.match(lines(out)[3], /^████ {8}████ {4}Exit/)
    assert.match(lines(out)[6], /^█{16} {4}anclav$/)
    assert.match(plain(out), /Profile {2,}Work/)
    assert.match(plain(out), /Uptime {2,}2 h 5 min/)
    assert.match(plain(out), /Agents {2,}Claude Code, Codex CLI/)
    assert.ok(out.includes('\u001b[38;2;237;237;237m'), 'the #ededed Tall Monolith frame')
    assert.ok(out.includes('\u001b[38;2;221;99;0m'), 'the #dd6300 flush cut square')
    assert.ok(out.includes('\u001b[48;2;237;237;237m\u001b[38;2;221;99;0m▄▄▄▄'), 'the top half-block transition')
    assert.ok(out.includes('\u001b[48;2;237;237;237m\u001b[38;2;221;99;0m▀▀▀▀'), 'the bottom half-block transition')
    assert.ok(out.includes('\u001b[1mWork'), 'the profile name is bold')
    assert.ok(out.includes('SOCKS5 proxy\u001b[2m · \u001b[0m203.0.113.7'), 'the parts of a value are dim')
    assert.ok(out.endsWith('\r\n\r\n'), 'an empty line before the prompt')
  })

  it('is one compact line of mark with the facts below it when narrow', () => {
    const out = greeting(facts, NARROW_BELOW - 1, theme)
    const [mark, ...rest] = lines(out)
    assert.equal(mark, 'anclav')
    assert.ok(!out.includes('█'), 'no tall mark')
    assert.match(rest[0], /^Profile {2,}Work$/)
    assert.ok(rest.some(l => l.startsWith('Exit')))
    assert.ok(widest(out) <= NARROW_BELOW - 1)
  })

  it('cuts a long value with an ellipsis and leaves out a fact it was not given', () => {
    const out = greeting({ profile: 'x'.repeat(200) }, 40, theme)
    assert.ok(lines(out)[1].endsWith('…'))
    const bare = plain(greeting({ profile: 'Work' }, 80, theme))
    assert.ok(!bare.includes('Exit') && !bare.includes('Uptime'))
  })

  it('shows an address by its first two parts, for a screenshot', () => {
    assert.equal(maskedAddress('31.220.4.9'), '31.220.•.•')
    assert.equal(maskedAddress('2001:db8:85a3::8a2e:370:7334'), '2001:db8:•:•')
    assert.equal(maskedAddress('::1'), '::1')
    assert.equal(maskedAddress('host.example'), 'host.example')
  })

  it('says only what it is given: nothing else of the profile reaches it', () => {
    const more = { ...facts, password: 'hunter2', token: 'sk-secret', privateKey: 'BEGIN KEY' }
    for (const columns of [40, 80, 120]) {
      const out = greeting(more, columns, theme)
      for (const secret of ['hunter2', 'sk-secret', 'BEGIN KEY']) assert.ok(!out.includes(secret), secret)
    }
  })

  it('takes control characters out of a name the machine chose', () => {
    const out = greeting({ profile: 'a\u001b[2Jb\r\nc\u0007' }, 80, theme)
    assert.ok(!plain(out).includes('\u001b'))
    assert.match(plain(out), /Profile {2,}a\[2Jbc/)
    assert.ok(!out.includes('\u0007'))
  })

  it('keeps its labels in English whatever the interface language is', () => {
    setLangForTests('ru', { Profile: 'Профиль', Device: 'Устройство', Exit: 'Выход' })
    try {
      assert.match(plain(greeting(facts, 80, theme)), /Profile {2,}Work/)
      assert.match(plain(greeting(facts, NARROW_BELOW - 1, theme)), /Exit {2,}SOCKS5/)
    } finally {
      setLangForTests('en')
    }
  })

  it('words the facts in English whatever the interface language is', () => {
    setLangForTests('ru', { '{h} h {m} min': '{h} ч {m} мин', Germany: 'Германия' })
    try {
      assert.equal(uptimeWords(7500), '2 ч 5 мин')
      assert.equal(inEnglish(() => uptimeWords(7500)), '2 h 5 min')
      assert.equal(inEnglish(() => countryName('DE')), 'Germany')
      assert.equal(uptimeWords(7500), '2 ч 5 мин', 'the interface language comes back')
    } finally {
      setLangForTests('en')
    }
  })

  it('labels dim when the theme has no readable accent', () => {
    const out = greeting(facts, 80, { ...theme, foreground: '', accent: ['', ''], mark: undefined })
    assert.ok(out.includes('\u001b[2mProfile'))
  })

  it('draws without colour codes when the theme has none readable', () => {
    const out = greeting(facts, 80, { ...theme, foreground: '', accent: ['', ''], mark: undefined })
    assert.ok(!out.includes('38;2'))
    assert.ok(!out.includes('48;2'))
  })
})
