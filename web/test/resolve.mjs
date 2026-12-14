/* Node resolves modules by exact file name; the bundler resolves them the
   way the sources are written.

   The sources say `import { num } from '../lib/format'`, without an
   extension, as is usual with Vite, and `~/features/voice` for a feature's
   public index. Node finds neither.

   Rewriting every import for the tests would let the tests dictate the code
   style. So this is a tiny resolver: when no file matches as written, try
   `.ts`, `.tsx`, `/index.ts` and `/index.tsx`. Exactly what the bundler
   does, and nothing more.

   Node strips types but does not compile JSX, and it does not know that a
   stylesheet import is the bundler's business. So `load` compiles `.tsx`
   with swc (the bundler's own JSX transform, `react-jsx`) and gives a `.css`
   import an empty module: render tests can import components as they are.
   The bundler also gives each module `import.meta.env`; a source module here
   gets a development one (the sample data, the gallery). */
import { existsSync, readFileSync, statSync } from 'node:fs'
import { createRequire } from 'node:module'
import { transformSync } from '@swc/core'
import { fileURLToPath, pathToFileURL } from 'node:url'
import { dirname, resolve as join } from 'node:path'

const TRY = ['.ts', '.tsx', '/index.ts', '/index.tsx']

/** What the bundler's development server gives a module as `import.meta.env`. */
const ENV = "import.meta.env ??= { DEV: true, PROD: false, MODE: 'development' };\n"

/* `~/…` is `src/…`, as in vite.config.ts and tsconfig.app.json: T3 Code
   writes its imports this way, and the files ported from it keep them. */
const SRC = join(dirname(fileURLToPath(import.meta.url)), '..', 'src')

/* CommonJS packages whose named exports Node cannot detect (a bundled UMD
   file) load through `require` and re-export what it gives. */
const CJS = new Set([
  '@xterm/xterm',
  '@xterm/addon-fit',
  '@xterm/addon-unicode11',
  '@xterm/addon-web-links',
  '@xterm/addon-webgl',
])

export async function resolve(specifier, context, next) {
  if (CJS.has(specifier) && context.parentURL?.startsWith('file:')) {
    return { url: `anclav-cjs:${specifier}?from=${encodeURIComponent(context.parentURL)}`, shortCircuit: true }
  }
  const aliased = specifier.startsWith('~/')
  if ((aliased || specifier.startsWith('.')) && context.parentURL?.startsWith('file:')) {
    const base = dirname(fileURLToPath(context.parentURL))
    const full = aliased ? join(SRC, specifier.slice(2)) : join(base, specifier)
    const file = existsSync(full) && statSync(full).isFile()
    if (aliased && file) {
      return next(pathToFileURL(full).href, context)
    }
    if (!file) {
      for (const ext of TRY) {
        if (existsSync(full + ext)) {
          return next(pathToFileURL(full + ext).href, context)
        }
      }
    }
  }
  return next(specifier, context)
}

export async function load(url, context, next) {
  if (url.startsWith('anclav-cjs:')) {
    const [specifier, query] = url.slice('anclav-cjs:'.length).split('?from=')
    const from = decodeURIComponent(query)
    // The names are read here, in the loader's own thread, which has no
    // browser globals; a UMD wrapper only needs `self` to exist.
    globalThis.self ??= globalThis
    const names = Object.keys(createRequire(from)(specifier)).filter(n => /^[A-Za-z_$][\w$]*$/.test(n))
    const source = [
      "import { createRequire } from 'node:module'",
      `const m = createRequire(${JSON.stringify(from)})(${JSON.stringify(specifier)})`,
      'export default m',
      names.length ? `export const { ${names.join(', ')} } = m` : '',
    ].join('\n')
    return { format: 'module', source, shortCircuit: true }
  }
  if (url.startsWith('file:') && url.endsWith('.css')) {
    return { format: 'module', source: '', shortCircuit: true }
  }
  if (url.startsWith('file:') && url.endsWith('.ts') && fileURLToPath(url).startsWith(SRC)) {
    const loaded = await next(url, context)
    return { ...loaded, source: ENV + String(loaded.source), shortCircuit: true }
  }
  if (url.startsWith('file:') && url.endsWith('.tsx')) {
    const filename = fileURLToPath(url)
    const { code } = transformSync(readFileSync(filename, 'utf8'), {
      filename,
      sourceMaps: 'inline',
      jsc: {
        parser: { syntax: 'typescript', tsx: true },
        transform: { react: { runtime: 'automatic' } },
        target: 'es2022',
      },
      module: { type: 'es6' },
    })
    return { format: 'module', source: ENV + code, shortCircuit: true }
  }
  return next(url, context)
}
