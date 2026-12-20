/* «Own models» (ADR 0016): a fold row per endpoint with its models, its key
   and removal, and «Add model…», which opens the dialog. */
import { useState } from 'react'
import { BoxesIcon, KeyRoundIcon, ListIcon, PlusIcon, ServerIcon, Trash2Icon } from 'lucide-react'

import { api, type EndpointRow, type HarnessesView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, clampPage, pageCount, slicePage } from '~/shared/lib/pagination'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { FoldRow } from '~/shared/ui/fold-row'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddModelDialog } from './AddModelDialog'
import { endpointSummary, endpointTone, isLocal } from './endpoint-words'
import { ModelPicker } from './ModelPicker'
import type { Work } from './providers-work'

export function EndpointsSection({ profileId, view, blocked, work, onAdded }: {
  profileId: string
  view: HarnessesView
  blocked: readonly string[]
  work: Work
  onAdded: (view: HarnessesView) => void
}) {
  const [adding, setAdding] = useState(false)
  const [prevProfileId, setPrevProfileId] = useState(profileId)
  const [page, setPage] = useState(1)
  const [openName, setOpenName] = useState<string | null>(null)
  if (prevProfileId !== profileId) {
    setPrevProfileId(profileId)
    setPage(1)
    setOpenName(null)
  }
  const sliced = slicePage(view.endpoints, page, INLINE_PAGE_SIZE)
  if (page !== sliced.page) {
    setPage(sliced.page)
  }
  const activeOpen = openName !== null && sliced.items.some(e => e.name === openName) ? openName : null
  if (openName !== null && activeOpen === null) {
    setOpenName(null)
  }
  return (
    <SettingsSection title={t('Own models')} icon={<BoxesIcon aria-hidden />}>
      {view.endpoints.length > 0 ? (
        <>
          <PaginatedBody divided active={sliced.totalPages > 1} isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
            suspendLock={activeOpen !== null} page={sliced.page} resetKey={profileId}>
            {sliced.items.map(e => (
              <Endpoint key={e.name} profileId={profileId} e={e} work={work}
                open={activeOpen === e.name} onOpenChange={open => setOpenName(open ? e.name : null)} />
            ))}
          </PaginatedBody>
          <PaginationBar page={sliced.page} totalPages={sliced.totalPages} from={sliced.from} to={sliced.to}
            total={view.endpoints.length} label={t('Model endpoint pages')}
            onPage={next => { setOpenName(null); setPage(clampPage(next, sliced.totalPages)) }} />
        </>
      ) : null}
      <SettingsRow title={t('Add model…')} icon={<PlusIcon />}
        control={<Button size="xs" variant="outline" onClick={() => setAdding(true)}>{t('Add')}</Button>} />
      <AddModelDialog profileId={profileId} blocked={blocked} open={adding} onClose={() => setAdding(false)}
        onAdded={next => {
          onAdded(next)
          if (next.endpoints.length > view.endpoints.length) {
            setPage(pageCount(next.endpoints.length, INLINE_PAGE_SIZE))
          }
        }} />
    </SettingsSection>
  )
}

function Endpoint({ profileId, e, work, open, onOpenChange }: {
  profileId: string
  e: EndpointRow
  work: Work
  open: boolean
  onOpenChange: (open: boolean) => void
}) {
  const part = (what: string) => `${e.name}:${what}`
  return (
    <FoldRow open={open} onOpenChange={onOpenChange} flushBottom tone={endpointTone(e)}
      title={<VisibleText text={e.name} />} label={e.name}
      icon={<ServerIcon />} summary={endpointSummary(e)}>
      <SettingsGroup variant="fold">
        <SettingsRow title={t('Models')} icon={<ListIcon />} description={<VisibleText text={e.url} />} status={work.failed(part('models'))}>
          <ModelPicker models={e.models} disabled={work.busy !== null}
            onChange={models => work.change(part('models'), () => api.setEndpointModels(profileId, e.name, models))}
            fetch={() => api.fetchModels(profileId, { name: e.name })} />
        </SettingsRow>
        {isLocal(e.kind) && !e.hasKey ? null : <EndpointKey profileId={profileId} e={e} work={work} />}
        <SettingsRow title={t('Remove the endpoint')} icon={<Trash2Icon />} status={work.failed(part('remove'))}
          control={
            <Button size="xs" variant="ghost-destructive" disabled={work.busy !== null}
              onClick={() => work.change(part('remove'), () => api.removeEndpoint(profileId, e.name))}>
              {work.busy === part('remove') ? <Spinner /> : null}
              {t('Remove')}
            </Button>
          } />
      </SettingsGroup>
    </FoldRow>
  )
}

/** Its key: kept (masked, «Forget») or a field to give one. */
function EndpointKey({ profileId, e, work }: { profileId: string; e: EndpointRow; work: Work }) {
  const [key, setKey] = useState('')
  const part = `${e.name}:key`
  const set = (value: string | null) => work.change(part, () => api.setEndpointKey(profileId, e.name, value))
  const save = async () => {
    const trimmed = key.trim()
    if (!trimmed || work.busy !== null) return
    const ok = await set(trimmed)
    if (ok !== false) setKey('')
  }
  return (
    <SettingsRow title={t('API key')} icon={<KeyRoundIcon />} status={work.failed(part)}
      control={e.hasKey ? (
        <>
          <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
          <Button size="xs" variant="outline" disabled={work.busy !== null} onClick={() => { void set(null) }}>
            {work.busy === part ? <Spinner /> : null}
            {t('Forget')}
          </Button>
        </>
      ) : (
        <>
          <PasswordInput font="mono" autoComplete="off" spellCheck={false}
            placeholder={t('Paste API key…')}
            aria-label={t('API key of {provider}', { provider: e.name })}
            showLabel={t('Show the API key')} hideLabel={t('Hide the API key')}
            value={key} className="w-56" onChange={ev => setKey(ev.currentTarget.value)}
            onKeyDown={ev => { if (ev.key === 'Enter') void save() }} />
          <Button size="sm" variant="outline" disabled={work.busy !== null || !key.trim()}
            onClick={() => { void save() }}>
            {work.busy === part ? <Spinner /> : null}
            {t('Save')}
          </Button>
        </>
      )} />
  )
}
