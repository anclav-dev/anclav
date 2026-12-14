/* «Paste a proxy line»: the line goes straight to the core, which reads it, and
   is gone from the field at once (it is never kept); what was read comes back
   through `onRead`. The field answers with a check mark that draws itself, or
   with a shake and the reason under it. */
import { ClipboardPasteIcon } from 'lucide-react'
import { useState } from 'react'

import { api, type ProxyLineParts } from '~/shared/api'
import { t } from '~/shared/i18n'
import { FailureNote } from '~/shared/ui/failure-note'
import { FieldFeedback, useFieldFeedback } from '~/shared/ui/field-feedback'
import { Input } from '~/shared/ui/input'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'

export function ProxyLineRow({ onRead }: { onRead: (found: ProxyLineParts) => void }) {
  const [line, setLine] = useState('')
  const [failure, setFailure] = useState<unknown>(null)
  const feedback = useFieldFeedback()
  const read = (text: string) => {
    setLine('')
    setFailure(null)
    api.parseProxyLine(text).then(found => { onRead(found); feedback.done() }, (e: unknown) => { setFailure(e); feedback.failed() })
  }
  return (
    <SettingsRow title={t('Paste a proxy line')} icon={<ClipboardPasteIcon />}
      description={t('For example: socks5://user:pass@1.2.3.4:1080 or 1.2.3.4:1080:user:pass')}
      status={failure === null ? undefined : <FailureNote error={failure} />}
      control={
        <FieldFeedback state={feedback.state} doneLabel={t('The line is read')} className="w-64">
          <Input type="password" font="mono" aria-label={t('Paste a proxy line')} value={line}
            aria-invalid={failure === null ? undefined : true} autoComplete="off"
            onChange={e => setLine(e.currentTarget.value)}
            onPaste={e => { e.preventDefault(); read(e.clipboardData.getData('text')) }}
            onKeyDown={e => { if (e.key === 'Enter' && line.trim()) read(line) }} />
        </FieldFeedback>
      } />
  )
}
