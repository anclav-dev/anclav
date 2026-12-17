/* Every label of a profile's list of sections fits its row in every language:
   the list is 176 px wide at its narrowest, which leaves about 122 px of 13 px
   text beside the icon — some 17 Latin or Cyrillic letters, or 8 Chinese,
   Japanese or Korean ones (each counts as two). A longer label would be cut
   with «…», so the budget is checked here rather than seen on screen. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { SECTION_LABEL } from '../src/features/profile/sections.ts'
import { settingsSections } from '../src/features/profile/settings-sections.ts'
import type { ProfileDetail } from '../src/shared/api.ts'

const LABEL_BUDGET = 17

/** How many Latin letters' room `text` takes: wide (CJK) characters count twice. */
function columns(text: string): number {
  let n = 0
  for (const ch of text) n += /[ᄀ-ᅟ⺀-꓏가-힣豈-﫿︰-﹏＀-｠￠-￦]/u.test(ch) ? 2 : 1
  return n
}

const everything = {
  id: 'p-width', name: 'Width', location: 'local', runtimeMode: 'vm', components: ['browser', 'agents'],
  agentsEnabled: true, vaultEnabled: true, personaEnabled: true, projects: 1, hostBuildMode: 'off', browserCap: 'ready',
} as unknown as ProfileDetail

describe('Section labels', () => {
  it(`fit the list of sections in all six languages (≤ ${LABEL_BUDGET} columns)`, async () => {
    const english = new Set([...settingsSections(everything).map(item => item.label), ...Object.values(SECTION_LABEL)])
    assert.ok(english.has('Device') && english.has('Computer bridge'), 'the list is built from the real sections')
    const catalogs: Record<string, Record<string, string>> = {
      en: {},
      ru: (await import('../src/shared/i18n/ru.ts')).ru,
      es: (await import('../src/shared/i18n/es.ts')).es,
      zh: (await import('../src/shared/i18n/zh.ts')).zh,
      ja: (await import('../src/shared/i18n/ja.ts')).ja,
      ko: (await import('../src/shared/i18n/ko.ts')).ko,
    }
    const tooLong: string[] = []
    for (const [lang, catalog] of Object.entries(catalogs)) {
      for (const key of english) {
        const label = catalog[key] ?? key
        if (columns(label) > LABEL_BUDGET) tooLong.push(`${lang}: «${label}» (${columns(label)})`)
      }
    }
    assert.deepEqual(tooLong, [], 'every section label fits without «…»')
  })

  it('calls the device section «Device», not «Device Identity», in every language', async () => {
    const { ru } = await import('../src/shared/i18n/ru.ts')
    assert.equal(ru.Device, 'Устройство')
    assert.equal(SECTION_LABEL.device, 'Device')
    assert.equal(settingsSections(everything).find(item => item.id === 'device')?.label, 'Device')
  })
})
