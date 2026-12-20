/* Row subcomponents for `ProviderKeysPanel`: secure clipboard copy button,
   configured keys list (built-in providers, secret variables, and custom
   endpoints with inline Change/Forget), and sleek 1-click inline suggestions
   for unimported local host configs. */
import { useEffect, useRef, useState } from 'react'
import { CopyIcon, PlusIcon, ServerIcon } from 'lucide-react'

import {
  api, type DiscoveredHostConfig, type EndpointRow, type ProviderRow, type ProviderSecretTarget,
} from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button, IconButton } from '~/shared/ui/button'
import { showError } from '~/shared/ui/error-toast'
import { PasswordInput } from '~/shared/ui/password-input'
import { ProviderIcon, providerDisplayForVar, providerIconIdForHint } from '~/shared/ui/provider-icon'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

import type { Work } from './providers-work'

/** Copies a saved key straight from Rust's Secret Store onto the OS clipboard
 *  (ephemeral + concealed, auto-clears in 30s) without exposing it to the UI. */
export function CopyKeyButton({
  profileId, target, label, disabled,
}: {
  profileId: string
  target: ProviderSecretTarget
  label: string
  disabled?: boolean
}) {
  const [copying, setCopying] = useState(false)
  const mountedRef = useRef(true)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  const copy = () => {
    if (copying || disabled) return
    setCopying(true)
    api.copyProviderSecret(profileId, target)
      .then(() => {
        showToast(t('Copied key · clears in 30s'), 'success')
      }, showError)
      .finally(() => {
        if (mountedRef.current) setCopying(false)
      })
  }

  return (
    <IconButton
      size="icon-xs"
      label={label}
      hint={t('Copy the saved API key; the clipboard clears itself in 30 seconds')}
      disabled={disabled || copying}
      onClick={copy}
    >
      {copying ? <Spinner /> : <CopyIcon aria-hidden />}
    </IconButton>
  )
}

/** Configured rows inside a multi-provider harness: built-in providers,
 *  imported/custom credential variables, and custom endpoints. */
export function ConfiguredKeysList({
  harnessId, profileId, configured, extraVars, extraEndpoints, work,
}: {
  harnessId: string
  profileId: string
  configured: readonly ProviderRow[]
  extraVars: readonly string[]
  extraEndpoints: readonly EndpointRow[]
  work: Work
}) {
  return (
    <div className="divide-y divide-border/60 rounded-md border border-border/60 bg-muted/40">
      {configured.map(p => (
        <ConfiguredProviderRow key={p.id} harnessId={harnessId} profileId={profileId} p={p} work={work} />
      ))}
      {extraVars.map(varName => (
        <ConfiguredVarRow key={`var:${varName}`} profileId={profileId} varName={varName} work={work} />
      ))}
      {extraEndpoints.map(ep => (
        <ConfiguredEndpointRow key={`ep:${ep.name}`} profileId={profileId} ep={ep} busy={work.busy !== null} />
      ))}
    </div>
  )
}

function ConfiguredProviderRow({
  harnessId, profileId, p, work,
}: {
  harnessId: string
  profileId: string
  p: ProviderRow
  work: Work
}) {
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState('')
  const part = `${harnessId}:${p.id}`
  const mine = work.busy === part
  const failed = work.failed(part)

  const save = async () => {
    const trimmed = draft.trim()
    if (!trimmed || work.busy !== null) return
    const ok = await work.key(part, p.id, trimmed)
    if (ok !== false) {
      setDraft('')
      setEditing(false)
    }
  }

  return (
    <div className="px-3 py-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <ProviderIcon id={p.id} className="size-4" />
          <span className="truncate text-sm font-medium text-foreground">{p.title}</span>
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {editing ? (
            <>
              <PasswordInput
                size="sm"
                font="mono"
                autoComplete="off"
                spellCheck={false}
                placeholder={t('Paste API key…')}
                aria-label={t('API key of {provider}', { provider: p.title })}
                showLabel={t('Show the API key')}
                hideLabel={t('Hide the API key')}
                value={draft}
                className="w-48"
                onChange={e => setDraft(e.currentTarget.value)}
                onKeyDown={e => {
                  if (e.key === 'Enter') void save()
                  if (e.key === 'Escape') { setEditing(false); setDraft('') }
                }}
              />
              <Button size="xs" variant="outline" disabled={work.busy !== null || !draft.trim()}
                onClick={() => { void save() }}>
                {mine ? <Spinner /> : null}
                {t('Save')}
              </Button>
              <Button size="xs" variant="ghost-muted" disabled={work.busy !== null}
                onClick={() => { setEditing(false); setDraft('') }}>
                {t('Cancel')}
              </Button>
            </>
          ) : (
            <>
              <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
              <CopyKeyButton
                profileId={profileId}
                target={{ kind: 'provider', provider: p.id }}
                label={t('Copy API key of {provider}', { provider: p.title })}
                disabled={work.busy !== null}
              />
              <Button size="xs" variant="ghost-muted" disabled={work.busy !== null} onClick={() => setEditing(true)}>
                {t('Change')}
              </Button>
              <Button size="xs" variant="outline" disabled={work.busy !== null}
                onClick={() => { void work.key(part, p.id, null) }}>
                {mine ? <Spinner /> : null}
                {t('Forget')}
              </Button>
            </>
          )}
        </div>
      </div>
      {failed ? <div className="pt-1 text-xs">{failed}</div> : null}
    </div>
  )
}

function ConfiguredVarRow({
  profileId, varName, work,
}: {
  profileId: string
  varName: string
  work: Work
}) {
  const [editing, setEditing] = useState(false)
  const [draft, setDraft] = useState('')
  const part = `var:${varName}`
  const mine = work.busy === part
  const failed = work.failed(part)
  const display = providerDisplayForVar(varName)
  const hasHumanTitle = display.title !== varName

  const save = async () => {
    const trimmed = draft.trim()
    if (!trimmed || work.busy !== null) return
    const ok = await work.change(part, () => api.setVariable(profileId, varName, trimmed))
    if (ok !== false) {
      setDraft('')
      setEditing(false)
    }
  }

  return (
    <div className="px-3 py-2">
      <div className="flex flex-wrap items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <ProviderIcon id={display.iconId} className="size-4" />
          {hasHumanTitle ? (
            <>
              <span className="truncate text-sm font-medium text-foreground">{display.title}</span>
              <span className="truncate font-mono text-xs text-muted-foreground">
                <VisibleText text={varName} />
              </span>
            </>
          ) : (
            <span className="truncate font-mono text-sm font-medium text-foreground">
              <VisibleText text={varName} />
            </span>
          )}
        </div>
        <div className="flex shrink-0 items-center gap-1.5">
          {editing ? (
            <>
              <PasswordInput
                size="sm"
                font="mono"
                autoComplete="off"
                spellCheck={false}
                placeholder={t('Paste API key…')}
                aria-label={t('API key of {provider}', { provider: display.title })}
                showLabel={t('Show the API key')}
                hideLabel={t('Hide the API key')}
                value={draft}
                className="w-48"
                onChange={e => setDraft(e.currentTarget.value)}
                onKeyDown={e => {
                  if (e.key === 'Enter') void save()
                  if (e.key === 'Escape') { setEditing(false); setDraft('') }
                }}
              />
              <Button size="xs" variant="outline" disabled={work.busy !== null || !draft.trim()}
                onClick={() => { void save() }}>
                {mine ? <Spinner /> : null}
                {t('Save')}
              </Button>
              <Button size="xs" variant="ghost-muted" disabled={work.busy !== null}
                onClick={() => { setEditing(false); setDraft('') }}>
                {t('Cancel')}
              </Button>
            </>
          ) : (
            <>
              <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
              <CopyKeyButton
                profileId={profileId}
                target={{ kind: 'variable', name: varName }}
                label={t('Copy API key of {provider}', { provider: display.title })}
                disabled={work.busy !== null}
              />
              <Button size="xs" variant="ghost-muted" disabled={work.busy !== null} onClick={() => setEditing(true)}>
                {t('Change')}
              </Button>
              <Button size="xs" variant="outline" disabled={work.busy !== null}
                onClick={() => { void work.change(part, () => api.setVariable(profileId, varName, null)) }}>
                {mine ? <Spinner /> : null}
                {t('Forget')}
              </Button>
            </>
          )}
        </div>
      </div>
      {failed ? <div className="pt-1 text-xs">{failed}</div> : null}
    </div>
  )
}

function ConfiguredEndpointRow({
  profileId, ep, busy,
}: {
  profileId: string
  ep: EndpointRow
  busy: boolean
}) {
  const iconId = providerIconIdForHint({ name: ep.name, url: ep.url })
  return (
    <div className="px-3 py-2">
      <div className="flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          {iconId !== 'custom'
            ? <ProviderIcon id={iconId} className="size-4" />
            : <ServerIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />}
          <span className="truncate text-sm font-medium text-foreground">
            <VisibleText text={ep.name} />
          </span>
          {ep.models.length > 0 ? (
            <span className="shrink-0 text-xs text-muted-foreground tabular-nums">
              {tn(ep.models.length, { one: '{n} model', other: '{n} models' })}
            </span>
          ) : null}
        </div>
        {ep.hasKey ? (
          <div className="flex shrink-0 items-center gap-1.5">
            <Badge variant="secondary" aria-hidden className="font-mono">••••••••</Badge>
            <CopyKeyButton
              profileId={profileId}
              target={{ kind: 'endpoint', name: ep.name }}
              label={t('Copy API key of {provider}', { provider: ep.name })}
              disabled={busy}
            />
          </div>
        ) : null}
      </div>
    </div>
  )
}

/** Sleek 1-click inline suggestions for unimported keys/endpoints detected on this computer. */
export function DetectedHostConfigsStrip({
  harnessId, profileId, items, work,
}: {
  harnessId: string
  profileId: string
  items: readonly DiscoveredHostConfig[]
  work: Work
}) {
  if (items.length === 0) return null
  return (
    <div className="divide-y divide-border/60 rounded-md border border-border/60">
      {items.map(item => {
        const part = `${harnessId}:host:${item.id}`
        const adding = work.busy === part
        const failed = work.failed(part)
        const iconId = providerIconIdForHint({
          id: item.id, label: item.label, url: item.baseUrl, hints: item.hints,
        })
        const add = () => {
          void work.change(part, async () => {
            const res = await api.importHostProviderConfigs(profileId, [item.id])
            if (res.imported > 0) {
              showToast(t('Added {name}', { name: item.label }), 'success')
            }
            return res.view
          })
        }
        return (
          <div key={item.id} className="px-3 py-2">
            <div className="flex items-center justify-between gap-3">
              <div className="flex min-w-0 items-center gap-1.5 text-xs">
                <ProviderIcon id={iconId} className="size-4" />
                <span className="shrink-0 text-muted-foreground">{t('Found on this computer:')}</span>
                <span className="truncate font-medium text-foreground">
                  <VisibleText text={item.label} />
                </span>
                {item.destination === 'own-model' ? (
                  <Badge variant="quiet">{t('Own model')}</Badge>
                ) : null}
              </div>
              <Button size="xs" variant="outline" disabled={work.busy !== null} onClick={add}>
                {adding ? <Spinner /> : <PlusIcon aria-hidden />}
                {t('Add')}
              </Button>
            </div>
            {failed ? <div className="pt-1 text-xs">{failed}</div> : null}
          </div>
        )
      })}
    </div>
  )
}
