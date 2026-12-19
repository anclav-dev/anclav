/* Settings → About: auto-update switches for local guest images and remote server parts. */
import { useState } from 'react'
import { HardDriveIcon, ServerIcon } from 'lucide-react'

import { api, type AppSettings } from '~/shared/api'
import { t } from '~/shared/i18n'
import { setAutoUpdateImages } from '~/shared/image-update-store'
import { showError } from '~/shared/ui/error-toast'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'

export function AutoUpdateComponentRows({
  autoUpdateImages,
  autoUpdateServerParts,
  onSettingsChange,
}: {
  autoUpdateImages?: boolean
  autoUpdateServerParts?: boolean
  onSettingsChange?: (next: AppSettings) => void
}) {
  const [pendingImages, setPendingImages] = useState<boolean | null>(null)
  const [pendingParts, setPendingParts] = useState<boolean | null>(null)
  const imagesOn = pendingImages ?? Boolean(autoUpdateImages)
  const partsOn = pendingParts ?? Boolean(autoUpdateServerParts)

  const toggleImages = (next: boolean) => {
    setPendingImages(next)
    api.setAutoUpdateComponents({ images: next }).then(
      s => {
        setPendingImages(null)
        setAutoUpdateImages(Boolean(s.autoUpdateImages))
        onSettingsChange?.(s)
      },
      (e: unknown) => { setPendingImages(null); showError(e) },
    )
  }
  const toggleParts = (next: boolean) => {
    setPendingParts(next)
    api.setAutoUpdateComponents({ serverParts: next }).then(
      s => { setPendingParts(null); onSettingsChange?.(s) },
      (e: unknown) => { setPendingParts(null); showError(e) },
    )
  }

  return (
    <>
      <SettingsRow
        title={t('Auto-update guest images')}
        icon={<HardDriveIcon />}
        description={t('Automatically download newer local guest images when available.')}
        control={(
          <Switch
            aria-label={t('Auto-update guest images')}
            checked={imagesOn}
            onCheckedChange={v => toggleImages(Boolean(v))}
          />
        )}
      />
      <SettingsRow
        title={t('Auto-update server parts')}
        icon={<ServerIcon />}
        description={t('Automatically install newer server parts on ready remote servers when checked.')}
        control={(
          <Switch
            aria-label={t('Auto-update server parts')}
            checked={partsOn}
            onCheckedChange={v => toggleParts(Boolean(v))}
          />
        )}
      />
    </>
  )
}
