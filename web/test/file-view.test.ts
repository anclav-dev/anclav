/* A machine's file as the «Files» tab shows it: its language by name and
   first line, its colours read from the highlighter's markup as text only,
   its Markdown as blocks with no link or image that could open or fetch, and
   the list's order. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import { codeLanguage, fenceLanguage } from '../src/shared/lib/code-language.ts'
import { highlighter, paint, toLines } from '../src/shared/lib/highlight.ts'
import { blocks, splitInline } from '../src/shared/lib/markdown.ts'
import { disambiguatedFolders, rootForPath, rootPath, sorted } from '../src/features/files/paths.ts'
import { previewFilesApi } from '../src/shared/api-preview-files.ts'
import type { FileEntry } from '../src/shared/api-types.ts'

describe('a file\'s language', () => {
  it('comes from the name, then the first line', () => {
    assert.equal(codeLanguage('main.rs', '')?.id, 'rust')
    assert.equal(codeLanguage('Cargo.toml', '')?.label, 'TOML')
    assert.equal(codeLanguage('Dockerfile', '')?.id, 'dockerfile')
    assert.equal(codeLanguage('.zshrc', '')?.id, 'bash')
    assert.equal(codeLanguage('icon.svg', '')?.label, 'SVG')
    assert.equal(codeLanguage('run', '#!/usr/bin/env -S python3 -u')?.id, 'python')
    assert.equal(codeLanguage('run', '#!/bin/sh')?.id, 'bash')
    assert.equal(codeLanguage('feed', '<?xml version="1.0"?>')?.id, 'xml')
    assert.equal(codeLanguage('notes.txt', ''), null)
    assert.equal(fenceLanguage('python')?.id, 'python')
    assert.equal(fenceLanguage('nonsense'), null)
  })
})

describe('colours', () => {
  it('are runs of text by line, never markup', () => {
    const lines = toLines('<span class="hljs-comment">/* a\nb */</span>\n<img src=x onerror=1>&lt;b&gt;')
    assert.deepEqual(lines, [
      [{ text: '/* a', scopes: ['comment'] }],
      [{ text: 'b */', scopes: ['comment'] }],
      [{ text: '<img src=x onerror=1><b>', scopes: [] }],
    ])
  })

  it('come from the grammar the file needs', async () => {
    const hljs = await highlighter('json')
    const lines = paint(hljs, '{\n  "a": 1\n}', 'json')
    assert.equal(lines?.length, 3)
    assert.ok(lines?.[1]?.some(r => r.scopes.includes('number') && r.text === '1'))
  })

  it('of a log mark its levels', async () => {
    const hljs = await highlighter('log')
    const lines = paint(hljs, '2026-12-09 10:00:00 ERROR "boom"', 'log')
    assert.ok(lines?.[0]?.some(r => r.scopes.includes('deletion') && r.text === 'ERROR'))
  })
})

describe('markdown', () => {
  it('keeps a link as words and an image as its description', () => {
    const parts = splitInline('see [docs](javascript:alert(1)) and ![logo](https://x/y.png)')
    assert.deepEqual(parts.map(p => p.kind), ['text', 'link', 'text', 'image'])
    assert.equal(parts[1]?.text, 'docs')
    assert.equal(parts[3]?.text, 'logo')
  })

  it('reads blocks and leaves code untouched', () => {
    const got = blocks('# Title\n\n- a\n- b\n\n```py\nx = *y*\n```\n| a | b |\n|---|--:|\n| 1 | 2 |')
    assert.deepEqual(got.map(b => b.kind), ['head', 'list', 'code', 'table'])
    assert.deepEqual(got[2], { kind: 'code', lang: 'py', lines: ['x = *y*'] })
  })
})

describe('the list', () => {
  const entry = (name: string, kind: FileEntry['kind'], size = 0): FileEntry =>
    ({ name, kind, link: false, size, modified: size })

  it('puts folders first, then names as people read them', () => {
    const list = [entry('file-10', 'file'), entry('b', 'folder'), entry('file-2', 'file'), entry('A', 'folder')]
    assert.deepEqual(sorted(list, { by: 'name', down: false }).map(e => e.name), ['A', 'b', 'file-2', 'file-10'])
    assert.deepEqual(sorted(list, { by: 'name', down: true }).map(e => e.name), ['b', 'A', 'file-10', 'file-2'])
  })

  it('sorts by a column, folders still first', () => {
    const list = [entry('big', 'file', 9), entry('dir', 'folder'), entry('small', 'file', 1)]
    assert.deepEqual(sorted(list, { by: 'size', down: true }).map(e => e.name), ['dir', 'big', 'small'])
  })
})

describe('file explorer roots and tab disambiguation', () => {
  it('maps root kinds to paths and picks the most specific root for a path', () => {
    assert.equal(rootPath('home', '/home/dev'), '/home/dev')
    assert.equal(rootPath('tmp', '/home/dev'), '/tmp')
    assert.equal(rootPath('root', '/home/dev'), '/')

    assert.equal(rootForPath('/home/dev/work/a.rs', '/home/dev'), 'home')
    assert.equal(rootForPath('/home/dev', '/home/dev'), 'home')
    assert.equal(rootForPath('/home/dev2/a.rs', '/home/dev'), 'root')
    assert.equal(rootForPath('/tmp/cf-origin.pem', '/home/dev'), 'tmp')
    assert.equal(rootForPath('/tmp2/other', '/home/dev'), 'root')
    assert.equal(rootForPath('/etc/hosts', '/home/dev'), 'root')
  })

  it('computes shortest distinguishing folder labels for colliding basenames', () => {
    const unique = disambiguatedFolders(['/home/dev/main.rs', '/tmp/cf-origin.pem'])
    assert.equal(unique.size, 0)

    const acrossRoots = disambiguatedFolders(['/home/dev/foo', '/tmp/foo', '/foo'])
    assert.equal(acrossRoots.get('/home/dev/foo'), 'dev')
    assert.equal(acrossRoots.get('/tmp/foo'), '/tmp')
    assert.equal(acrossRoots.get('/foo'), '/')

    const sameParentName = disambiguatedFolders(['/home/dev/a/foo', '/tmp/a/foo'])
    assert.equal(sameParentName.get('/home/dev/a/foo'), 'dev/a')
    assert.equal(sameParentName.get('/tmp/a/foo'), '/tmp/a')
  })

  it('rejects traversal and root escape in preview files API', async () => {
    const api = previewFilesApi(v => Promise.resolve(v))
    const tmpListing = await api.filesList('p', '/tmp', 'tmp')
    assert.ok(tmpListing.entries.some(e => e.name === 'cf-origin.pem'))
    await assert.rejects(() => api.filesList('p', '../etc', 'tmp'))
    await assert.rejects(() => api.filesList('p', '/tmp/../etc', 'tmp'))
    await assert.rejects(() => api.filesList('p', '/etc', 'tmp'))
    await assert.rejects(() => api.filesList('p', '/tmp/a\0b', 'tmp'))
  })
})
