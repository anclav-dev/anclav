/* Web pages open in a profile's own browser, never on the computer (ADR 0010):
   a link goes to the profile browser only as an http or https page, nothing in
   the app opens a page itself, and only the person's own actions open or raise
   a browser window: what a machine reports never does. */
import { strict as assert } from 'node:assert'
import { readFileSync, readdirSync, statSync } from 'node:fs'
import { join } from 'node:path'
import { describe, it } from 'node:test'

import { onProfileBrowserPage, onProgramPageRequest, requestProgramPage, showInProfileBrowser } from '../src/shared/browser-pages.ts'
import { ARM_MS, armed, asking, hostOf, localhostCallbackPort, pagesToAsk } from '../src/app/program-pages.ts'
import type { ProfileSummary } from '../src/shared/api.ts'

const WEB = new URL('..', import.meta.url).pathname
const SRC = join(WEB, 'src')
const files = (dir: string): string[] => readdirSync(dir).flatMap(name => {
  const path = join(dir, name)
  return statSync(path).isDirectory() ? files(path) : /\.tsx?$/.test(name) ? [path] : []
})

describe('pages stay in the machine', () => {
  it('a link reaches the profile browser only as a web page', () => {
    const got: [string, string | undefined][] = []
    const stop = onProfileBrowserPage((id, url) => got.push([id, url]))
    showInProfileBrowser('work', 'https://claude.ai/oauth/authorize?x=1')
    showInProfileBrowser('work', 'http://localhost:1455/auth/callback')
    showInProfileBrowser('work', 'file:///etc/passwd')
    showInProfileBrowser('work', 'javascript:alert(1)')
    showInProfileBrowser('work')
    stop()
    showInProfileBrowser('work', 'https://example.com/')
    assert.deepEqual(got, [
      ['work', 'https://claude.ai/oauth/authorize?x=1'],
      ['work', 'http://localhost:1455/auth/callback'],
      ['work', undefined],
    ])
  })

  it('only the person opens or raises a browser window', () => {
    const callers = files(SRC)
      .filter(path => /showInProfileBrowser\(|browserShow\(/.test(readFileSync(path, 'utf8')))
      .map(path => path.slice(SRC.length + 1))
      .sort()
    // A link the person clicks in the terminal (in the page or its own
    // window), «Browser» on the profile's page or by its
    // key (⇧⌘B), the person opening a profile whose page waits or answering
    // «Open» to the page a program asked for; the shell passes those on to
    // the core.
    assert.deepEqual(callers, [
      'app/ProfileTopBar.tsx',
      'app/ProgramPageDialog.tsx',
      'app/browser-pages.ts',
      'app/useAppKeys.ts',
      'features/profile/ControlHubBrowserSection.tsx',
      'features/profiles/ProfilesSection.tsx',
      'features/profiles/new-profile-submit.ts',
      'features/terminal/TerminalWindow.tsx',
      'features/terminal/sessions.ts',
      'features/transfer/SessionTransferPage.tsx',
      'shared/api-types-browser.ts',
      'shared/browser-pages.ts',
      'shared/ip-quality/IpQualityModal.tsx',
    ])
    const store = readFileSync(join(SRC, 'shared/profiles-store.ts'), 'utf8')
    assert.doesNotMatch(store, /browser/i, 'the list a machine changes opens nothing')
  })

  it('nothing in the app opens a page on the computer', () => {
    const opener = /\bwindow\.open\(|plugin-opener|plugin-shell|openUrl\(|target=["']_blank/
    const found = files(SRC).filter(path => opener.test(readFileSync(path, 'utf8')))
    assert.deepEqual(found, [])
    const pkg = JSON.parse(readFileSync(join(WEB, 'package.json'), 'utf8')) as { dependencies: Record<string, string> }
    assert.deepEqual(Object.keys(pkg.dependencies).filter(d => /opener|shell/.test(d)), [])
  })

})

describe('a page a program in the machine asks for', () => {
  const profile = (id: string, page: string | undefined, opened: number) =>
    ({ id, name: id, browserPage: page, browserOpened: opened }) as unknown as ProfileSummary

  it('is asked about one at a time, oldest profile first, and again only for a newer page', () => {
    const list = [profile('work', 'https://claude.ai/oauth', 1), profile('home', 'https://github.com/login/device', 2),
      profile('idle', undefined, 0)]
    const none = new Map<string, number>()
    const pages = pagesToAsk(list, none)
    assert.deepEqual(pages.map(p => p.profileId), ['work', 'home'])
    const first = asking(null, pages)
    assert.equal(first?.ask.profileId, 'work')
    // More from the same machine while it shows: counted, never a second modal.
    const more = pagesToAsk([profile('work', 'https://claude.ai/other', 4), list[1]], none)
    assert.deepEqual(asking(first!.ask, more), { ask: first!.ask, more: 3 })
    // Answered up to its count: the next profile's page comes next.
    const answered = new Map([['work', 4]])
    assert.deepEqual(pagesToAsk([profile('work', 'https://claude.ai/other', 4), list[1]], answered).map(p => p.profileId),
      ['home'])
    assert.equal(hostOf('https://claude.ai/oauth?x=1'), 'claude.ai')
  })

  it('cannot be confirmed in its first second', () => {
    assert.ok(ARM_MS >= 1000)
    assert.equal(armed(10_000, 10_000 + ARM_MS - 1), false)
    assert.equal(armed(10_000, 10_000 + ARM_MS), true)
    const dialog = readFileSync(join(SRC, 'app/ProgramPageDialog.tsx'), 'utf8')
    // The first focus is «Do not open» (the dialog's action): Enter never opens.
    assert.ok(dialog.includes("{t('Do not open')}</DialogAction>"))
    assert.doesNotMatch(dialog, /api\.|sendKeys|terminal/, 'it never reaches the machine')
  })

  it('detects localhost OAuth callback ports safely across redirect_uri and redirect_url', () => {
    assert.equal(
      localhostCallbackPort('https://claude.ai/oauth/authorize?redirect_uri=http%3A%2F%2Flocalhost%3A54321%2Fcallback'),
      '54321',
    )
    assert.equal(
      localhostCallbackPort('https://auth.openai.com/oauth/authorize?redirect_uri=http://127.0.0.1:1455/auth/callback'),
      '1455',
    )
    assert.equal(
      localhostCallbackPort('https://example.com/auth?redirect_url=http://[::1]:8080/cb'),
      '8080',
    )
    assert.equal(
      localhostCallbackPort('https://example.com/auth?redirect_uri=&redirect_url=http://localhost:8080/cb'),
      '8080',
    )
    assert.equal(
      localhostCallbackPort('javascript:alert(1)?redirect_uri=http://localhost:8080/cb'),
      null,
    )
    assert.equal(
      localhostCallbackPort('https://example.com/auth?redirect_uri=http://localhost/callback'),
      '80',
    )
    assert.equal(
      localhostCallbackPort('https://example.com/auth?redirect_uri=https://127.0.0.1/callback'),
      '443',
    )
    assert.equal(
      localhostCallbackPort('https://example.com/auth?redirect_uri=https://app.example.com/callback'),
      null,
    )
    assert.equal(localhostCallbackPort('https://github.com/login/device'), null)
    assert.equal(localhostCallbackPort('https://example.com/auth?redirect_uri=not-a-url'), null)
    assert.equal(localhostCallbackPort('not-a-url'), null)
  })

  it('requestProgramPage forwards only http and https pages', () => {
    const got: [string, string][] = []
    const stop = onProgramPageRequest((id, url) => got.push([id, url]))
    requestProgramPage('work', 'https://claude.ai/oauth/authorize')
    requestProgramPage('work', 'file:///etc/passwd')
    requestProgramPage('work', 'javascript:alert(1)')
    stop()
    requestProgramPage('work', 'https://example.com')
    assert.deepEqual(got, [['work', 'https://claude.ai/oauth/authorize']])
  })
})
