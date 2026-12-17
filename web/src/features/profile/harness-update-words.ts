/* What «Check for updates» on a harness says (ADR 0011), kept apart from the
   component so it is tested alone. A newer agent comes only with a newer app:
   the catalog pins each download by its digest and nothing unpinned is fetched. */
import type { AppUpdateCheck, HarnessRow } from '~/shared/api'
import { t } from '~/shared/i18n'

/** The installed version against the app's catalog and, once asked, whether a
 *  newer app is out (`null`: that could not be checked). */
export function updateCheckLine(h: HarnessRow, app: AppUpdateCheck | null): string | null {
  if (!h.installed) return null
  if (h.update === 'available') return t('{version} is available: «Update» installs it', { version: h.version })
  if (h.update === 'unknown') {
    return t('{installed} cannot be compared with {version}, the version anclav installs', {
      installed: h.installed, version: h.version,
    })
  }
  if (app === null) return t('Newest in this app version. Could not check for a newer app')
  if (app.updateAvailable) {
    return t('Newest in this app version. Newer agents come with app updates: anclav {version} is out', {
      version: app.latestVersion,
    })
  }
  return t('Up to date. Newer agents come with app updates')
}
