/* Host component for `UnlockStoreDialog`: subscribes to `onUnlockAsked` and
   lazily mounts the dialog only after an unlock is requested. Shared by the
   main app shell (`App.tsx`) and standalone `BrowserWindow` (`browser-main.tsx`). */
import { lazy, Suspense, useCallback, useEffect, useState } from 'react'

import { onUnlockAsked, type UnlockAsk } from '~/shared/secret-unlock'

const UnlockStoreDialog = lazy(() =>
  import('./UnlockStoreDialog').then(m => ({ default: m.UnlockStoreDialog })),
)

export function UnlockStoreHost() {
  const [ask, setAsk] = useState<UnlockAsk | null>(null)
  const [mounted, setMounted] = useState(false)
  if (ask !== null && !mounted) setMounted(true)
  const done = useCallback((finished: UnlockAsk) => {
    setAsk(cur => (cur === finished ? null : cur))
  }, [])
  useEffect(() => onUnlockAsked(setAsk), [])
  if (!mounted) return null
  return (
    <Suspense fallback={null}>
      <UnlockStoreDialog ask={ask} onDone={done} />
    </Suspense>
  )
}
