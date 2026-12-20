/* Settings → Browser extension: the few steps a browser asks for while the
   person adds the extension, with the exact names of its buttons. anclav opens
   the browser at its extensions page when the browser lets it (Firefox always;
   a Chromium browser on macOS once the person lets anclav control it) and puts
   the path to load on the clipboard. When the browser only opened, the page's
   address is on the clipboard instead and the first step is pasting it. */
import { CopyIcon, ExternalLinkIcon } from 'lucide-react'

import type { BrowserHostStatus, OpenedBrowser } from '~/shared/api'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button } from '~/shared/ui/button'
import { FullText, Hint } from '~/shared/ui/hint'
import { Spinner } from '~/shared/ui/spinner'

import { shortBrowserLabel } from './browser-extension'

/** The steps shown after «Add»: how far the browser opened (`opening` while
 *  anclav waits for it, `failed` when it did not open) and what is on the
 *  clipboard. */
export type AddGuide = {
  browser: string
  opened: OpenedBrowser | 'opening' | 'failed'
  copied: 'path' | 'page' | null
}

/** The steps in the browser, with its own button names; `byHand`: the page is
 *  not open yet and the clipboard holds its address. */
function stepsFor(firefox: boolean, byHand: boolean): string[] {
  const mac = desktopPlatform() === 'mac'
  const go = mac ? '⇧⌘G' : 'Ctrl+L'
  const paste = mac ? '⌘V' : 'Ctrl+V'
  const enter = mac ? 'Return' : 'Enter'
  const pick = (button: string) => byHand
    ? t('Click «{copy}», press {go}, paste the path with {paste} and press {enter}, then click «{button}».', { copy: t('Copy path'), go, paste, enter, button })
    : t('Press {go}, paste the path with {paste} and press {enter}, then click «{button}».', { go, paste, enter, button })
  const open = byHand ? [t('Click the address bar, paste the address with {paste} and press {enter}.', { paste, enter })] : []
  if (firefox) {
    const load = t('Load Temporary Add-on…', undefined, 'firefox')
    return [...open, t('Click «{button}».', { button: load }), pick(t('Open', undefined, 'file picker'))]
  }
  return [
    ...open,
    t('Turn on «{toggle}» in the top right corner.', { toggle: t('Developer mode', undefined, 'chrome') }),
    t('Click «{button}».', { button: t('Load unpacked', undefined, 'chrome') }),
    pick(t('Select', undefined, 'file picker')),
  ]
}

function headline(guide: AddGuide, name: string): string {
  switch (guide.opened) {
    case 'opening': return t('Opening {browser}…', { browser: name })
    case 'page':
      return guide.copied === 'path'
        ? `${t('{browser} is open at its extensions page.', { browser: name })} ${t('The path is copied.')}`
        : t('{browser} is open at its extensions page.', { browser: name })
    case 'browser':
      return guide.copied === 'page'
        ? t('{browser} is open but cannot be sent to its extensions page: its address is copied.', { browser: name })
        : t('{browser} is open but cannot be sent to its extensions page.', { browser: name })
    case 'failed':
      return guide.copied === 'page'
        ? t('Open {browser}: the address of its extensions page is copied.', { browser: name })
        : t('Open {browser} and its extensions page.', { browser: name })
  }
}

export function AddSteps({ browser, guide, path, onCopy, onCopyPage, onOpen, onCancel }: {
  browser: BrowserHostStatus
  guide: AddGuide
  path: string | null
  onCopy: () => void
  onCopyPage: () => void
  onOpen: () => void
  onCancel?: () => void
}) {
  const name = shortBrowserLabel(browser)
  const firefox = browser.kind === 'firefox'
  if (guide.opened === 'opening') {
    return (
      <div className="flex flex-col gap-2 ps-6 pt-1 pb-3 text-xs" aria-live="polite">
        <div className="flex flex-wrap items-center gap-2">
          <p className="flex items-center gap-1.5 text-foreground"><Spinner size="xs" />{headline(guide, name)}</p>
          {onCancel ? (
            <Button size="xs" variant="ghost" onClick={onCancel}>{t('Cancel')}</Button>
          ) : null}
        </div>
        {!firefox && desktopPlatform() === 'mac' ? (
          <p className="text-muted-foreground">
            {t('If macOS asks whether anclav may control {browser}, allow it: anclav then opens its extensions page there.', { browser: name })}
          </p>
        ) : null}
      </div>
    )
  }
  const byHand = guide.opened !== 'page'
  return (
    <div className="flex flex-col gap-2 ps-6 pt-1 pb-3 text-xs" aria-live="polite">
      <p className="text-foreground">{headline(guide, name)}</p>
      {byHand ? (
        <div className="flex min-w-0 flex-wrap items-center gap-2">
          <FullText text={browser.extensionsPage} className="font-mono text-2xs text-muted-foreground" />
          <Button size="xs" variant="outline" onClick={onCopyPage}><CopyIcon aria-hidden />{t('Copy address')}</Button>
        </div>
      ) : null}
      <ol className="flex list-decimal flex-col gap-1 ps-4 text-muted-foreground">
        {stepsFor(firefox, byHand).map(step => <li key={step}>{step}</li>)}
      </ol>
      {path ? (
        <div className="flex min-w-0 flex-col gap-1.5">
          <FullText text={path} className="font-mono text-2xs text-muted-foreground" />
          <div className="flex flex-wrap items-center gap-2">
            <Hint text={t('The folder to choose in the window the browser opens')}>
              <Button size="xs" variant="outline" onClick={onCopy}><CopyIcon aria-hidden />{t('Copy path')}</Button>
            </Hint>
            <Button size="xs" variant="outline" onClick={onOpen}><ExternalLinkIcon aria-hidden />{t('Open the page again')}</Button>
          </div>
        </div>
      ) : null}
      <p className="text-muted-foreground">{t('anclav notices the extension by itself once it is in.')}</p>
    </div>
  )
}
