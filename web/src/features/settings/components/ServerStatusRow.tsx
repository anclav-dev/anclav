/* The top of a server's fold: its state in one plain line, what that means in
   one more, and at most one action — the one the server needs now («Add the
   key», «Install», «Update to …» when this app carries a newer server part).
   Checking again is the row's own «Check». */
import { DownloadIcon, KeyRoundIcon, PlugIcon } from 'lucide-react'

import type { ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { Hint } from '~/shared/ui/hint'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import type { ServerInstall } from './use-server-install'
import { serverStatus, serverToneHint } from './server-status'

export function ServerStatusRow({ server, install, onAddKey, showUpdateAction = true }: {
  server: ServerView
  install: ServerInstall
  onAddKey: () => void
  showUpdateAction?: boolean
}) {
  const status = serverStatus(server)
  const installing = install.busy === 'install'
  const action = status.next === 'addKey' ? (
    <Hint text={t('Log in once with a password or your key; the app adds its own')}>
      <Button size="xs" onClick={onAddKey}>
        <KeyRoundIcon aria-hidden />
        {t('Add the key')}
      </Button>
    </Hint>
  ) : status.next === 'install' ? (
    <Hint text={t('Put anclav’s programs and the machines’ service on the server')}>
      <Button size="xs" disabled={install.busy !== null} onClick={() => install.run('install')}>
        {installing ? <Spinner /> : <DownloadIcon aria-hidden />}
        {t('Install')}
      </Button>
    </Hint>
  ) : showUpdateAction && status.next === 'update' && server.partUpdate ? (
    <Hint text={t('Put this app’s version of the part on the server')}>
      <Button size="xs" variant="outline" disabled={install.busy !== null} onClick={() => install.run('install')}>
        {installing ? <Spinner /> : <DownloadIcon aria-hidden />}
        {t('Update to {v}', { v: server.partUpdate })}
      </Button>
    </Hint>
  ) : undefined
  const detail = server.partUpdate
    ? t('Server part {v} is available.', { v: server.partUpdate })
    : status.detail ?? undefined
  return (
    <SettingsRow icon={<PlugIcon />}
      title={(
        <span className="inline-flex min-w-0 items-center gap-1.5">
          <Dot tone={status.tone} hint={serverToneHint(server)} />
          <VisibleText text={status.title} />
        </span>
      )}
      description={install.progress ?? detail}
      control={action} />
  )
}
