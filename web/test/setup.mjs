/* Turns the path resolver on for every test at once (carried over from veil). */
import { register } from 'node:module'
register('./resolve.mjs', import.meta.url)

/* The tests' language is English, the app's default (`shared/i18n`); a test of
   the Russian translation sets it itself (`setLangForTests('ru', ru)`). */
const { setLangForTests } = await import('../src/shared/i18n/index.ts')
setLangForTests('en')
