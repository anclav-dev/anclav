/* Installing (or updating) and removing a server's part (ADR 0019), with the
   step while it runs: one per server, shared by the status row's «Install»
   and the part's row under «More». */
import { useEffect, useState } from 'react'

import { api, type ServerInstallEvent, type ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { showError } from '~/shared/ui/error-toast'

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

export type ServerInstall = ReturnType<typeof useServerInstall>

/** Installing (or updating) and removing the server part, with the step
 *  while it runs: one per server, shared by every place that offers it. */
export function useServerInstall(server: ServerView, onChange: (s: ServerView) => void) {
  const [busy, setBusy] = useState<'install' | 'uninstall' | null>(null)
  const [step, setStep] = useState<ServerInstallEvent | null>(null)
  useEffect(() => api.onServerInstall(e => { if (e.id === server.id) setStep(e) }), [server.id])
  const run = (kind: 'install' | 'uninstall') => {
    setBusy(kind)
    setStep(null)
    const call = kind === 'install' ? api.installServer(server.id) : api.uninstallServer(server.id)
    call.then(onChange, showError).finally(() => { setBusy(null); setStep(null) })
  }
  const progress = busy === 'install'
    ? (step ? stepWords(step) : t('Checking the server…'))
    : busy === 'uninstall' ? t('Removing…') : null
  return { busy, progress, run }
}

