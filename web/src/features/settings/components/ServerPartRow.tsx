/* The server part (ADR 0019): what Anclav puts on a server so machines can
   run there. One row: its version there or «not installed», the install's
   step while it runs, and «Install» / «Update» and «Uninstall». */
import { useEffect, useState } from 'react'
import { DownloadIcon, PackageIcon } from 'lucide-react'

import { api, type ServerInstallEvent, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

function stepWords(e: ServerInstallEvent): string {
  switch (e.step) {
    case 'checking': return t('Checking the server…')
    case 'uploading': return e.total > 0
      ? t('Uploading: {n}%', { n: String(Math.floor((e.sent * 100) / e.total)) })
      : t('Uploading…')
    case 'unpacking': return t('Unpacking…')
    case 'installing': return t('Installing…')
  }
}

export function ServerPartRow({ server, onChange }: { server: ServerView; onChange: (s: ServerView) => void }) {
  const [busy, setBusy] = useState<'install' | 'uninstall' | null>(null)
  const [step, setStep] = useState<ServerInstallEvent | null>(null)
  const [confirming, setConfirming] = useState(false)
  useEffect(() => api.onServerInstall(e => { if (e.id === server.id) setStep(e) }), [server.id])

  const part = server.health.facts?.part ?? null
  const run = (kind: 'install' | 'uninstall') => {
    setBusy(kind)
    setStep(null)
    const call = kind === 'install' ? api.installServer(server.id) : api.uninstallServer(server.id)
    call.then(onChange, showError).finally(() => { setBusy(null); setStep(null) })
  }
  const description = busy === 'install'
    ? (step ? stepWords(step) : t('Checking the server…'))
    : busy === 'uninstall'
      ? t('Removing…')
      : part
        ? t('Version {v} is installed.', { v: part })
        : t('Not installed: machines need it to run on this server.')
  return (
    <SettingsRow title={t('Server part')} icon={<PackageIcon />} description={description}
      control={
        <span className="flex items-center gap-1.5">
          {part ? (
            <Button size="xs" variant="ghost" disabled={busy !== null} onClick={() => setConfirming(true)}>
              {t('Remove from the server')}
            </Button>
          ) : null}
          <Button size="xs" variant="outline" disabled={busy !== null || !server.installable}
            onClick={() => run('install')}>
            {busy === 'install' ? <Spinner /> : <DownloadIcon />}
            {part ? t('Update') : t('Install')}
          </Button>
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
