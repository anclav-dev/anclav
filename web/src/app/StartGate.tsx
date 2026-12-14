/* The start screen over the shell until the first data — the profile list —
   has come from the core (`StartScreen`). The shell is drawn under it all the
   while, so nothing waits once the list is there. A failure stays on it with
   «Retry»; once the list came, it never shows again (a later reload is the
   pages' own business). */
import { useEffect, useState } from 'react'

import { t } from '~/shared/i18n'
import { useProfiles } from '~/shared/profiles-store'

import { msUntilStartScreen } from './start-screen-delay'
import { StartScreen } from './StartScreen'

export function StartGate() {
  const { state, reload } = useProfiles()
  const [started, setStarted] = useState(false)
  const [due, setDue] = useState(() => msUntilStartScreen() === 0)
  if (!started && state.status === 'ready') setStarted(true)
  useEffect(() => {
    if (due || started) return
    const id = setTimeout(() => setDue(true), msUntilStartScreen())
    return () => clearTimeout(id)
  }, [due, started])
  if (started || state.status === 'ready') return null
  if (state.status === 'error') return <StartScreen failure={state.message} onRetry={reload} />
  return due ? <StartScreen status={t('Loading profiles…')} /> : null
}
