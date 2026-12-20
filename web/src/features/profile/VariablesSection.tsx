/* «Variables» (ADR 0016): the person's own secret variables of the machine's
   sessions, kept in the Keychain; any tool reads its key from one. A row per
   name with «Forget», and a row to add one. */
import { useState } from 'react'
import { PlusIcon, VariableIcon } from 'lucide-react'

import { api, type HarnessesView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, clampPage, slicePage } from '~/shared/lib/pagination'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import type { Work } from './providers-work'

const GATEWAY_VAR_HINTS: readonly { label: string; name: string; sample: string }[] = [
  { label: 'Claude Bedrock', name: 'CLAUDE_CODE_USE_BEDROCK', sample: '1' },
  { label: 'Claude Vertex', name: 'CLAUDE_CODE_USE_VERTEX', sample: '1' },
  { label: 'Kimi URL', name: 'KIMI_CODE_BASE_URL', sample: '' },
  { label: 'Gemini URL', name: 'GOOGLE_GEMINI_BASE_URL', sample: '' },
]

export function VariablesSection({ profileId, view, work }: { profileId: string; view: HarnessesView; work: Work }) {
  const [name, setName] = useState('')
  const [value, setValue] = useState('')
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [page, setPage] = useState(1)
  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setPage(1)
  }
  const sliced = slicePage(view.variables, page, INLINE_PAGE_SIZE)
  if (page !== sliced.page) {
    setPage(sliced.page)
  }
  const set = (n: string, v: string | null, part = `var:${n}`) => work.change(part, () => api.setVariable(profileId, n, v))
  // The typed value is cleared only once it is kept: a failed save leaves it
  // in the field to try again.
  const add = async () => {
    if (!name.trim() || !value.trim() || work.busy !== null) return
    const [savedName, savedValue] = [name, value]
    const ok = await set(name.trim(), value.trim(), 'var:new')
    if (ok === false) return
    setName(curr => (curr === savedName ? '' : curr))
    setValue(curr => (curr === savedValue ? '' : curr))
  }
  return (
    <SettingsSection title={t('Variables')} icon={<VariableIcon aria-hidden />}>
      {view.variables.length > 0 ? (
        <>
          <PaginatedBody divided active={sliced.totalPages > 1} isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
            page={sliced.page} resetKey={profileId}>
            {sliced.items.map(n => (
              <SettingsRow key={n} title={<span className="font-mono"><VisibleText text={n} /></span>} status={work.failed(`var:${n}`)}
                control={
                  <>
                    <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
                    <Button size="xs" variant="outline" disabled={work.busy !== null} onClick={() => set(n, null)}>
                      {work.busy === `var:${n}` ? <Spinner /> : null}
                      {t('Forget')}
                    </Button>
                  </>
                } />
            ))}
          </PaginatedBody>
          <PaginationBar page={sliced.page} totalPages={sliced.totalPages} from={sliced.from} to={sliced.to}
            total={view.variables.length} label={t('Variable pages')}
            onPage={next => setPage(clampPage(next, sliced.totalPages))} />
        </>
      ) : null}
      <SettingsRow title={t('New variable')} icon={<PlusIcon />} status={work.failed('var:new')}
        description={
          <span className="flex flex-wrap items-center gap-1 pt-1">
            {GATEWAY_VAR_HINTS.map(h => (
              <Button key={h.name} size="micro" variant="outline" disabled={work.busy !== null}
                onClick={() => { setName(h.name); if (h.sample) setValue(h.sample) }}>
                {h.label}
              </Button>
            ))}
          </span>
        }
        control={
          <>
            <Input font="mono" size="sm" spellCheck={false} className="w-40" placeholder="HF_TOKEN" aria-label={t('Variable name')}
              value={name} onChange={e => setName(e.currentTarget.value.toUpperCase())} />
            <PasswordInput font="mono" size="sm" spellCheck={false} className="w-44" autoComplete="off" aria-label={t('Value')}
              showLabel={t('Show the value')} hideLabel={t('Hide the value')}
              value={value} onChange={e => setValue(e.currentTarget.value)}
              onKeyDown={e => { if (e.key === 'Enter') void add() }} />
            <Button size="xs" variant="outline" disabled={work.busy !== null || !name.trim() || !value.trim()} onClick={() => void add()}>
              {t('Save')}
            </Button>
          </>
        } />
    </SettingsSection>
  )
}
