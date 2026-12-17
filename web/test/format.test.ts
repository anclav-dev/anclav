/* Sizes, counts and times are written by `Intl` in the interface language,
   one way everywhere (`shared/format.ts`): memory in 1024s, other sizes in 1000s. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { setLangForTests, tn } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { clockText, compactCount, dayText, GIB, memoryText, MIB, sizeText, spanText } from '../src/shared/format.ts'

describe('the format module', () => {
  afterEach(() => setLangForTests('en'))

  it('counts memory in 1024s, as the system shows memory', () => {
    assert.equal(memoryText(444 * MIB), '444 MB')
    assert.equal(memoryText(4 * GIB), '4 GB', 'a 4096 MiB machine is 4 GB')
    assert.equal(memoryText(12.34 * GIB), '12.3 GB')
    assert.equal(memoryText(1023.99 * MIB), '1 GB', 'never «1,024 MB»')
  })

  it('counts disk, file and download sizes in 1000s, as the file manager does', () => {
    assert.equal(sizeText(512), '512 bytes')
    assert.equal(sizeText(640_000), '640 kB')
    assert.equal(sizeText(1_500_000), '1.5 MB')
    assert.equal(sizeText(4 * GIB), '4.3 GB')
    assert.equal(sizeText(Math.ceil(4_000_000_000 / MIB) * MIB), '4 GB', 'desktop low-disk threshold reads cleanly as 4 GB')
    assert.equal(sizeText(12_340_000_000), '12.3 GB')
    assert.equal(sizeText(999_990), '1 MB', 'never «1,000 kB»')
    assert.equal(sizeText(-1), '0 bytes')
  })

  it('writes sizes, counts and spans in the interface language', () => {
    setLangForTests('ru', ru)
    assert.equal(memoryText(1.5 * GIB), '1,5 ГБ')
    assert.equal(sizeText(444_000_000), '444 МБ')
    assert.equal(tn(1234, { one: '{n} core', other: '{n} cores' }), '1\u00a0234 ядра')
    assert.equal(tn(1.5, { one: '{n} core', other: '{n} cores' }), '1,5 ядра')
    assert.equal(tn(21.001, { one: '{n} core', other: '{n} cores' }), '21 ядро', 'plural agrees with rounded {n}')
    assert.equal(tn(21.5, { one: '{n} core', other: '{n} cores' }), '21,5 ядра')
    assert.equal(spanText(4200), '4,2 с')
  })

  it('chooses English plural on the rounded number shown in {n}', () => {
    assert.equal(tn(1.004, { one: '{n} core', other: '{n} cores' }), '1 core')
    assert.equal(tn(1.01, { one: '{n} core', other: '{n} cores' }), '1.01 cores')
    assert.equal(tn(0.999, { one: '{n} core', other: '{n} cores' }), '1 core')
  })

  it('shortens large counts and spans as the language does', () => {
    assert.equal(compactCount(950), '950')
    assert.equal(compactCount(1234), '1.2K')
    assert.equal(compactCount(2_300_000), '2.3M')
    assert.equal(spanText(850), '850 ms')
    assert.equal(spanText(999.6), '1 sec', 'never «1,000 ms»')
    assert.equal(spanText(4200), '4.2 sec')
    assert.equal(spanText(59_949), '59.9 sec')
    assert.equal(spanText(59_960), '1 min', 'never «60 sec»')
    assert.equal(spanText(60_000), '1 min')
    assert.equal(spanText(185_000), '3 min 5 sec')
    assert.equal(spanText(239_600), '4 min', 'never «3 min 60 sec»')
  })

  it('shows the clock on the 24-hour dial and the day in the interface language', () => {
    const at = new Date(2026, 11, 12, 14, 5, 9).getTime()
    assert.equal(clockText(at), '14:05')
    assert.equal(clockText(at, { seconds: true }), '14:05:09')
    assert.equal(dayText(at), 'Dec 12')
    assert.equal(dayText(at, { year: true }), 'Dec 12, 2026')
    setLangForTests('ru', ru)
    assert.equal(clockText(at), '14:05')
    assert.equal(dayText(at), '12 дек.')
  })
})
