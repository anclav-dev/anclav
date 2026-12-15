/* The greeting a new shell opens with: Tall Monolith background-cell mark
   drawn at any width, installed-agent quick-run hints, with only the facts it
   is given, and the compact lowercase `anclav` label when narrow. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { greeting, MARK_ROWS, NARROW_BELOW, type GreetingFacts } from '../src/features/terminal/greeting.ts'
import { harnessCommand } from '../src/features/terminal/greeting-facts.ts'
import { maskedAddress } from '../src/features/terminal/mask-address.ts'
import { PREVIEW_COLS, previewRows, previewSample } from '../src/features/terminal/preview-sample.ts'
import { DEFAULT_TERMINAL_SETTINGS } from '../src/features/terminal/settings.ts'
import type { TerminalColours } from '../src/features/terminal/themes.ts'
import { inEnglish, setLangForTests } from '../src/shared/i18n/index.ts'
import { countryName, uptimeWords } from '../src/shared/profile-words.ts'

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
  commands: ['claude', 'codex'],
  uptime: '2 h 5 min',
}

const ESC = '\u001b'
const COLOUR = new RegExp(`${ESC}\\[[0-9;]*m`, 'g')
const plain = (text: string) => text.replace(COLOUR, '')
const rawLines = (text: string) => text.split('\r\n')
const lines = (text: string) => plain(text).split('\r\n')
const widest = (text: string) => Math.max(...lines(text).map(l => Array.from(l).length))

describe('the greeting of a new shell', () => {
  it('fits the screen at 40, 60, 80 and 120 columns', () => {
    for (const columns of [40, 60, 80, 120]) {
      assert.ok(widest(greeting(facts, columns, theme)) <= columns, `${columns} columns`)
    }
  })

  it('draws the Tall Monolith with pure ANSI background cells and no block glyphs', () => {
    const out = greeting(facts, 80, theme)
    const raw = rawLines(out)
    const text = lines(out)
    const frameBg = '\u001b[48;2;237;237;237m'
    const cutBg = '\u001b[48;2;221;99;0m'
    const reset = '\u001b[0m'

    assert.equal(MARK_ROWS, 8)
    assert.ok(!/[█▀▄]/.test(out), 'no Unicode block chars when RGB colors are present')
    assert.equal(raw.length, MARK_ROWS + 2, '8 mark rows plus blank separator line')

    // Top & bottom solid 16-col walls (rows 0, 1, 6, 7)
    for (const i of [0, 1, 6, 7]) {
      assert.ok(raw[i].startsWith(`${frameBg}${' '.repeat(16)}${reset}`), `solid wall row ${i}`)
    }
    // Hollow side walls (rows 2, 5)
    for (const i of [2, 5]) {
      assert.ok(
        raw[i].startsWith(`${frameBg}    ${reset}        ${frameBg}    ${reset}`),
        `hollow wall row ${i}`,
      )
    }
    // Centered flush orange cut on right wall (rows 3, 4)
    for (const i of [3, 4]) {
      assert.ok(
        raw[i].startsWith(`${frameBg}    ${reset}        ${cutBg}    ${reset}`),
        `orange cut row ${i}`,
      )
    }

    // Every mark row occupies exactly 16 columns before the 4-space gap
    assert.match(text[0], /^ {20}Profile {2,}Work$/)
    assert.match(text[1], /^ {20}Device {2,}alice@build-box$/)
    assert.match(text[2], /^ {20}Hardware {2,}Neoverse-N1 · 4 cores · 4 GB$/)
    assert.match(text[3], /^ {20}Exit {2,}SOCKS5 proxy · 203.0.113.7 · Netherlands$/)
    assert.match(text[4], /^ {20}Agents {2,}Claude Code, Codex CLI$/)
    assert.match(text[5], /^ {20}Uptime {2,}2 h 5 min$/)
    assert.equal(text[6], ' '.repeat(16), 'row 6 has no trailing spaces')
    assert.equal(text[7], `${' '.repeat(20)}anclav  ·  run claude · codex`)

    assert.ok(out.includes('\u001b[1mWork'), 'the profile name is bold')
    assert.ok(out.includes('SOCKS5 proxy\u001b[2m · \u001b[0m203.0.113.7'), 'the parts of a value are dim')
    assert.ok(out.includes('\u001b[2m  ·  run claude · codex\u001b[0m'), 'quick-run hint is dim')
    assert.ok(out.endsWith('\r\n\r\n'), 'an empty line before the prompt')
  })

  it('omits the quick-run hint when no agent commands are installed and truncates long lists cleanly', () => {
    const noAgents = greeting({ profile: 'Work' }, 80, theme)
    assert.equal(lines(noAgents)[7], `${' '.repeat(20)}anclav`)
    assert.ok(!plain(noAgents).includes('run '))

    const manyCommands = ['claude', 'codex', 'agy', 'copilot', 'cursor-agent', 'kimi', 'opencode']
    const tight = greeting({ ...facts, commands: manyCommands }, NARROW_BELOW, theme)
    assert.ok(widest(tight) <= NARROW_BELOW)
    assert.ok(lines(tight)[7].endsWith('…'), 'long command list truncates with ellipsis')
  })

  it('is one compact line of mark with the facts and optional run hint below it when narrow', () => {
    const out = greeting(facts, NARROW_BELOW - 1, theme)
    const [mark, ...rest] = lines(out)
    assert.equal(mark, 'anclav')
    assert.ok(!out.includes('█'), 'no tall mark')
    assert.match(rest[0], /^Profile {2,}Work$/)
    assert.ok(rest.some(l => l.startsWith('Exit')))
    assert.ok(rest.includes('run claude · codex'), 'narrow layout includes run hint')
    assert.ok(out.includes('\u001b[2mrun claude · codex\u001b[0m'), 'narrow run hint is dim')
    assert.ok(widest(out) <= NARROW_BELOW - 1)

    const narrowBare = greeting({ profile: 'Work' }, 40, theme)
    assert.ok(!plain(narrowBare).includes('run '))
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

  it('takes control characters out of profile names and commands', () => {
    const out = greeting({ profile: 'a\u001b[2Jb\r\nc\u0007', commands: ['cl\u001b[31maude\u0007'] }, 80, theme)
    assert.ok(!plain(out).includes('\u001b'))
    assert.match(plain(out), /Profile {2,}a\[2Jbc/)
    assert.ok(plain(out).includes('run cl[31maude'))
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

  it('extracts executable command names from harness login strings', () => {
    assert.equal(harnessCommand({ id: 'claude-code', login: 'claude auth login' }), 'claude')
    assert.equal(harnessCommand({ id: 'codex', login: 'codex login' }), 'codex')
    assert.equal(harnessCommand({ id: 'antigravity', login: 'agy' }), 'agy')
    assert.equal(harnessCommand({ id: 'opencode', login: 'opencode auth login' }), 'opencode')
    assert.equal(harnessCommand({ id: 'cursor', login: 'cursor-agent login' }), 'cursor-agent')
    assert.equal(harnessCommand({ id: 'custom', login: '   ' }), 'custom')
  })

  it('labels dim when the theme has no readable accent', () => {
    const out = greeting(facts, 80, { ...theme, foreground: '', accent: ['', ''], mark: undefined })
    assert.ok(out.includes('\u001b[2mProfile'))
  })

  it('falls back to solid block glyphs without colour codes when the theme has no readable RGB', () => {
    const out = greeting(facts, 80, { ...theme, foreground: '', accent: ['', ''], mark: undefined })
    assert.ok(!out.includes('38;2'))
    assert.ok(!out.includes('48;2'))
    assert.match(lines(out)[0], /^█{16} {4}Profile/)
    assert.match(lines(out)[3], /^████ {8}████ {4}Exit/)
  })

  it('matches previewRows to the exact line count rendered by previewSample without wrapping', () => {
    const withGreeting = { ...DEFAULT_TERMINAL_SETTINGS, greeting: true }
    const sample = previewSample(withGreeting)
    assert.equal(lines(sample).length, previewRows(withGreeting))
    assert.ok(widest(sample) <= PREVIEW_COLS, `widest ${widest(sample)} <= ${PREVIEW_COLS}`)

    const withoutGreeting = { ...DEFAULT_TERMINAL_SETTINGS, greeting: false }
    assert.equal(lines(previewSample(withoutGreeting)).length, previewRows(withoutGreeting))
  })
})
