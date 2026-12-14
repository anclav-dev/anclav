/* One colour role row (Background, Sidebar & panels, Foreground, Accent) in
   Settings → Appearance: title, description, optional status (e.g. contrast
   readout), inline reset button when customized, and the interactive
   `ColorPicker` popover. */
import type { ReactNode } from 'react'

import { ROLE_DEFAULTS, ROLE_SWATCHES, type ColorRole } from '~/shared/color-math'
import { t } from '~/shared/i18n'
import { ColorPicker } from '~/shared/ui/color-picker'
import { SettingResetButton, SettingsRow } from '~/shared/ui/settings/settings-layout'

export function ColorPickerRow({
  role, title, description, icon, status, value, defaultHex = ROLE_DEFAULTS[role], onChange,
}: {
  role: ColorRole
  title: string
  description?: string
  icon: ReactNode
  status?: ReactNode
  value: string
  defaultHex?: string
  onChange: (next: string) => void
}) {
  const isCustom = value !== '' && value !== defaultHex
  return (
    <SettingsRow
      title={title}
      icon={icon}
      description={description}
      status={status}
      resetAction={isCustom ? (
        <SettingResetButton
          ariaLabel={t('Reset {label} colour to default', { label: title })}
          onClick={() => onChange('')}
        />
      ) : undefined}
      control={
        <ColorPicker
          value={value}
          defaultHex={defaultHex}
          label={title}
          swatches={ROLE_SWATCHES[role]}
          onChange={onChange}
        />
      }
    />
  )
}
