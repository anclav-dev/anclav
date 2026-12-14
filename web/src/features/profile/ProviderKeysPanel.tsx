/* API key management inside a harness fold (`HarnessCard`): single-provider
   harnesses (Claude Code, Codex, Copilot, Kimi) get one inline key row with
   in-place «Change» and «Forget»; multi-provider harnesses (OpenCode) list
   only configured keys and collapse all unconfigured providers into one
   compact «Add API key» picker + password field. */
import { useState } from 'react'
import { KeyRoundIcon } from 'lucide-react'

import type { ProviderRow } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { OptionSelect } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'

import type { Work } from './providers-work'

export function ProviderKeysPanel({ harnessId, providers, work }: {
  harnessId: string
  providers: ProviderRow[]
  work: Work
}) {
  if (providers.length === 0) return null
  if (providers.length === 1) {
    const p = providers[0]
    return <SingleProviderKey part={`${harnessId}:${p.id}`} p={p} work={work} />
  }
  return <MultiProviderKeys harnessId={harnessId} providers={providers} work={work} />
}

/** Single-provider harness key: saved badge with in-place «Change» / «Forget»,
 *  or one inline password input when unset or replacing. */
function SingleProviderKey({ part, p, work }: { part: string; p: ProviderRow; work: Work }) {
  const [key, setKey] = useState('')
  const [editing, setEditing] = useState(false)
  if (editing && !p.hasKey) setEditing(false)
  const mine = work.busy === part
  const showInput = !p.hasKey || editing
  const canCancel = editing && p.hasKey

  const save = async () => {
    const trimmed = key.trim()
    if (!trimmed || work.busy !== null) return
    const ok = await work.key(part, p.id, trimmed)
    if (ok !== false) {
      setKey('')
      setEditing(false)
    }
  }

  return (
    <SettingsRow title={p.title} icon={<KeyRoundIcon />} status={work.failed(part)}
      control={showInput ? (
        <>
          <PasswordInput font="mono" autoComplete="off" spellCheck={false}
            placeholder={t('Paste API key…')}
            aria-label={t('API key of {provider}', { provider: p.title })}
            showLabel={t('Show the API key')} hideLabel={t('Hide the API key')}
            value={key} className="w-56" onChange={e => setKey(e.currentTarget.value)}
            onKeyDown={e => { if (e.key === 'Enter') void save() }} />
          <Button size="sm" variant="outline" disabled={work.busy !== null || !key.trim()} onClick={() => { void save() }}>
            {mine ? <Spinner /> : null}
            {t('Save')}
          </Button>
          {canCancel ? (
            <Button size="sm" variant="ghost-muted" disabled={work.busy !== null}
              onClick={() => { setEditing(false); setKey('') }}>
              {t('Cancel')}
            </Button>
          ) : null}
        </>
      ) : (
        <>
          <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
          <Button size="xs" variant="ghost-muted" disabled={work.busy !== null} onClick={() => setEditing(true)}>
            {t('Change')}
          </Button>
          <Button size="xs" variant="outline" disabled={work.busy !== null}
            onClick={() => { void work.key(part, p.id, null) }}>
            {mine ? <Spinner /> : null}
            {t('Forget')}
          </Button>
        </>
      )} />
  )
}

/** Multi-provider harness keys (e.g. OpenCode): compact list of configured
 *  keys plus a single inline provider picker for any unconfigured ones. */
function MultiProviderKeys({ harnessId, providers, work }: {
  harnessId: string
  providers: ProviderRow[]
  work: Work
}) {
  const configured = providers.filter(p => p.hasKey)
  const unconfigured = providers.filter(p => !p.hasKey)
  const [selected, setSelected] = useState('')
  const [key, setKey] = useState('')
  const activeId = unconfigured.some(p => p.id === selected) ? selected : (unconfigured[0]?.id ?? '')
  const activeProvider = unconfigured.find(p => p.id === activeId)
  const addPart = `${harnessId}:add-key`
  const adding = work.busy === addPart
  const addFailure = work.failed(addPart)

  const save = async () => {
    const trimmed = key.trim()
    if (!trimmed || !activeId || work.busy !== null) return
    const ok = await work.key(addPart, activeId, trimmed)
    if (ok !== false) {
      setKey('')
      setSelected('')
    }
  }

  return (
    <SettingsRow title={t('API keys')} icon={<KeyRoundIcon />}
      description={configured.length > 0
        ? t('{n} of {total} configured', { n: configured.length, total: providers.length })
        : undefined}>
      <div className="space-y-2 ps-6 pt-2 pb-2">
        {configured.length > 0 ? (
          <div className="divide-y divide-border/60">
            {configured.map(p => {
              const part = `${harnessId}:${p.id}`
              const failed = work.failed(part)
              return (
                <div key={p.id} className="py-1.5 first:pt-0 last:pb-0">
                  <div className="flex items-center justify-between gap-3">
                    <div className="flex min-w-0 items-center gap-2">
                      <KeyRoundIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />
                      <span className="truncate text-sm font-medium text-foreground">{p.title}</span>
                    </div>
                    <div className="flex shrink-0 items-center gap-2">
                      <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
                      <Button size="xs" variant="outline" disabled={work.busy !== null}
                        onClick={() => { void work.key(part, p.id, null) }}>
                        {work.busy === part ? <Spinner /> : null}
                        {t('Forget')}
                      </Button>
                    </div>
                  </div>
                  {failed ? <div className="pt-1 text-xs">{failed}</div> : null}
                </div>
              )
            })}
          </div>
        ) : null}
        {unconfigured.length > 0 ? (
          <div className={configured.length > 0 ? 'border-t border-border/60 pt-2' : undefined}>
            <div role="group" className="flex flex-wrap items-center gap-2" aria-label={t('Add API key')}>
              <OptionSelect
                value={activeId}
                options={unconfigured.map(p => ({ value: p.id, label: p.title }))}
                label={t('Provider')}
                disabled={work.busy !== null}
                className="w-44"
                onChange={setSelected}
              />
              <PasswordInput
                font="mono"
                autoComplete="off"
                spellCheck={false}
                placeholder={t('Paste API key…')}
                aria-label={activeProvider ? t('API key of {provider}', { provider: activeProvider.title }) : t('Add API key')}
                showLabel={t('Show the API key')}
                hideLabel={t('Hide the API key')}
                value={key}
                className="min-w-48 flex-1"
                onChange={e => setKey(e.currentTarget.value)}
                onKeyDown={e => { if (e.key === 'Enter') void save() }}
              />
              <Button size="sm" variant="outline" disabled={work.busy !== null || !key.trim() || !activeId}
                onClick={() => { void save() }}>
                {adding ? <Spinner /> : null}
                {t('Save')}
              </Button>
            </div>
            {addFailure ? <div className="pt-1.5 text-xs">{addFailure}</div> : null}
          </div>
        ) : null}
      </div>
    </SettingsRow>
  )
}
