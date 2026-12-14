/* New matched profile destination panel on `SessionTransferPage`: profile name,
   summary of auto-configured Isolated Browser + Device Identity settings, Proxy Library
   picker, and Create profile & import CTA. */
import { CompassIcon, GlobeIcon, PlusIcon, ShieldCheckIcon, TagIcon } from 'lucide-react'

import type { PendingTransferDetail, SavedProxyView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { countryFlag } from '~/shared/profile-words'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsFooter, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import {
  formatScreen, matchedOsLabel, osLabel, rankProxiesForCountry,
} from './transfer-compare'

const OFFLINE_VALUE = '__offline__'

function proxyOptionLabel(proxy: SavedProxyView): string {
  const flag = countryFlag(proxy.lastCheck?.country)
  const base = proxy.name ? `${proxy.name} · ${proxy.endpoint}` : proxy.endpoint
  const prefix = flag ? `${flag} ` : ''
  return `${prefix}${base}`
}

export function TransferNewProfilePanel({
  transfer, name, onNameChange, proxies, proxyId, onProxyChange, selectedCookieCount, creating, locked = false, onCreate,
}: {
  transfer: PendingTransferDetail
  name: string
  onNameChange: (value: string) => void
  proxies: SavedProxyView[]
  proxyId: string | null
  onProxyChange: (id: string | null) => void
  selectedCookieCount: number
  creating: boolean
  locked?: boolean
  onCreate: () => void
}) {
  const ranked = rankProxiesForCountry(proxies, null)
  const options = [
    { value: OFFLINE_VALUE, label: t('Offline (configure network later)') },
    ...ranked.map(p => ({
      value: p.id,
      label: proxyOptionLabel(p),
    })),
  ]

  const matchedOs = osLabel(matchedOsLabel(transfer.hints.os))
  const screenText = formatScreen(transfer.hints.screen)

  return (
    <SettingsSection title={t('New matched profile')} icon={<PlusIcon />}>
      <SettingsRow
        title={t('Profile name')}
        icon={<TagIcon />}
        description={t('Defaults to the primary domain if left blank.')}
        control={(
          <Input
            aria-label={t('Profile name')}
            className="w-60"
            value={name}
            disabled={creating || locked}
            placeholder={transfer.primaryDomain ?? t('Session')}
            onChange={e => onNameChange(e.currentTarget.value)}
          />
        )}
      />
      <SettingsRow
        title={t('Network exit')}
        icon={<GlobeIcon />}
        description={t('Pick a saved proxy from your Proxy Library or start offline.')}
        control={(
          <OptionSelect
            label={t('Network exit')}
            className="w-72"
            value={proxyId ?? OFFLINE_VALUE}
            options={options}
            onChange={v => onProxyChange(v === OFFLINE_VALUE ? null : v)}
          />
        )}
      />
      <SettingsRow
        title={t('Modules')}
        icon={<ShieldCheckIcon />}
        control={(
          <div className="flex flex-wrap items-center gap-1.5">
            <Badge size="sm" variant="success">{t('Isolated Browser ON')}</Badge>
            <Badge size="sm" variant="success">{t('Device Identity ON')}</Badge>
          </div>
        )}
      />
      <SettingsRow
        title={t('Matched browser settings')}
        icon={<CompassIcon />}
        control={(
          <div className="flex flex-wrap items-center justify-end gap-1.5 text-xs text-muted-foreground">
            <span className="font-sans text-foreground">{matchedOs}</span>
            <span>·</span>
            <span className={transfer.hints.screen ? 'font-mono tabular-nums' : 'font-sans'}>{screenText}</span>
            {transfer.hints.language ? (
              <>
                <span>·</span>
                <span className="font-mono"><VisibleText text={transfer.hints.language} /></span>
              </>
            ) : null}
            {transfer.hints.timezone ? (
              <>
                <span>·</span>
                <span className="font-mono"><VisibleText text={transfer.hints.timezone} /></span>
              </>
            ) : null}
          </div>
        )}
      />
      <SettingsFooter>
        <span className="text-xs text-muted-foreground">
          {t('Creates the profile, starts its machine, and imports the selected cookies once ready.')}
        </span>
        <Button
          size="sm"
          variant="default"
          className="ms-auto"
          disabled={selectedCookieCount === 0 || creating || locked}
          onClick={onCreate}
        >
          {creating ? <Spinner /> : null}
          {t('Create profile & import')}
        </Button>
      </SettingsFooter>
    </SettingsSection>
  )
}
