/* The core sends numbers and kinds; the page words them in the person's
   language: a machine's hardware line and the privacy check's findings. */
import { strict as assert } from 'node:assert'
import { afterEach, describe, it } from 'node:test'

import { setLangForTests } from '../src/shared/i18n/index.ts'
import { ru } from '../src/shared/i18n/ru.ts'
import {
  coreOptions, diskAboveFree, diskOptions, isAllCores, memoryAboveComfort, memoryOptions,
} from '../src/shared/device-sizes.ts'
import { findingText, hardwareLine } from '../src/shared/profile-words.ts'
import { sizeText } from '../src/shared/format.ts'

describe('words from the core\'s data', () => {
  afterEach(() => setLangForTests('en'))

  it('a machine reads as its CPU, cores and memory, in either language', () => {
    assert.equal(hardwareLine({ cpu: 'Neoverse-N1', cores: 4, memoryMib: 4096 }), 'Neoverse-N1 · 4 cores · 4 GB')
    assert.equal(hardwareLine({ cpu: '', cores: 1, memoryMib: 1536 }), 'Own CPU · 1 core · 1.5 GB')
    setLangForTests('ru', ru)
    assert.equal(hardwareLine({ cpu: 'Neoverse-N1', cores: 2, memoryMib: 2048 }), 'Neoverse-N1 · 2 ядра · 2 ГБ')
    assert.equal(hardwareLine({ cpu: 'Neoverse-N1', cores: 5, memoryMib: 8192 }), 'Neoverse-N1 · 5 ядер · 8 ГБ')
  })

  it('a finding says what of this computer shows and where', () => {
    assert.equal(findingText({ kind: 'hostValue', what: 'user', value: 'alice' }),
      "this computer's user (alice) appears in the machine")
    assert.equal(findingText({ kind: 'midr', seen: null, profile: '0x413fd0c1' }),
      'The CPU reports Hardware ID nothing, the profile says 0x413fd0c1')
    assert.equal(findingText({ kind: 'ipv6' }), 'IPv6 is on in the machine')
  })

  it('numbers are written as the language writes them', () => {
    assert.equal(sizeText(999_499_999), '999 MB')
    assert.equal(sizeText(999_500_000), '1 GB')
    assert.equal(sizeText(1_500_000_000), '1.5 GB')
    setLangForTests('ru', ru)
    assert.equal(hardwareLine({ cpu: '', cores: 1, memoryMib: 1536 }), 'Свой процессор · 1 ядро · 1,5 ГБ')
    assert.equal(sizeText(3_250_000), '3,3 МБ')
    assert.equal(sizeText(999_500_000), '1 ГБ')
  })

  it('a device is offered every size the core accepts, and only those', () => {
    const sizes = { maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288, minDiskMib: 64 * 1024, comfortableDiskMib: 300 * 1024, maxDiskMib: 2048 * 1024 }
    assert.deepEqual(coreOptions(sizes, 4).map(o => o.value), ['1', '2', '3', '4', '5', '6', '7', '8', '9', '10'])
    assert.ok(memoryOptions(sizes, 4096).every(o => Number(o.value) <= 16384))
    // A disk that exists only grows: no smaller sizes, its own kept.
    assert.deepEqual(diskOptions(sizes, 100 * 1024).map(o => o.value), ['64', '100', '128', '256', '512', '1024', '2048'].map(n => String(Number(n) * 1024)))
    assert.equal(diskOptions(sizes, 64 * 1024)[0].label, '64 GB')
  })

  it('all the memory and every core are offered, with a warning past what is comfortable', () => {
    const sizes = { maxCores: 10, minMemoryMib: 512, maxMemoryMib: 15000, comfortableMemoryMib: 12288, minDiskMib: 8 * 1024, comfortableDiskMib: 300 * 1024, maxDiskMib: 2048 * 1024 }
    const memory = memoryOptions(sizes, 4096)
    assert.equal(memory.at(-1)?.value, '15000', 'the most the computer has, though not a step')
    assert.deepEqual(memory.filter(o => o.warning).map(o => o.value), ['15000'])
    assert.deepEqual(coreOptions(sizes, 4).filter(o => o.warning).map(o => o.value), ['10'])
    assert.ok(memoryAboveComfort(sizes, 12289) && !memoryAboveComfort(sizes, 12288))
    assert.ok(isAllCores(sizes, 10) && !isAllCores(sizes, 9))
  })

  it('a disk is offered up to the computer\'s disk, with a warning past its free space', () => {
    const sizes = { maxCores: 10, minMemoryMib: 512, maxMemoryMib: 16384, comfortableMemoryMib: 12288, minDiskMib: 8 * 1024, comfortableDiskMib: 100 * 1024, maxDiskMib: 500 * 1024 }
    const disk = diskOptions(sizes, 64 * 1024)
    assert.deepEqual(disk.map(o => o.value), ['8', '16', '32', '64', '128', '256'].map(n => String(Number(n) * 1024)))
    assert.deepEqual(disk.filter(o => o.warning).map(o => o.value), ['131072', '262144'])
    assert.ok(diskAboveFree(sizes, 100 * 1024 + 1) && !diskAboveFree(sizes, 100 * 1024))
  })
})
