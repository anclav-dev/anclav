/* Settings → Storage: compact view of host-side caches reused across profiles,
   including the SHA-256-verified harness binary cache with 1-click cleanup. */
import { useState } from 'react'
import { HardDriveIcon, PackageIcon } from 'lucide-react'

import { api, type AppSettings, type HarnessCacheView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'

import { Button } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

const EMPTY_CACHE: HarnessCacheView = { count: 0, totalBytes: 0, entries: [] }

export function StorageSection({ value, onChange }: {
  value?: HarnessCacheView
  onChange: (next: AppSettings) => void
}) {
  const cache = value ?? EMPTY_CACHE
  const [busy, setBusy] = useState(false)
  const [freed, setFreed] = useState<number | null>(null)

  const clear = () => {
    setBusy(true)
    api.clearHarnessCache()
      .then(done => {
        setFreed(done.bytes)
        onChange(done.settings)
        showToast(t('Agent installers cache cleared'), 'success')
      }, showError)
      .finally(() => setBusy(false))
  }

  const summary = cache.count > 0
    ? `${tn(cache.count, { one: '{n} cached', other: '{n} cached' })} · ${sizeText(cache.totalBytes)}`
    : freed !== null
      ? t('Freed {size}', { size: sizeText(freed) })
      : t('Empty')

  return (
    <SettingsSection title={t('Storage')} icon={<HardDriveIcon aria-hidden />}>
      <SettingsRow
        title={t('Agent installers cache')}
        icon={<PackageIcon />}
        description={t('Verified AI agent installers kept on this computer and reused across profiles, including offline ones.')}
        control={
          <div className="flex items-center gap-3">
            <span className="text-xs text-muted-foreground tabular-nums">{summary}</span>
            <Hint wrap text={cache.count === 0 ? t('Nothing is saved yet') : t('Delete the saved installers; they download again when needed')}>
              <Button size="xs" variant="outline" disabled={busy || cache.count === 0} onClick={clear}>
                {busy ? <Spinner /> : null}
                {t('Clear cache')}
              </Button>
            </Hint>
          </div>
        }>
        {cache.entries.length > 0 ? (
          <div className="flex flex-wrap gap-x-4 gap-y-1 ps-6 pt-1 pb-2 text-xs text-muted-foreground">
            {cache.entries.map(entry => (
              <span key={`${entry.id}-${entry.arch}-${entry.version}`} className="tabular-nums">
                <VisibleText text={`${entry.title} ${entry.version}`} /> · {sizeText(entry.size)}
              </span>
            ))}
          </div>
        ) : null}
      </SettingsRow>
    </SettingsSection>
  )
}
