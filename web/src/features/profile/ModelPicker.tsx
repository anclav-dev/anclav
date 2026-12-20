/* An endpoint's models (ADR 0016): the chosen ones as chips (the first is its
   default), one typed in by its id, or picked from the list the endpoint
   offers, which the profile's machine fetches through its own network. */
import { useState } from 'react'
import { DownloadIcon, PlusIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Checkbox } from '~/shared/ui/checkbox'
import { Chip } from '~/shared/ui/chip'
import { FailureNote } from '~/shared/ui/failure-note'
import { Input } from '~/shared/ui/input'
import { NearView } from '~/shared/ui/near-view'
import { Spinner } from '~/shared/ui/spinner'

/** A row of the offered list, for `NearView` before it was shown. */
const OFFERED_ROW_PX = 28
/** Rows per `NearView` chunk when an endpoint offers a large catalog. */
const OFFERED_CHUNK_SIZE = 25
/** Catalogs up to this size render directly without observer indirection. */
const DIRECT_RENDER_LIMIT = 200

function chunkStrings(items: readonly string[], size: number): string[][] {
  const pages: string[][] = []
  for (let i = 0; i < items.length; i += size) pages.push(items.slice(i, i + size))
  return pages
}

export function ModelPicker({ models, onChange, fetch, disabled = false }: {
  models: string[]
  onChange: (models: string[]) => void
  fetch: () => Promise<string[]>
  disabled?: boolean
}) {
  const [typed, setTyped] = useState('')
  const [offered, setOffered] = useState<string[] | null>(null)
  const [filter, setFilter] = useState('')
  const [fetching, setFetching] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const [listEl, setListEl] = useState<HTMLDivElement | null>(null)

  const add = (id: string) => {
    const m = id.trim()
    if (m && !models.includes(m)) onChange([...models, m])
  }
  const commitTyped = () => {
    if (!typed.trim()) return
    add(typed)
    setTyped('')
  }
  const toggle = (id: string, on: boolean) => onChange(on ? [...models, id] : models.filter(m => m !== id))
  const load = () => {
    setFetching(true)
    setFailure(null)
    fetch().then(setOffered, setFailure).finally(() => setFetching(false))
  }
  const shown = offered?.filter(m => m.toLowerCase().includes(filter.trim().toLowerCase())) ?? []
  const renderRow = (m: string) => (
    <label key={m} className="flex h-7 cursor-pointer items-center gap-2 rounded-sm px-1.5 font-mono text-xs transition-colors duration-press any-hover:hover:bg-accent/60">
      <Checkbox checked={models.includes(m)} onCheckedChange={on => toggle(m, Boolean(on))} />
      <span className="truncate">{m}</span>
    </label>
  )

  return (
    <div className="flex flex-col gap-2">
      {models.length > 0 ? (
        <div className="flex flex-wrap gap-1.5">
          {models.map(m => (
            <Chip key={m} mono removeLabel={t('Remove {model}', { model: m })} onRemove={() => toggle(m, false)}>{m}</Chip>
          ))}
        </div>
      ) : null}
      <div className="flex items-center gap-1.5">
        <Input font="mono" size="sm" spellCheck={false} placeholder={t('Model id')} aria-label={t('Model id')}
          value={typed} disabled={disabled}
          onChange={e => setTyped(e.currentTarget.value)}
          onKeyDown={e => {
            if (e.key !== 'Enter') return
            e.preventDefault()
            commitTyped()
          }} />
        {typed.trim() ? (
          <Button size="xs" variant="outline" disabled={disabled} onClick={commitTyped}>
            <PlusIcon aria-hidden />
            {t('Add')}
          </Button>
        ) : null}
        <Button size="xs" variant="outline" disabled={disabled || fetching} onClick={load}>
          {fetching ? <Spinner /> : <DownloadIcon aria-hidden />}
          {t('Fetch the list')}
        </Button>
      </div>
      {failure ? <FailureNote error={failure} /> : null}
      {offered ? (
        <div className="flex flex-col gap-1.5 rounded-xl stage-panel p-2">
          <Input size="sm" spellCheck={false} placeholder={t('Filter')} aria-label={t('Filter the models')} value={filter}
            onChange={e => setFilter(e.currentTarget.value)} />
          {shown.length === 0 ? (
            <span className="px-1.5 py-1 text-xs text-muted-foreground">
              {offered.length === 0 ? t('The endpoint offers no models') : t('No model matches')}
            </span>
          ) : (
            <div ref={setListEl} className="max-h-44 overflow-y-auto">
              {shown.length <= DIRECT_RENDER_LIMIT
                ? shown.map(renderRow)
                : chunkStrings(shown, OFFERED_CHUNK_SIZE).map((chunk, i) => (
                  <NearView key={`${filter}:${i}`} root={listEl} estimate={chunk.length * OFFERED_ROW_PX}>
                    {chunk.map(renderRow)}
                  </NearView>
                ))}
            </div>
          )}
        </div>
      ) : null}
    </div>
  )
}
