/* The browser preview's machine files: a small home with odd names and a
   few formats to colour, kept in memory, so the tab and its states can be
   reviewed. */
import type { ClipboardFallbackFile, FileEntry, FileListing, FilePreview, FileRoot, FilesApi } from './api-types'
import { CoreError } from './core-errors'

const HOME = '/home/dev'
const NOW = 1_765_000_000

const tree = new Map<string, FileEntry[]>([
  ['/', [folder('etc'), folder('home'), folder('tmp'), folder('usr')]],
  ['/etc', [file('hosts', 160)]],
  ['/home', [folder('dev')]],
  ['/tmp', [folder('cache'), file('cf-origin.pem', 1240), file('main.rs', 96)]],
  ['/tmp/cache', [file('state.json', 48)]],
  [HOME, [
    folder('work'), folder('.config'), file('.bashrc', 180),
    file('notes.md', 2048), file('photo.png', 68), file('build.log', 3_400_000),
    file('main.rs', 260), file('config.json', 120), file('deploy', 90), file('icon.svg', 140),
    file('evil\n‮gpj.exe', 12), { ...file('latest', 0), kind: 'folder', link: true },
  ]],
  [`${HOME}/work`, [
    folder('app'), folder('scratch'),
    ...Array.from({ length: 400 }, (_, i) => file(`file-${String(i).padStart(3, '0')}.txt`, i * 97)),
  ]],
  [`${HOME}/work/app`, [file('README.md', 512)]],
])

function folder(name: string): FileEntry {
  return { name, kind: 'folder', link: false, size: 4096, modified: NOW }
}

function file(name: string, size: number): FileEntry {
  return { name, kind: 'file', link: false, size, modified: NOW - size }
}

/** A one-pixel PNG. */
const PIXEL = 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg=='

function anchorOf(root?: FileRoot): string {
  if (root === 'home') return HOME
  if (root === 'tmp') return '/tmp'
  return '/'
}

function resolvePreviewPath(path: string, root?: FileRoot): string {
  const anchor = anchorOf(root)
  if (!path) return anchor
  if (path.includes('\0') || path.split('/').some(seg => seg === '.' || seg === '..')) {
    throw new CoreError({ kind: 'failed', code: 'fileName' })
  }
  const full = path.startsWith('/') ? path : `${anchor === '/' ? '' : anchor}/${path}`
  if (anchor !== '/' && full !== anchor && !full.startsWith(`${anchor}/`)) {
    throw new CoreError({ kind: 'failed', code: 'fileName' })
  }
  return full
}

function listing(path: string, root?: FileRoot): FileListing {
  const full = resolvePreviewPath(path, root)
  const entries = tree.get(full)
  if (!entries) throw new CoreError({ kind: 'failed', code: 'file', params: { why: 'notFound' } })
  return { entries, more: 0, unnamed: full === HOME ? 1 : 0 }
}

/** Texts by name, to see each one's colours. */
const SAMPLES: Record<string, string> = {
  'cf-origin.pem': '-----BEGIN CERTIFICATE-----\nMIIBIjANBgkqhkiG9w0BAQEFAAOCAQ8A\n-----END CERTIFICATE-----\n',
  hosts: '127.0.0.1 localhost\n::1 localhost\n',
  'main.rs': 'use std::env;\n\n/// Says hello.\nfn main() {\n    let name = env::args().nth(1).unwrap_or("world".into());\n    println!("hello, {name}! {}", 42);\n}',
  'config.json': '{\n  "name": "dev",\n  "port": 8080,\n  "debug": true,\n  "tags": ["a", null]\n}',
  deploy: '#!/usr/bin/env bash\nset -euo pipefail\n# Copy the build out\nfor f in dist/*; do echo "$f"; done',
  'icon.svg': '<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)">\n  <script>alert(1)</script>\n</svg>',
  '.bashrc': 'export PATH="$HOME/bin:$PATH"\nalias ll=\'ls -la\'',
  'notes.md': '# Notes\n\nA *quiet* **list** with `code` and [a link](https://example.com):\n\n- one\n- two ![a picture](https://example.com/x.png)\n\n```sh\necho "hi"\n```\n\n| a | b |\n|---|--:|\n| 1 | 2 |',
}

function preview(path: string, offset: number): FilePreview {
  if (path.endsWith('.png')) return { kind: 'image', mime: 'image/png', data: PIXEL, size: 68 }
  if (path.endsWith('.exe')) return { kind: 'nothing', size: 12 }
  const sample = SAMPLES[path.slice(path.lastIndexOf('/') + 1)]
  if (sample !== undefined) return { kind: 'text', text: sample, next: sample.length, size: sample.length }
  const size = path.endsWith('.log') ? 3_400_000 : 2048
  const text = Array.from({ length: 40 }, (_, i) => `2026-12-09 10:00:${String(i % 60).padStart(2, '0')} ${i % 7 ? 'INFO' : 'ERROR'} line ${offset + i}: text‮ from the machine`).join('\n')
  return { kind: 'text', text, next: Math.min(size, offset + 1_048_576), size }
}

/** Steps a transfer through to its end. */
async function steps(size: number, onProgress: (e: { done: number; total: number | null }) => void,
  wait: (ms: number) => Promise<void>): Promise<boolean> {
  for (let done = 0; done <= size; done += size / 8) {
    onProgress({ done, total: size })
    await wait(150)
  }
  return true
}

function previewPastedName(): string {
  const now = new Date()
  const p = (n: number) => String(n).padStart(2, '0')
  return `pasted-${now.getUTCFullYear()}${p(now.getUTCMonth() + 1)}${p(now.getUTCDate())}-${p(now.getUTCHours())}${p(now.getUTCMinutes())}${p(now.getUTCSeconds())}.png`
}

export function previewFilesApi(later: <T>(value: T) => Promise<T>): FilesApi {
  const wait = (ms: number) => new Promise<void>(resolve => { setTimeout(resolve, ms) })
  let tokenSeq = 1
  const staged = new Map<string, { name: string; size: number }>()
  const stage = (items: ClipboardFallbackFile[]) => items.map(item => {
    const token = `p${tokenSeq++}`
    staged.set(token, item)
    return { token, name: item.name, size: item.size }
  })
  return {
    filesHome: () => later(HOME),
    filesList: (_id, path, root) => later(null).then(() => listing(path, root)),
    filesPreview: (_id, path, offset, root) => later(null).then(() => preview(resolvePreviewPath(path, root), offset)),
    filesMakeFolder: (_id, at, name) => later(undefined).then(() => {
      tree.set(at, [folder(name), ...(tree.get(at) ?? [])])
      tree.set(`${at}/${name}`, [])
    }),
    filesRename: (_id, path, name) => later(undefined).then(() => {
      const at = path.slice(0, path.lastIndexOf('/')) || '/'
      tree.set(at, (tree.get(at) ?? []).map(e => (`${at}/${e.name}`.replace('//', '/') === path ? { ...e, name } : e)))
    }),
    filesDelete: (_id, path) => later(undefined).then(() => {
      const at = path.slice(0, path.lastIndexOf('/')) || '/'
      tree.set(at, (tree.get(at) ?? []).filter(e => `${at}/${e.name}`.replace('//', '/') !== path))
    }),
    filesDownload: (_id, _path, _folder, _title, _transfer, onProgress) => steps(4_000_000, onProgress, wait),
    filesPickUploads: () => later(stage([{ name: 'notes.md', size: 2048 }, { name: 'new.txt', size: 900_000 }])),
    filesPasteClipboard: fallback => later(
      stage(fallback && fallback.length > 0 ? fallback : [{ name: previewPastedName(), size: 42_180 }]),
    ),
    filesDiscardUploads: tokens => later(undefined).then(() => {
      for (const token of tokens) staged.delete(token)
    }),
    filesUpload: async (_id, at, token, overwrite, _transfer, onProgress) => {
      const item = staged.get(token)
      staged.delete(token)
      const ok = await steps(item?.size ?? 900_000, onProgress, wait)
      if (ok && item) {
        const list = tree.get(at) ?? []
        const filtered = overwrite ? list.filter(e => e.name !== item.name) : list
        if (overwrite || !list.some(e => e.name === item.name)) {
          tree.set(at, [...filtered, file(item.name, item.size)])
        }
      }
      return ok
    },
    filesCancel: () => later(undefined),
  }
}
