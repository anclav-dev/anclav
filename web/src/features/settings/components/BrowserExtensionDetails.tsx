/* Settings → Browser extension, under a quiet «More»: how the extension
   reaches anclav, where its folder is, every extension ID the browsers let
   reach anclav (one that is not anclav's own can be removed), a Chrome ID for
   a repackaged copy, and taking the helper out of every browser. For
   developers and the curious; the rows above need none of it. */
import { useState } from 'react'
import { ChevronRightIcon, FolderOpenIcon } from 'lucide-react'

import type { AllowedExtensionId, NativeHostStatus } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { FullText, Hint } from '~/shared/ui/hint'
import { Input } from '~/shared/ui/input'
import { SettingsNote } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'

import { isValidChromeExtensionId } from './browser-extension'

function Fact({ label, value }: { label: string; value: string }) {
  return (
    <div className="flex min-w-0 flex-wrap items-baseline gap-x-2">
      <span>{label}</span>
      <FullText text={value} className="font-mono text-2xs text-foreground" />
    </div>
  )
}

/** The extension IDs the browsers let reach anclav; one that is not anclav's own has «Remove». */
function AllowedIds({ ids, busy, onRemoveId }: {
  ids: AllowedExtensionId[]
  busy: boolean
  onRemoveId: (id: AllowedExtensionId) => void
}) {
  if (ids.length === 0) return null
  return (
    <div className="flex flex-col gap-1">
      <span>{t('Extensions the browsers let reach anclav:')}</span>
      <ul className="flex flex-col gap-1">
        {ids.map(entry => (
          <li key={`${entry.kind}:${entry.id}`} className="flex min-w-0 flex-wrap items-center gap-x-2 gap-y-1">
            <span>{entry.kind === 'firefox' ? 'Firefox' : 'Chrome'}</span>
            <FullText text={entry.id} className="font-mono text-2xs text-foreground" />
            {entry.own ? (
              <Hint text={t('The extension anclav ships; it always stays')}><span>{t('anclav’s own')}</span></Hint>
            ) : (
              <Hint text={t('Stop this extension from reaching anclav')}>
                <Button size="xs" variant="outline" disabled={busy} onClick={() => onRemoveId(entry)}>{t('Remove')}</Button>
              </Hint>
            )}
          </li>
        ))}
      </ul>
    </div>
  )
}

/** What «Apply» does, or why it cannot now; none while the line says why. */
function applyHint(cliReady: boolean, invalid: boolean, busy: boolean): string {
  if (busy || invalid) return ''
  if (!cliReady) return t('The anclav command line is missing: reinstall the app')
  return t('Let the extension with this ID reach anclav')
}

export function BrowserExtensionDetails({ status, chromeId, busy, revealing, onChromeIdChange, onApplyChromeId, onRemoveId, onReveal, onRemove }: {
  status: NativeHostStatus
  chromeId: string
  busy: boolean
  revealing: boolean
  onChromeIdChange: (value: string) => void
  onApplyChromeId: () => void
  onRemoveId: (id: AllowedExtensionId) => void
  onReveal: () => void
  onRemove: () => void
}) {
  const invalid = !isValidChromeExtensionId(chromeId)
  const [open, setOpen] = useState(invalid)
  return (
    <SettingsNote>
      <Collapsible open={open || invalid} onOpenChange={setOpen}>
        <CollapsibleTrigger className="group/fold flex items-center gap-1.5 rounded-md text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
          <ChevronRightIcon aria-hidden
            className="size-3.5 shrink-0 transition-transform duration-hover motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
          <span>{t('More')}</span>
        </CollapsibleTrigger>
        <CollapsiblePanel>
          <div className="flex flex-col gap-3 pt-3">
            <p>{t('The extension talks to anclav only on this computer, through the browser’s channel for local apps (Native Messaging): no network ports are opened.')}</p>
            <div className="flex flex-col gap-1">
              {status.extensionDisplayPath ? <Fact label={t('Folder')} value={status.extensionDisplayPath} /> : null}
              {status.extensionVersion ? <Fact label={t('Version')} value={status.extensionVersion} /> : null}
              {status.defaultFirefoxId ? <Fact label={t('Firefox add-on ID')} value={status.defaultFirefoxId} /> : null}
            </div>
            <AllowedIds ids={status.allowedIds} busy={busy} onRemoveId={onRemoveId} />
            <div className="flex flex-col gap-1.5">
              <span>{t('Chrome extension ID, only for a copy you packed with your own key:')}</span>
              <div className="flex flex-wrap items-center gap-2">
                <Input
                  font="mono"
                  size="compact"
                  maxLength={64}
                  spellCheck={false}
                  value={chromeId}
                  disabled={busy}
                  aria-label={t('Chrome / Brave extension ID')}
                  aria-invalid={invalid || undefined}
                  placeholder={status.defaultExtensionId ?? 'abcdefghijklmnopabcdefghijklmnop'}
                  className="max-w-72"
                  onChange={e => onChromeIdChange(e.currentTarget.value)}
                  onKeyDown={e => { if (e.key === 'Enter' && !invalid) onApplyChromeId() }}
                />
                <Hint wrap text={applyHint(status.cliReady, invalid, busy)}>
                  <Button size="xs" variant="outline" disabled={busy || invalid || !status.cliReady} onClick={onApplyChromeId}>
                    {t('Apply')}
                  </Button>
                </Hint>
              </div>
              {invalid ? (
                <span role="alert" className="text-destructive-foreground">{t('Enter 32 lowercase letters from a to p, or leave empty.')}</span>
              ) : null}
            </div>
            <div className="flex flex-wrap items-center gap-2">
              {status.extensionAvailable ? (
                <Hint text={t('Show the extension’s files in your file manager')}>
                  <Button size="xs" variant="outline" disabled={revealing} onClick={onReveal}>
                    {revealing ? <Spinner size="xs" /> : <FolderOpenIcon aria-hidden />}
                    {t('Reveal folder')}
                  </Button>
                </Hint>
              ) : null}
              {status.wrapperInstalled ? (
                <Hint text={t('No browser’s extension reaches anclav until it is added again')}>
                  <Button size="xs" variant="destructive-outline" disabled={busy} onClick={onRemove}>
                    {t('Disconnect all browsers')}
                  </Button>
                </Hint>
              ) : null}
            </div>
          </div>
        </CollapsiblePanel>
      </Collapsible>
    </SettingsNote>
  )
}
