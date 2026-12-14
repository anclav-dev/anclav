/* Shared right-click submenu builder for moving a profile into a folder and
   customizing its icon & colour (used by both Overview rows and Sidebar items). */
import { api, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { t } from '~/shared/i18n'
import type { MenuEntry } from '~/shared/lib/context-menu'
import { refreshProfiles } from '~/shared/profiles-store'
import { showError } from '~/shared/ui/error-toast'

export function isProfileDeletable(profile: Pick<ProfileSummary, 'state'>): boolean {
  return profile.state === 'stopped' || profile.state === 'failed'
}

export function moveProfileToFolder(profileId: string, folderId: string | null): void {
  api.setProfileFolder(profileId, folderId).then(() => {
    refreshProfiles()
  }, showError)
}

/** Context menu entries offering «Move to folder» and optional «Icon & color…» for a profile row. */
export function moveToFolderContextItems(
  profile: ProfileSummary,
  folders: readonly ProfileFolder[],
  onNewFolder?: () => void,
  onEditAppearance?: () => void,
): MenuEntry[] {
  const folderItems: MenuEntry[] = folders.map(f => ({
    label: f.name,
    checked: profile.folder === f.id,
    run: () => moveProfileToFolder(profile.id, f.id),
  }))
  const subItems: MenuEntry[] = [
    ...folderItems,
    ...(folderItems.length > 0 ? ['sep' as const] : []),
    {
      label: t('No folder'),
      checked: !profile.folder,
      run: () => moveProfileToFolder(profile.id, null),
    },
    ...(onNewFolder ? ['sep' as const, { label: t('New folder…'), run: onNewFolder }] : []),
  ]
  const entries: MenuEntry[] = [{ label: t('Move to folder'), items: subItems }]
  if (onEditAppearance) {
    entries.push({ label: t('Icon & color…'), run: onEditAppearance })
  }
  return entries
}
