/* Whether a copy of a profile takes the AI agents' other accounts too (ADR
   0037). For a clone, off by default: the copy keeps each agent's first
   account and its first start removes the others. An export with the disk
   always takes them (they are on the disk): shown on and fixed, with why. */
import { useId } from 'react'

import { t } from '~/shared/i18n'
import { Checkbox } from './checkbox'

export function AccountsCopyCheckbox({ checked, disabled = false, note, onChange }: {
  checked: boolean
  disabled?: boolean
  /** Said in place of what «off» means, such as why it cannot be chosen now. */
  note?: string
  onChange: (checked: boolean) => void
}) {
  const id = useId()
  return (
    <label htmlFor={id} aria-disabled={disabled || undefined}
      className="flex cursor-pointer items-start gap-2.5 aria-disabled:cursor-not-allowed aria-disabled:opacity-64">
      <Checkbox id={id} checked={checked} disabled={disabled} onCheckedChange={v => onChange(v === true)} className="mt-0.5" />
      <span className="flex min-w-0 flex-col gap-0.5">
        <span className="text-sm font-medium text-foreground">{t('Include the AI agents\' other accounts')}</span>
        <span className="text-2xs text-muted-foreground">
          {note ?? t('Off: the copy keeps each agent\'s first account; the others are removed with their history at its first start.')}
        </span>
      </span>
    </label>
  )
}
