/* The server part (ADR 0019): what anclav puts on a server so machines can
   run there. One row (under the server's «More»): its version there or «not
   installed», the install's step while it runs, and «Install» / «Update» and
   «Uninstall»; «Update» is «Check for update», and «Update to …» shows only
   when this app carries a newer part. The install also keeps machines running
   after the person logs out (it turns lingering on). */
import { useState } from 'react'
import { DownloadIcon, PackageIcon, RefreshCwIcon } from 'lucide-react'

import type { ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Hint } from '~/shared/ui/hint'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { usePartUpdate } from './use-part-update'
import type { ServerInstall } from './use-server-install'

/** What «Install» / «Update» does, or why it cannot now; none while it runs. */
function installHint(server: ServerView, part: string | null, busy: boolean): string {
  if (busy) return ''
  if (!server.installable) return t('First fix what the check found, listed above')
  return part
    ? t('Put this app’s version of the part on the server')
    : t('Put anclav’s programs and the machines’ service on the server')
}

function partWords(part: string, next: string | null, latest: boolean): string {
  if (next) return t('Version {v} is installed; {next} is available.', { v: part, next })
  return latest ? t('Version {v} is installed: it is the latest.', { v: part }) : t('Version {v} is installed.', { v: part })
}

export function ServerPartRow({ server, install, onChange }: {
  server: ServerView
  install: ServerInstall
  onChange: (s: ServerView) => void
}) {
  const { busy, progress, run } = install
  const [confirming, setConfirming] = useState(false)
  const update = usePartUpdate(server, onChange)
  const part = server.health.facts?.part ?? null
  const next = server.partUpdate ?? null
  const description = progress ?? (part
    ? partWords(part, next, update.latest)
    : t('Not installed: machines need it to run on this server.'))
  return (
    <SettingsRow title={t('Server part')} icon={<PackageIcon />} description={description}
      control={
        <span className="flex items-center gap-1.5">
          {part ? (
            <Hint text={t('Take anclav’s programs off; the profiles’ folders stay')}>
              <Button size="xs" variant="ghost" disabled={busy !== null} onClick={() => setConfirming(true)}>
                {t('Remove from the server')}
              </Button>
            </Hint>
          ) : null}
          {part && !next ? (
            <Button size="xs" variant="outline" disabled={busy !== null || update.checking} onClick={update.check}>
              {update.checking ? <Spinner /> : <RefreshCwIcon />}
              {t('Check for update')}
            </Button>
          ) : (
            <Hint wrap text={installHint(server, part, busy !== null)}>
              <Button size="xs" variant="outline" disabled={busy !== null || (!next && !server.installable)}
                onClick={() => run('install')}>
                {busy === 'install' ? <Spinner /> : <DownloadIcon />}
                {next ? t('Update to {v}', { v: next }) : t('Install')}
              </Button>
            </Hint>
          )}
        </span>
      }>
      <ConfirmDialog open={confirming} title={<VisibleText text={t('Uninstall the server part from «{name}»?', { name: server.name })} />}
        action={t('Remove from the server')} destructive onClose={() => setConfirming(false)}
        onConfirm={() => { setConfirming(false); run('uninstall') }}>
        {t('anclav’s programs and the machines’ service go from the server; the profiles’ folders stay.')}
      </ConfirmDialog>
    </SettingsRow>
  )
}
