/* Which language a file's text is in, for its colours: by the file's name
   first, then by the first line (a `#!` line, `<?xml`, `<?php`, an HTML
   doctype, a diff's head). Only the languages the highlighter registers
   (`highlight.ts`); anything else is plain text. Pure, no highlighter. */

/** The highlighter's grammars (`highlight.ts` loads each when first needed). */
export type LanguageId =
  | 'bash' | 'c' | 'cpp' | 'css' | 'diff' | 'dockerfile' | 'go' | 'ini' | 'java' | 'javascript'
  | 'json' | 'kotlin' | 'log' | 'makefile' | 'markdown' | 'php' | 'python' | 'ruby' | 'rust'
  | 'scss' | 'sql' | 'swift' | 'typescript' | 'xml' | 'yaml'

/** A grammar and the format's name as people call it (TOML is read by the
 *  INI grammar, but it is TOML). */
export type CodeLanguage = { id: LanguageId; label: string }

const lang = (id: LanguageId, label: string): CodeLanguage => ({ id, label })

const own = <V>(map: Record<string, V>, key: string): V | undefined =>
  Object.hasOwn(map, key) ? map[key] : undefined

const BY_EXT: Record<string, CodeLanguage> = {}
const put = (language: CodeLanguage, exts: string) => { for (const e of exts.split(' ')) BY_EXT[e] = language }
put(lang('json', 'JSON'), 'json jsonc json5 jsonl ndjson geojson webmanifest')
put(lang('yaml', 'YAML'), 'yaml yml')
put(lang('ini', 'TOML'), 'toml')
put(lang('ini', 'INI'), 'ini cfg conf cnf properties service socket timer mount desktop')
put(lang('markdown', 'Markdown'), 'md markdown mdx')
put(lang('bash', 'Shell'), 'sh bash ksh')
put(lang('bash', 'Zsh'), 'zsh')
put(lang('python', 'Python'), 'py pyi pyw')
put(lang('javascript', 'JavaScript'), 'js mjs cjs')
put(lang('javascript', 'JSX'), 'jsx')
put(lang('typescript', 'TypeScript'), 'ts mts cts')
put(lang('typescript', 'TSX'), 'tsx')
put(lang('rust', 'Rust'), 'rs')
put(lang('go', 'Go'), 'go')
put(lang('c', 'C'), 'c h')
put(lang('cpp', 'C++'), 'cc cpp cxx hh hpp hxx ino')
put(lang('java', 'Java'), 'java')
put(lang('kotlin', 'Kotlin'), 'kt kts')
put(lang('swift', 'Swift'), 'swift')
put(lang('ruby', 'Ruby'), 'rb rake gemspec')
put(lang('php', 'PHP'), 'php phtml')
put(lang('xml', 'HTML'), 'html htm xhtml')
put(lang('xml', 'XML'), 'xml xsd xsl xslt plist rss atom csproj')
put(lang('xml', 'SVG'), 'svg')
put(lang('css', 'CSS'), 'css')
put(lang('scss', 'SCSS'), 'scss sass less')
put(lang('sql', 'SQL'), 'sql')
put(lang('dockerfile', 'Dockerfile'), 'dockerfile containerfile')
put(lang('makefile', 'Makefile'), 'mk mak')
put(lang('diff', 'Diff'), 'diff patch')
put(lang('log', 'Log'), 'log')

/** Whole names (lower case) that say what a file is without an extension. */
const BY_NAME: Record<string, CodeLanguage> = {
  dockerfile: lang('dockerfile', 'Dockerfile'),
  containerfile: lang('dockerfile', 'Dockerfile'),
  makefile: lang('makefile', 'Makefile'),
  gnumakefile: lang('makefile', 'Makefile'),
  '.bashrc': lang('bash', 'Shell'),
  '.bash_profile': lang('bash', 'Shell'),
  '.bash_aliases': lang('bash', 'Shell'),
  '.bash_logout': lang('bash', 'Shell'),
  '.profile': lang('bash', 'Shell'),
  '.zshrc': lang('bash', 'Zsh'),
  '.zprofile': lang('bash', 'Zsh'),
  '.zshenv': lang('bash', 'Zsh'),
  '.env': lang('bash', 'Env'),
  '.gitconfig': lang('ini', 'INI'),
  '.editorconfig': lang('ini', 'INI'),
  'cargo.lock': lang('ini', 'TOML'),
  'poetry.lock': lang('ini', 'TOML'),
  'uv.lock': lang('ini', 'TOML'),
  gemfile: lang('ruby', 'Ruby'),
  rakefile: lang('ruby', 'Ruby'),
}

/** A `#!` line's program → its grammar. */
const INTERPRETERS: Record<string, CodeLanguage> = {
  sh: lang('bash', 'Shell'), bash: lang('bash', 'Shell'), dash: lang('bash', 'Shell'), ksh: lang('bash', 'Shell'),
  zsh: lang('bash', 'Zsh'), python: lang('python', 'Python'), node: lang('javascript', 'JavaScript'),
  deno: lang('typescript', 'TypeScript'), bun: lang('typescript', 'TypeScript'), ruby: lang('ruby', 'Ruby'),
  php: lang('php', 'PHP'),
}

/** `#!/usr/bin/env -S python3 -u` → `python`. */
function interpreter(line: string): string {
  const words = line.slice(2).trim().split(/\s+/)
  let program = words[0]?.split('/').pop() ?? ''
  if (program === 'env') program = words.slice(1).find(w => !w.startsWith('-')) ?? ''
  return program.replace(/[\d.]+$/, '')
}

function byFirstLine(line: string): CodeLanguage | null {
  if (line.startsWith('#!')) return own(INTERPRETERS, interpreter(line)) ?? null
  const head = line.trimStart().slice(0, 64).toLowerCase()
  if (head.startsWith('<?xml')) return lang('xml', 'XML')
  if (head.startsWith('<?php')) return lang('php', 'PHP')
  if (head.startsWith('<!doctype html') || head.startsWith('<html')) return lang('xml', 'HTML')
  if (head.startsWith('<svg')) return lang('xml', 'SVG')
  if (head.startsWith('diff --git ') || head.startsWith('--- a/')) return lang('diff', 'Diff')
  return null
}

const ALIASES: Record<string, string> = {
  shell: 'sh', console: 'sh', python: 'py', javascript: 'js', typescript: 'ts', rust: 'rs', golang: 'go',
  ruby: 'rb', kotlin: 'kt', docker: 'dockerfile', make: 'mk', 'c++': 'cpp', html: 'html',
}

/** A code block's label in Markdown (` ```python `) → its language. */
export function fenceLanguage(label: string): CodeLanguage | null {
  const low = label.trim().toLowerCase()
  if (!low) return null
  return own(BY_EXT, own(ALIASES, low) ?? low) ?? own(BY_NAME, low) ?? null
}

/** The language of a file called `name` whose text starts with `firstLine`;
 *  `null` — plain text. */
export function codeLanguage(name: string, firstLine: string): CodeLanguage | null {
  const low = name.toLowerCase()
  const named = own(BY_NAME, low)
    ?? (low.startsWith('dockerfile.') ? BY_NAME.dockerfile : undefined)
    ?? (low.startsWith('.env.') ? BY_NAME['.env'] : undefined)
  if (named) return named
  const dot = low.lastIndexOf('.')
  const ext = dot > 0 ? own(BY_EXT, low.slice(dot + 1)) : undefined
  return ext ?? byFirstLine(firstLine)
}
