/* Settings → Browser extension: one browser's row (its state in a word, a
   plain line and the one action it needs) and, while the person adds the
   extension, the few steps the browser asks for (`BrowserExtensionSteps`).
   Browsers do not let an app add an extension for the person: the app opens
   the right page and puts the path on the clipboard. Each browser shows its
   own icon (taken from the installed app), a plain one while it loads or when
   it has none. */
import { CompassIcon } from 'lucide-react'

import type { BrowserHostStatus } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Hint } from '~/shared/ui/hint'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'

import { shortBrowserLabel, type ExtensionState } from './browser-extension'
import { AddSteps, type AddGuide } from './BrowserExtensionSteps'

/** What the state means beyond the row's line, as the badge's hover hint. */
function stateHint(state: ExtensionState): string {
  switch (state) {
    case 'working': return t('The extension is in this browser and talks to anclav')
    case 'updating': return t('The browser still runs the older version for now')
    case 'repair': return t('The link between the browser and anclav needs setting up again')
    case 'silent': return t('The browser is open, but the extension may have been removed')
    case 'unused': return t('No word for over a day; the browser may not have been open')
    case 'elsewhere': return t('This copy came from an older anclav folder')
    case 'notAdded': return t('The extension is not in this browser yet')
  }
}

function StateBadge({ state }: { state: ExtensionState }) {
  return <Hint text={stateHint(state)}>{stateBadge(state)}</Hint>
}

function stateBadge(state: ExtensionState) {
  switch (state) {
    case 'working': return <Badge size="sm" variant="success">{t('Works', undefined, 'extension')}</Badge>
    case 'updating': return <Badge size="sm" variant="info">{t('Updating', undefined, 'extension')}</Badge>
    case 'repair': return <Badge size="sm" variant="warning">{t('Needs repair')}</Badge>
    case 'silent': return <Badge size="sm" variant="warning">{t('Not responding', undefined, 'extension')}</Badge>
    case 'unused': return <Badge size="sm" variant="outline">{t('Not used lately', undefined, 'extension')}</Badge>
    case 'elsewhere': return <Badge size="sm" variant="warning">{t('Add again', undefined, 'state')}</Badge>
    case 'notAdded': return <Badge size="sm" variant="outline">{t('Not added', undefined, 'extension')}</Badge>
  }
}

function stateLine(state: ExtensionState, firefox: boolean, browser: string): string | undefined {
  switch (state) {
    case 'working':
      return firefox
        ? t('{browser} removes it when it closes: add it again after a restart.', { browser })
        : t('Updates itself together with anclav.')
    case 'updating': return t('Moves to the new version by itself within an hour.')
    case 'repair': return t('The extension is in the browser but cannot reach anclav.')
    case 'silent': return t('{browser} is open, but its extension has not talked to anclav. If it was removed, add it again.', { browser })
    case 'unused': return t('Not heard from for over a day, most likely because {browser} has not been open since. It checks in again when it starts.', { browser })
    case 'elsewhere': return t('It was added from an older place and cannot update itself. Add it again: it takes the old one’s place.')
    case 'notAdded':
      return firefox
        ? t('{browser} keeps it only until it closes.', { browser })
        : t('Moves a signed-in site from this browser into a profile.')
  }
}

/** The browser's own icon; a quiet square while icons load, the browser compass when it has none. */
function BrowserIcon({ icon }: { icon: string | null | undefined }) {
  if (icon === undefined) return <Skeleton className="size-4" />
  if (icon === null) return <CompassIcon />
  return <img src={icon} alt="" draggable={false} className="size-4" />
}

export function BrowserExtensionRow({ browser, icon, state, busy, disabled, blocked, guide, path, onAdd, onRepair, onCopy, onCopyPage, onOpen, onCancel }: {
  browser: BrowserHostStatus
  /** Its icon as a `data:` URL; `null`: it has none; `undefined`: still loading. */
  icon: string | null | undefined
  state: ExtensionState
  busy: boolean
  disabled: boolean
  /** Why its action cannot run now (shown as the button's hint); null when it can. */
  blocked: string | null
  guide: AddGuide | null
  path: string | null
  onAdd: () => void
  onRepair: () => void
  onCopy: () => void
  onCopyPage: () => void
  onOpen: () => void
  onCancel?: () => void
}) {
  const firefox = browser.kind === 'firefox'
  const name = shortBrowserLabel(browser)
  const add = state === 'notAdded' || state === 'elsewhere' || state === 'silent' || state === 'unused' || (firefox && state === 'working')
  const label = state === 'notAdded' ? t('Add to {browser}', { browser: name }) : t('Add again')
  return (
    <SettingsRow
      icon={<BrowserIcon icon={icon} />}
      title={(
        <span className="inline-flex flex-wrap items-center gap-1.5">
          <span>{browser.label}</span>
          <StateBadge state={state} />
        </span>
      )}
      description={stateLine(state, firefox, shortBrowserLabel(browser))}
      control={state === 'repair' ? (
        <Hint wrap text={blocked ?? (busy ? '' : t('Set the link up again so the extension reaches anclav'))}>
          <Button size="xs" variant="outline" disabled={disabled} onClick={onRepair}>
            {busy ? <Spinner size="xs" /> : null}
            {t('Repair')}
          </Button>
        </Hint>
      ) : add ? (
        // Unused is no fault: adding again stays at hand, but quiet.
        <Hint wrap text={blocked ?? (busy ? '' : t('Opens the browser’s extensions page and copies the path to load'))}>
          <Button size="xs" variant={state === 'unused' ? 'ghost' : 'outline'} disabled={disabled} onClick={onAdd}>
            {busy ? <Spinner size="xs" /> : null}
            {label}
          </Button>
        </Hint>
      ) : null}
    >
      {guide ? <AddSteps browser={browser} guide={guide} path={path} onCopy={onCopy} onCopyPage={onCopyPage} onOpen={onOpen} onCancel={onCancel} /> : null}
    </SettingsRow>
  )
}
