/* Settings: the app's own preferences in veil's settings frame. */
import { lazy } from 'react'

export const SettingsPage = lazy(() => import('./components/SettingsPage').then(m => ({ default: m.SettingsPage })))
export { hashOfSection } from './model'
export const UnlockStoreDialog = lazy(() => import('./components/UnlockStoreDialog').then(m => ({ default: m.UnlockStoreDialog })))
export { UnlockStoreHost } from './components/UnlockStoreHost'
