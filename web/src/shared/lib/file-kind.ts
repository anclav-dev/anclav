/* What kind a file is by its name, for its icon (veil's `lib/fileTree.ts`):
   code, data, text, a style sheet, an image, a script, a config, a lock, an
   archive. */

export type FileKind = 'code' | 'data' | 'text' | 'style' | 'image' | 'shell' | 'config' | 'lock' | 'archive' | 'other'

const BY_EXT = new Map<string, FileKind>()
const put = (kind: FileKind, exts: string) => { for (const e of exts.split(' ')) BY_EXT.set(e, kind) }
put('code', 'py pyi ts tsx mts cts js jsx mjs cjs go rs rb java kt kts swift c h cc cpp hpp cs php lua scala dart vue svelte sql zig ex exs erl hs ml clj html htm')
put('data', 'json jsonl ndjson csv tsv xml yaml yml toml plist')
put('text', 'md mdx txt rst adoc org log')
put('style', 'css scss sass less styl')
put('image', 'png jpg jpeg gif webp svg ico bmp avif heic tif tiff')
put('shell', 'sh bash zsh fish ps1 bat cmd')
put('config', 'ini cfg conf cnf env properties editorconfig service socket timer')
put('lock', 'lock')
put('archive', 'zip tar gz tgz xz bz2 zst 7z rar deb rpm dmg iso')

const CONFIG_NAMES = new Set(['dockerfile', 'containerfile', 'makefile', '.gitignore', '.gitattributes',
  '.dockerignore', '.env', '.npmrc', '.nvmrc', '.python-version', 'procfile', '.bashrc', '.zshrc', '.profile',
  '.bash_profile', '.gitconfig'])

export function fileKindOf(name: string): FileKind {
  const low = name.toLowerCase()
  if (CONFIG_NAMES.has(low) || low.startsWith('.env.')) return 'config'
  if (low.endsWith('-lock.json') || low.endsWith('.lock')) return 'lock'
  const dot = low.lastIndexOf('.')
  if (dot <= 0) return 'other'
  return BY_EXT.get(low.slice(dot + 1)) ?? 'other'
}

/** A dot name: hidden by the machine's own convention. */
export function isHiddenName(name: string): boolean {
  return name.startsWith('.')
}
