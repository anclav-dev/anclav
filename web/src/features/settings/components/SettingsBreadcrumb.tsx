/* The breadcrumb above a settings section: «Settings / Section». */
import { ChevronRightIcon } from 'lucide-react'

import { sectionLabel, type SettingsSectionId } from '../model'
import { t } from '~/shared/i18n'

export function SettingsBreadcrumb({ section }: { section: SettingsSectionId }) {
  return (
    <nav aria-label={t('Where you are in settings')} className="min-w-0">
      <ol className="m-0 flex min-w-0 list-none items-center gap-2 p-0 text-sm sm:gap-3">
        <li className="flex shrink-0 items-center font-medium text-muted-foreground">{t('Settings')}</li>
        <li aria-hidden className="flex shrink-0 items-center text-muted-foreground/60">
          <ChevronRightIcon className="size-3.5" />
        </li>
        <li aria-current="page" className="flex min-w-0 items-center truncate font-medium text-foreground">
          {sectionLabel(section)}
        </li>
      </ol>
    </nav>
  )
}
