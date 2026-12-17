/* Another of the person's servers to go through, for a server's
   «Connection» (ADR 0019), the same in «Add server» and on its page. A proxy
   is picked with the app's one proxy picker (`shared/proxy-pick.tsx`). */
import { ServerIcon } from 'lucide-react'

import type { ServerView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'

export function ViaSelect({ servers, value, disabled, onPick }: {
  servers: readonly ServerView[] | null
  value: string
  disabled?: boolean
  onPick: (id: string) => void
}) {
  const choose = servers === null ? t('Loading…') : servers.length ? t('Choose a server') : t('No other servers yet')
  const options: SelectOption<string>[] = [
    ...(value === '' ? [{ value: '', label: choose, disabled: true }] : []),
    ...(servers ?? []).map(s => ({ value: s.id, label: s.name, detail: `${s.user}@${s.host}`, icon: <ServerIcon aria-hidden /> })),
  ]
  return (
    <OptionSelect label={t('Through server')} className="w-56" value={value} options={options}
      disabled={disabled || !servers?.length} onChange={onPick} />
  )
}
