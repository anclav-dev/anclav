/* React subscription to Settings → Appearance (`shared/appearance`), synced
   within the window via CustomEvent and across windows via `storage`. */
import { useEffect, useState } from 'react'

import { APPEARANCE_EVENT, APPEARANCE_KEY, loadAppearance, type Appearance } from '~/shared/appearance'

export function useAppearance(): Appearance {
  const [look, setLook] = useState(loadAppearance)
  useEffect(() => {
    const read = () => setLook(loadAppearance())
    const onStorage = (e: StorageEvent) => { if (e.key === APPEARANCE_KEY || e.key === null) read() }
    window.addEventListener(APPEARANCE_EVENT, read)
    window.addEventListener('storage', onStorage)
    return () => {
      window.removeEventListener(APPEARANCE_EVENT, read)
      window.removeEventListener('storage', onStorage)
    }
  }, [])
  return look
}
