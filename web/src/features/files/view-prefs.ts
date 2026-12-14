/* How «Files» shows things, remembered in the browser (a view preference,
   not work state): dot names listed and long lines wrapped. */
import { useState } from 'react'

import { STORAGE_KEYS, readStored, writeStored, type StoredKey } from '~/shared/storage'

function useStoredFlag(key: StoredKey, initial: boolean): [boolean, (on: boolean) => void] {
  const [on, setOn] = useState(() => {
    const kept = readStored(key)
    return kept === null ? initial : kept === '1'
  })
  const set = (next: boolean) => {
    setOn(next)
    writeStored(key, next ? '1' : '0')
  }
  return [on, set]
}

/** Dot names are listed (greyed) unless the person hides them. */
export const useShowHidden = () => useStoredFlag(STORAGE_KEYS.filesHidden, true)

/** Long lines wrap unless the person turns it off. */
export const useWrapLines = () => useStoredFlag(STORAGE_KEYS.filesWrap, true)
