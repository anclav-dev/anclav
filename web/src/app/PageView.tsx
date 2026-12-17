/* The main area's page, under the top bar and beside the right panel (the
   work area's tabs cover it while there are some): a
   column up to 70 rem that scrolls, starting at its top for each place.
   Settings fit the area (their section list stays, only the section
   scrolls). */
import { lazy, Suspense } from 'react'

import { ProfilePage, type ProfileView } from '~/features/profile'
import { OverviewPage } from '~/features/profiles'
import { SettingsPage } from '~/features/settings'
import { SessionTransferPage } from '~/features/transfer'
import { cn } from '~/shared/lib/cn'
import { ProfilePageSkeleton, SettingsPageSkeleton } from '~/shared/ui/page-skeletons'
import { SettingsGroupSkeleton } from '~/shared/ui/skeleton'

import type { Tab } from './tabs'

// Development only: Vite drops this branch, and the gallery with it, from
// release builds.
const ComponentsPage = import.meta.env.DEV ? lazy(() => import('~/features/gallery')) : null

/** Whether this build has the component gallery. */
export const GALLERY = ComponentsPage !== null

export function PageView({
  tab, profile, view, settingsExpanded, onSettingsExpandedChange, transfer, transferProfile, hidden, visible = !hidden,
  onProfile, onView, onDeleted, onNewProfile, onSwitcher, onTransfer,
  onOpenExtensionSettings, onOpenSecretsSettings, onOverview, onSetupImage, imageRev,
}: {
  tab: Tab
  /** On the Overview: the profile whose page is shown. */
  profile: string | null
  view: ProfileView | null
  /** Controlled Full-Screen vs Peek Drawer state for the open profile. */
  settingsExpanded?: boolean
  onSettingsExpandedChange?: (expanded: boolean) => void
  /** Dedicated staged session transfer id (`#transfer/<id>`). */
  transfer: string | null
  transferProfile: string | null
  /** The work area's tabs cover it: kept, not drawn. */
  hidden: boolean
  /** False while hidden behind another workspace surface or maximized terminal. */
  visible?: boolean
  onProfile: (id: string, view?: ProfileView) => void
  onView: (id: string, view: ProfileView, opts?: { replace?: boolean }) => void
  onDeleted: (id: string) => void
  onNewProfile: () => void
  onSwitcher: () => void
  onTransfer: (transferId: string, profileId?: string | null) => void
  onOpenExtensionSettings: () => void
  onOpenSecretsSettings: () => void
  onOverview: () => void
  onSetupImage: () => void
  imageRev: number
}) {
  const isSettings = tab === 'settings'
  const isProfile = tab === 'overview' && !transfer && profile !== null
  const key = transfer ? `transfer:${transfer}` : isProfile ? `profile:${profile}` : tab
  return (
    <div key={key} hidden={hidden}
      className={cn('flex min-h-0 min-w-0 flex-1 flex-col',
        isSettings || isProfile ? 'overflow-hidden' : 'overflow-x-clip overflow-y-auto overscroll-none [scrollbar-gutter:stable]')}>
      <main id={`panel-${tab}`} role="tabpanel" aria-labelledby={`tab-${tab}`}
        className={cn('animate-enter motion-reduce:animate-none',
          isSettings
            ? 'flex min-h-0 min-w-0 flex-1'
            : isProfile
              ? 'relative flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden'
              : 'mx-auto flex min-h-full w-full max-w-280 flex-col px-8 pt-6 pb-16 narrow:px-4 narrow:pt-6 narrow:pb-14')}>
        {tab === 'components' && ComponentsPage ? (
          <Suspense fallback={<SettingsGroupSkeleton rows={4} title />}>
            <ComponentsPage />
          </Suspense>
        ) : isSettings ? (
          <Suspense fallback={<SettingsPageSkeleton />}>
            <SettingsPage />
          </Suspense>
        ) : transfer ? (
          <SessionTransferPage
            transferId={transfer}
            initialProfileId={transferProfile}
            onBack={onOverview}
            onOpenProfile={(id, nextView) => onProfile(id, nextView)}
          />
        ) : profile ? (
          <Suspense fallback={<ProfilePageSkeleton />}>
            <ProfilePage id={profile} view={view ?? 'overview'}
              visible={visible && !hidden}
              settingsExpanded={settingsExpanded}
              onSettingsExpandedChange={onSettingsExpandedChange}
              onView={(next, opts) => onView(profile, next, opts)}
              onDeleted={() => onDeleted(profile)}
              onCloned={id => onProfile(id, 'overview')}
              onOpenTransfer={onTransfer}
              onOpenExtensionSettings={onOpenExtensionSettings}
              onOpenSecretsSettings={onOpenSecretsSettings} />
          </Suspense>
        ) : (
          <OverviewPage onOpen={onProfile} onNew={onNewProfile} onSwitcher={onSwitcher}
            onSetupImage={onSetupImage} imageRev={imageRev} />
        )}
      </main>
    </div>
  )
}
