/* Dependency rules of the app (carried over from veil; README.md in this
   folder describes the layers).

   Layers, from the bottom: `src/shared` <- `src/features` <- `src/app` (the
   shell) <- `src/main.tsx`. A feature uses another feature only through
   that feature's `index.ts`.

   The gate is `npm run check:deps` (`scripts/checks/dependencies.ts`). */

/** The public API of a feature. */
const FEATURE_INDEX = '^src/features/[^/]+/index\\.tsx?$'

/** @type {import('dependency-cruiser').IConfiguration} */
module.exports = {
  forbidden: [
    {
      name: 'shared-is-the-bottom',
      comment: 'src/shared is used by everything and uses nothing of ours above it.',
      severity: 'error',
      from: { path: '^src/shared/' },
      to: { path: '^src/', pathNot: '^src/shared/' },
    },
    {
      name: 'features-below-the-shell',
      comment: 'Features never import the shell (src/app).',
      severity: 'error',
      from: { path: '^src/features/' },
      to: { path: '^src/app/' },
    },
    {
      name: 'feature-public-api',
      comment: "A feature reaches another feature only through that feature's index.ts.",
      severity: 'error',
      from: { path: '^src/features/([^/]+)/' },
      to: { path: '^src/features/', pathNot: ['^src/features/$1/', FEATURE_INDEX] },
    },
    {
      name: 'feature-public-api-outside',
      comment: "Code outside src/features reaches a feature only through its index.ts.",
      severity: 'error',
      from: { path: '^src/', pathNot: '^src/features/' },
      to: { path: '^src/features/', pathNot: FEATURE_INDEX },
    },
    {
      name: 'app-is-the-top',
      comment: 'Only the entry point (src/main.tsx) imports the shell (src/app).',
      severity: 'error',
      from: { path: '^src/', pathNot: '^src/(app/|main\\.tsx$)' },
      to: { path: '^src/app/' },
    },
    {
      name: 'no-circular',
      comment: 'Import cycles hide the real layering. Move the shared part down or invert it.',
      severity: 'error',
      from: {},
      to: { circular: true },
    },
    {
      name: 'no-node-builtins-in-browser',
      comment: 'App code runs in a web view: no Node built-in modules.',
      severity: 'error',
      from: { path: '^src/' },
      to: { dependencyTypes: ['core'] },
    },
    {
      name: 'no-dev-dependencies-in-source',
      comment: 'Shipped code imports only `dependencies` from package.json, not devDependencies.',
      severity: 'error',
      from: { path: '^src/' },
      to: { dependencyTypes: ['npm-dev'], dependencyTypesNot: ['type-only'] },
    },
    {
      name: 'no-undeclared-packages',
      comment: 'Every imported package is declared in package.json.',
      severity: 'error',
      from: {},
      to: { dependencyTypes: ['npm-no-pkg', 'npm-unknown'] },
    },
    {
      name: 'no-unresolvable',
      comment: 'Every import resolves to a file or a package.',
      severity: 'error',
      from: {},
      to: { couldNotResolve: true },
    },
  ],
  options: {
    doNotFollow: { path: 'node_modules' },
    /* TypeScript 7 has no compiler API for dependency-cruiser; swc parses
       TS and TSX instead. Type-only imports count: they couple modules too. */
    parser: 'swc',
    tsPreCompilationDeps: true,
    tsConfig: { fileName: 'tsconfig.app.json' },
    enhancedResolveOptions: {
      exportsFields: ['exports'],
      conditionNames: ['import', 'require', 'node', 'default', 'types'],
      mainFields: ['module', 'main', 'types'],
      extensions: ['.ts', '.tsx', '.js', '.mjs', '.json'],
    },
  },
}
