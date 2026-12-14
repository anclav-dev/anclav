/* Settings → Network: optional BYOK API keys for IP quality checks, stored
   encrypted in `vault.enc` (`VaultId::ip_reputation`). */
import { useEffect, useState } from 'react'
import { RadarIcon } from 'lucide-react'

import { api, type IpQualityKeysStatus } from '~/shared/api'
import { t } from '~/shared/i18n'
import { IpQualityKeysFold } from '~/shared/ip-quality/IpQualityKeysFold'
import { SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'

const EMPTY_KEYS: IpQualityKeysStatus = { ipqs: false, ipdata: false, abuseipdb: false }

export function IpQualityKeysSection() {
  const [status, setStatus] = useState<IpQualityKeysStatus>(EMPTY_KEYS)

  useEffect(() => {
    let active = true
    api.ipQualityKeysStatus().then(next => { if (active) setStatus(next) }, () => {})
    return () => { active = false }
  }, [])

  return (
    <SettingsSection title={t('IP quality')} icon={<RadarIcon aria-hidden />}>
      <SettingsNote>
        <IpQualityKeysFold status={status} onChange={setStatus} />
      </SettingsNote>
    </SettingsSection>
  )
}
