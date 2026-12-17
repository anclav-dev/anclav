/* The app's places (veil's `lib/tabs.ts`, our items): what the sidebar
   lists and the address (`#settings/<section>`, `#components`,
   `#profile/<id>/<view>`) names. Opening a profile is not a place of its own:
   it is the Overview's page of that profile, so the Overview row is not
   highlighted while one is open. A reload comes back to the profile and its
   view; Back returns to the place before. */
import type { ComponentType } from 'react'
import { HouseIcon, SettingsIcon, ShapesIcon } from 'lucide-react'

import { isProfileView, type ProfileView } from '~/features/profile'
import { t } from '~/shared/i18n'

export type Tab = 'overview' | 'settings' | 'components'

export type TabItem = {
  id: Tab
  label: string
  icon: ComponentType<{ className?: string; 'aria-hidden'?: boolean }>
  /** Its hover hint, and the keys that open it (`KEY_ACTIONS`). */
  hint?: string
  action?: string
}

export const OVERVIEW: TabItem = {
  id: 'overview', label: t('Overview'), icon: HouseIcon, hint: t('All your profiles and their machines at a glance'),
}
export const SETTINGS: TabItem = {
  id: 'settings', label: t('Settings'), icon: SettingsIcon,
  hint: t('Settings of the whole app: keys, security, servers, updates'), action: 'settings.open',
}
/** The component gallery: development builds only. */
export const COMPONENTS: TabItem = { id: 'components', label: t('Components'), icon: ShapesIcon }

/** Where the window is: a section, a profile's page in one of its views, or a
 *  staged session transfer review screen (`#transfer/<id>`). */
export type Address = {
  tab: Tab
  profile: string | null
  view: ProfileView | null
  transfer: string | null
  transferProfile: string | null
}

const PROFILE_HASH = '#profile/'
const TRANSFER_HASH = '#transfer/'

/** What an address opens; the gallery only where it exists. */
export function addressFromHash(hash: string, gallery: boolean): Address {
  if (hash.startsWith('#settings')) return { tab: 'settings', profile: null, view: null, transfer: null, transferProfile: null }
  if (gallery && hash === '#components') return { tab: 'components', profile: null, view: null, transfer: null, transferProfile: null }
  if (hash.startsWith(TRANSFER_HASH)) {
    const [id, profileId] = hash.slice(TRANSFER_HASH.length).split('/').map(decodeURIComponent)
    if (id) return { tab: 'overview', profile: null, view: null, transfer: id, transferProfile: profileId || null }
  }
  if (hash.startsWith(PROFILE_HASH)) {
    const [id, view] = hash.slice(PROFILE_HASH.length).split('/').map(decodeURIComponent)
    if (id) return { tab: 'overview', profile: id, view: isProfileView(view) ? view : null, transfer: null, transferProfile: null }
  }
  return { tab: 'overview', profile: null, view: null, transfer: null, transferProfile: null }
}

/** The address of a profile's page in one of its views. */
export function profileHash(id: string, view: ProfileView): string {
  return `${PROFILE_HASH}${encodeURIComponent(id)}/${view}`
}

/** The address of a staged session transfer review screen. */
export function transferHash(id: string, profileId?: string | null): string {
  const base = `${TRANSFER_HASH}${encodeURIComponent(id)}`
  return profileId ? `${base}/${encodeURIComponent(profileId)}` : base
}

/** The address of a section; the Overview keeps a clean one. Settings keep
 *  the section they had (`features/settings` writes it). */
export function hashOfTab(tab: Tab, current: string): string {
  if (tab === 'settings') return current.startsWith('#settings') ? current : '#settings'
  return tab === 'components' ? '#components' : ''
}
