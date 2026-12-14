import { lazy } from 'react'

export const NewProfileDialog = lazy(() => import('./NewProfileDialog').then(m => ({ default: m.NewProfileDialog })))
export type { CreatedProfileMeta } from './new-profile-submit'
export { OverviewPage } from './OverviewPage'
export { ProfilesSection } from './ProfilesSection'
