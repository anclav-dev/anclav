/* Settings → Machines → Power (ADR 0033 Stage 2): laptop battery protection
   for local microVMs only. Remote servers are never affected. */
import { BatteryChargingIcon, BatteryIcon, BatteryLowIcon, TimerIcon } from 'lucide-react'

import type { AppSettings } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'

type Idle = AppSettings['idle']

const BATTERY_STOP_MINUTES = [5, 10, 15, 30]
const LOW_BATTERY_PERCENTS = [15, 20, 30]

function minuteOptions(current: number): SelectOption<string>[] {
  const all = BATTERY_STOP_MINUTES.includes(current)
    ? BATTERY_STOP_MINUTES
    : [...BATTERY_STOP_MINUTES, current].sort((a, b) => a - b)
  return all.map(n => ({ value: String(n), label: tn(n, { one: '{n} minute', other: '{n} minutes' }) }))
}

function lowBatteryOptions(current: number): SelectOption<string>[] {
  const percents = current > 0 && !LOW_BATTERY_PERCENTS.includes(current)
    ? [...LOW_BATTERY_PERCENTS, current].sort((a, b) => a - b)
    : LOW_BATTERY_PERCENTS
  return [
    { value: '0', label: t('Off') },
    ...percents.map(n => ({ value: String(n), label: t('Below {n}%', { n }) })),
  ]
}

export function PowerSettingsSection({ value, onSave }: {
  value: Idle
  onSave: (change: Partial<Idle>) => void
}) {
  const autoStopOn = value.stop
  return (
    <SettingsSection title={t('Power')} icon={<BatteryChargingIcon aria-hidden />}>
      <SettingsRow
        title={t('Shorter idle timeout on battery')}
        icon={<BatteryIcon />}
        description={autoStopOn
          ? t('Uses a shorter idle timeout for local machines when this computer runs on battery.')
          : t('Turn on Stop unused machines above to use a shorter battery timeout.')}
        control={(
          <Switch
            aria-label={t('Shorter idle timeout on battery')}
            checked={value.batteryShorterIdle}
            disabled={!autoStopOn}
            onCheckedChange={v => onSave({ batteryShorterIdle: Boolean(v) })}
          />
        )}
      />
      {autoStopOn && value.batteryShorterIdle ? (
        <SettingsRow
          title={t('Stop on battery after')}
          icon={<TimerIcon />}
          control={(
            <OptionSelect
              label={t('Stop on battery after')}
              className="w-48"
              value={String(value.batteryStopMinutes)}
              options={minuteOptions(value.batteryStopMinutes)}
              onChange={v => onSave({ batteryStopMinutes: Number(v) })}
            />
          )}
        />
      ) : null}
      <SettingsRow
        title={t('Stop local machines on low battery')}
        icon={<BatteryLowIcon />}
        description={t('Stops local machines without Keep awake when unplugged; remote servers are never affected.')}
        control={(
          <OptionSelect
            label={t('Stop local machines on low battery')}
            className="w-48"
            value={String(value.lowBatteryStopPercent)}
            options={lowBatteryOptions(value.lowBatteryStopPercent)}
            onChange={v => onSave({ lowBatteryStopPercent: Number(v) })}
          />
        )}
      />
    </SettingsSection>
  )
}
