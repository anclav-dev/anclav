/* A memory or disk size in words and as typed: stored in MiB, shown in the
   unit that reads best, typed in MB or GB with a point or comma and an
   optional unit after the number. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import { detectUnit, inUnit, naturalUnit, parseSizeInput, roundedSizeWords, sizeWords } from '../src/shared/size-words.ts'

describe('sizes in words', () => {
  afterEach(() => setLangForTests('en'))

  it('a size reads in the unit that fits it, in either language', () => {
    assert.equal(sizeWords(1536), '1.5 GB')
    assert.equal(sizeWords(65536), '64 GB')
    assert.equal(sizeWords(768), '768 MB')
    assert.equal(sizeWords(512), '512 MB')
    assert.equal(sizeWords(1000), '1,000 MB', 'not a quarter of a GB: in MB')
    assert.equal(sizeWords(1280), '1.25 GB')
    setLangForTests('ru', ru)
    assert.equal(sizeWords(1536), '1,5 ГБ')
    assert.equal(sizeWords(768), '768 МБ')
  })

  it('rounds host and free space readouts >= 1 GB cleanly to whole GB', () => {
    assert.equal(roundedSizeWords(80009), '78 GB')
    assert.equal(roundedSizeWords(1024), '1 GB')
    assert.equal(roundedSizeWords(16384), '16 GB')
    assert.equal(roundedSizeWords(15932), '16 GB')
    assert.equal(roundedSizeWords(512), '512 MB')
    assert.equal(roundedSizeWords(1023), '1,023 MB')
    assert.equal(roundedSizeWords(0), '0 MB')
    setLangForTests('ru', ru)
    assert.equal(roundedSizeWords(80009), '78 ГБ')
    assert.equal(roundedSizeWords(512), '512 МБ')
  })

  it('a number with a point or comma, and a unit if written, is a size', () => {
    assert.deepEqual(parseSizeInput('1,5', 'gb'), { mib: 1536, unit: 'gb' })
    assert.deepEqual(parseSizeInput('1.5', 'gb'), { mib: 1536, unit: 'gb' })
    assert.deepEqual(parseSizeInput('768', 'mb'), { mib: 768, unit: 'mb' })
    assert.deepEqual(parseSizeInput('.5', 'gb'), { mib: 512, unit: 'gb' })
    // The unit written wins over the one chosen.
    assert.deepEqual(parseSizeInput('1536 MB', 'gb'), { mib: 1536, unit: 'mb' })
    assert.deepEqual(parseSizeInput('1.5 GB', 'mb'), { mib: 1536, unit: 'gb' })
    assert.deepEqual(parseSizeInput('2G', 'mb'), { mib: 2048, unit: 'gb' })
    assert.deepEqual(parseSizeInput('512M', 'gb'), { mib: 512, unit: 'mb' })
    assert.deepEqual(parseSizeInput(' 2 gib ', 'mb'), { mib: 2048, unit: 'gb' })
    assert.deepEqual(parseSizeInput('0.3 GB', 'mb'), { mib: 307, unit: 'gb' }, 'rounded to a whole MiB')
    // The interface's own words for the units count too.
    setLangForTests('ru', ru)
    assert.deepEqual(parseSizeInput('512 мб', 'gb'), { mib: 512, unit: 'mb' })
    assert.deepEqual(parseSizeInput('1,5 ГБ', 'mb'), { mib: 1536, unit: 'gb' })
    assert.equal(detectUnit('2 гб'), 'gb')
  })

  it('what is not a size says so', () => {
    assert.equal(parseSizeInput('', 'gb'), 'Enter a number.')
    assert.equal(parseSizeInput('abc', 'gb'), 'Enter a number.')
    assert.equal(parseSizeInput('0', 'gb'), 'Enter a number above zero.')
    assert.equal(parseSizeInput('5 T', 'gb'), 'Write the unit as MB or GB.')
  })

  it('the unit written is found as it is typed', () => {
    assert.equal(detectUnit('1536 M'), 'mb')
    assert.equal(detectUnit('1.5g'), 'gb')
    assert.equal(detectUnit('1.5'), null)
    assert.equal(detectUnit('1.5 Gi'), null, 'not a unit yet')
  })

  it('a size shown in a field comes back as the same MiB', () => {
    assert.equal(naturalUnit(1536), 'gb')
    assert.equal(naturalUnit(1000), 'mb')
    assert.equal(inUnit(65536, 'gb'), '64')
    assert.equal(inUnit(1536, 'gb'), '1.5')
    setLangForTests('ru', ru)
    assert.equal(inUnit(1536, 'gb'), '1,5')
    setLangForTests('en')
    for (const mib of [1000, 1001, 8193, 70001, 512]) {
      assert.deepEqual(parseSizeInput(inUnit(mib, 'gb'), 'gb'), { mib, unit: 'gb' }, String(mib))
    }
  })
})
