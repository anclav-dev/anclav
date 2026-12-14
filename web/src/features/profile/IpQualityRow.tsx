/* Compact «IP quality» row in Profile → Network beside «Ready check».
   Opens the on-demand Carbon IP reputation modal without requiring a running VM. */
import { useState } from 'react'
import { RadarIcon } from 'lucide-react'

import type { ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { IpQualityModal } from '~/shared/ip-quality/IpQualityModal'
import { Button } from '~/shared/ui/button'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'

export function IpQualityRow({ profile }: { profile: ProfileDetail }) {
  const [open, setOpen] = useState(false)
  const exitKind = profile.exitView?.kind ?? profile.exit
  const disabled = exitKind === 'none'
  const browserReady = profile.state === 'running' && profile.browserCap === 'ready'

  return (
    <>
      <SettingsRow
        icon={<RadarIcon />}
        title={t('IP quality')}
        description={disabled
          ? t('Set a proxy, WireGuard, or Tor exit to check IP quality.')
          : t('Check exit IP reputation, datacenter flags, and geo consistency.')}
        control={
          <Button size="xs" variant="outline" disabled={disabled} onClick={() => setOpen(true)}>
            {t('Check IP quality')}
          </Button>
        }
      />
      <IpQualityModal
        open={open}
        target={{
          kind: 'profile',
          profileId: profile.id,
          label: profile.name,
          exitKind,
          browserReady,
        }}
        onClose={() => setOpen(false)}
      />
    </>
  )
}
