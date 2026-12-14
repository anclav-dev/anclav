/* A profile's Overview reads as one line of values per row, in either
   language: the machine, where it is online, what was blocked, the agents,
   the projects. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import type { ProjectView } from '../src/shared/api-types.ts'
import {
  addressWords, blockedWords, flagOf, machineFacts, projectsWords, providersWords, todayStart,
} from '../src/features/profile/overview-words.ts'
import { uptimeWords } from '../src/shared/profile-words.ts'

function project(over: Partial<ProjectView>): ProjectView {
  return {
    name: 'app', hostPath: '/p', guestPath: '/home/u/work/app', ignore: [], state: 'synced', pending: 0,
    files: 1, conflicts: [], conflictCount: 0, heldBack: [], heldBackCount: 0, guestKept: [],
    guestKeptCount: 0, toReview: [], toReviewCount: 0, notSynced: 0, putBack: 0, ...over,
  }
}

describe('overview words', () => {
  afterEach(() => setLangForTests('en'))

  it('the machine says what it takes and how long it has run', () => {
    assert.equal(uptimeWords(30), 'under a minute')
    assert.equal(uptimeWords(7_500), '2 h 5 min')
    assert.equal(uptimeWords(3 * 86_400 + 4 * 3600), '3 d 4 h')
    const use = { memory: 485_000_000, cpu: 0.2, up: 300 }
    assert.equal(machineFacts(use, 1_240_000_000).join(' · '), 'CPU 0.2 % · RAM 485 MB · Disk 1.2 GB · up 5 min')
    assert.equal(machineFacts({ memory: 485_000_000 }, null).join(' · '), 'RAM 485 MB', 'no CPU reading yet, no disk yet')
    assert.equal(machineFacts(undefined, 1_240_000_000).join(' · '), 'Disk 1.2 GB', 'stopped: only the disk')
    setLangForTests('ru', ru)
    assert.equal(machineFacts({ ...use, up: 7_500 }, 1_240_000_000).join(' · '),
      'ЦП 0,2 % · ОЗУ 485 МБ · Диск 1,2 ГБ · работает 2 ч 5 мин')
  })

  it('where the machine is online: its address and country, or why not', () => {
    assert.deepEqual(addressWords({ ip: '203.0.113.7', country: 'NL' }), { summary: 'Netherlands', ip: '203.0.113.7' })
    assert.deepEqual(addressWords({ ip: '203.0.113.7' }), { summary: '', ip: '203.0.113.7' })
    assert.deepEqual(addressWords({ why: 'timedOut' }), { summary: 'Not found · No answer' })
    setLangForTests('ru', ru)
    assert.equal(addressWords({ ip: '203.0.113.7', country: 'NL' }).summary, 'Нидерланды')
  })

  it('a country is its flag, from the two letters', () => {
    assert.equal(flagOf('NL'), '\u{1F1F3}\u{1F1F1}')
    assert.equal(flagOf('nl'), flagOf('NL'))
    assert.equal(flagOf('X1'), null)
    assert.equal(flagOf(undefined), null)
  })

  it('what was blocked today, and what blocked the most', () => {
    assert.equal(blockedWords({ count: 0 }), 'Nothing blocked today')
    setLangForTests('ru', ru)
    assert.equal(blockedWords({ count: 37, most: 'Claude Code' }),
      'Заблокировано сегодня: 37 запросов телеметрии и трекеров · больше всех: Claude Code')
    assert.equal(blockedWords({ count: 2 }), 'Заблокировано сегодня: 2 запроса телеметрии и трекеров')
  })

  it('the agents installed and signed in', () => {
    assert.equal(providersWords(0, []), 'None installed')
    setLangForTests('ru', ru)
    assert.equal(providersWords(2, ['Claude Code', 'Codex']), 'Установлено 2 · вход: Claude Code, Codex')
  })

  it('the projects: what needs a look first, then how many', () => {
    setLangForTests('ru', ru)
    assert.equal(projectsWords([]), 'Нет проектов')
    assert.equal(projectsWords([project({}), project({ name: 'b' })]), 'Синхронизировано · 2 проекта')
    assert.equal(projectsWords([project({ toReviewCount: 3 })]), '3 ждут проверки · 1 проект')
    assert.equal(projectsWords([project({ state: 'off', toReviewCount: 3 })]), 'Не синхронизируется · 1 проект')
  })

  it('today starts at the local midnight', () => {
    const noon = new Date(2026, 11, 9, 12, 30)
    assert.equal(todayStart(noon), new Date(2026, 11, 9).getTime() / 1000)
  })
})
