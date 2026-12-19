/* API key management inside a harness fold (`HarnessCard`):
   - Single-provider harnesses (Claude Code, Codex, Copilot, Kimi) get one
     inline row with the provider's real brand icon, masked key chip, secure
     Copy button, Change, and Forget (or a clean inline input when unset).
   - Multi-provider harnesses (OpenCode) list configured keys, secret variables,
     and custom endpoints in a crisp bordered list with zero lingering input bar;
     clicking «+ Add key» opens an on-demand Carbon composer with real provider
     brand icons plus a «Custom variable» option.
   - Any unimported local configs detected on this computer appear inline right
     inside `API keys` with 1-click «Add» (hidden completely when none exist). */
import { useState } from 'react'
import { KeyRoundIcon, PlusIcon } from 'lucide-react'

import { api, type DiscoveredHostConfig, type EndpointRow, type ProviderRow } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Input } from '~/shared/ui/input'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { ProviderIcon } from '~/shared/ui/provider-icon'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'

import { ConfiguredKeysList, CopyKeyButton, DetectedHostConfigsStrip } from './provider-keys-rows'
import type { Work } from './providers-work'

const CUSTOM_VAR_OPTION = '__custom_var__'

export function ProviderKeysPanel({
  harnessId, profileId, providers, extraVars = [], extraEndpoints = [], detectedHostConfigs = [], work,
}: {
  harnessId: string
  profileId: string
  providers: ProviderRow[]
  extraVars?: readonly string[]
  extraEndpoints?: readonly EndpointRow[]
  detectedHostConfigs?: readonly DiscoveredHostConfig[]
  work: Work
}) {
  if (
    providers.length === 0
    && extraVars.length === 0
    && extraEndpoints.length === 0
    && detectedHostConfigs.length === 0
  ) {
    return null
  }
  if (providers.length === 1 && extraVars.length === 0 && extraEndpoints.length === 0) {
    const p = providers[0]
    return (
      <SingleProviderKey
        part={`${harnessId}:${p.id}`}
        harnessId={harnessId}
        profileId={profileId}
        p={p}
        detectedHostConfigs={detectedHostConfigs}
        work={work}
      />
    )
  }
  return (
    <MultiProviderKeys
      harnessId={harnessId}
      profileId={profileId}
      providers={providers}
      extraVars={extraVars}
      extraEndpoints={extraEndpoints}
      detectedHostConfigs={detectedHostConfigs}
      work={work}
    />
  )
}

/** Single-provider harness key: saved badge with Copy / Change / Forget,
 *  or one inline password input when unset or replacing. */
function SingleProviderKey({
  part, harnessId, profileId, p, detectedHostConfigs, work,
}: {
  part: string
  harnessId: string
  profileId: string
  p: ProviderRow
  detectedHostConfigs: readonly DiscoveredHostConfig[]
  work: Work
}) {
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
    <SettingsRow title={p.title} icon={<ProviderIcon id={p.id} className="size-4" />} status={work.failed(part)}
      control={showInput ? (
        <>
          <PasswordInput size="sm" font="mono" autoComplete="off" spellCheck={false}
            placeholder={t('Paste API key…')}
            aria-label={t('API key of {provider}', { provider: p.title })}
            showLabel={t('Show the API key')} hideLabel={t('Hide the API key')}
            value={key} className="w-56" onChange={e => setKey(e.currentTarget.value)}
            onKeyDown={e => {
              if (e.key === 'Enter') void save()
              if (e.key === 'Escape' && canCancel) { setEditing(false); setKey('') }
            }} />
          <Button size="xs" variant="outline" disabled={work.busy !== null || !key.trim()} onClick={() => { void save() }}>
            {mine ? <Spinner /> : null}
            {t('Save')}
          </Button>
          {canCancel ? (
            <Button size="xs" variant="ghost-muted" disabled={work.busy !== null}
              onClick={() => { setEditing(false); setKey('') }}>
              {t('Cancel')}
            </Button>
          ) : null}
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
      )}>
      {detectedHostConfigs.length > 0 ? (
        <div className="ps-6 pt-2 pb-2">
          <DetectedHostConfigsStrip
            harnessId={harnessId}
            profileId={profileId}
            items={detectedHostConfigs}
            work={work}
          />
        </div>
      ) : null}
    </SettingsRow>
  )
}

/** Multi-provider harness keys (e.g. OpenCode): clean list of saved keys,
 *  on-demand «+ Add key» composer, and optional inline auto-detected host keys. */
function MultiProviderKeys({
  harnessId, profileId, providers, extraVars, extraEndpoints, detectedHostConfigs, work,
}: {
  harnessId: string
  profileId: string
  providers: ProviderRow[]
  extraVars: readonly string[]
  extraEndpoints: readonly EndpointRow[]
  detectedHostConfigs: readonly DiscoveredHostConfig[]
  work: Work
}) {
  const configured = providers.filter(p => p.hasKey)
  const unconfigured = providers.filter(p => !p.hasKey)
  const extraCount = extraVars.length + extraEndpoints.length
  const totalConfigured = configured.length + extraCount
  const canAdd = providers.length > 0
  const [composerOpen, setComposerOpen] = useState(false)

  const description = totalConfigured === 0
    ? undefined
    : extraCount > 0
      ? tn(totalConfigured, { one: '{n} key', other: '{n} keys' })
      : t('{n} of {total} configured', { n: configured.length, total: providers.length })

  const hasBody = totalConfigured > 0 || composerOpen || detectedHostConfigs.length > 0

  return (
    <SettingsRow
      title={t('API keys')}
      icon={<KeyRoundIcon />}
      description={description}
      control={canAdd && !composerOpen ? (
        <Button size="xs" variant="outline" disabled={work.busy !== null} onClick={() => setComposerOpen(true)}>
          <PlusIcon aria-hidden />
          {t('Add key')}
        </Button>
      ) : undefined}
    >
      {hasBody ? (
        <div className="space-y-2 ps-6 pt-2 pb-2">
          {totalConfigured > 0 ? (
            <ConfiguredKeysList
              harnessId={harnessId}
              profileId={profileId}
              configured={configured}
              extraVars={extraVars}
              extraEndpoints={extraEndpoints}
              work={work}
            />
          ) : null}
          {composerOpen ? (
            <AddKeyComposer
              harnessId={harnessId}
              profileId={profileId}
              unconfigured={unconfigured}
              work={work}
              onClose={() => setComposerOpen(false)}
            />
          ) : null}
          {detectedHostConfigs.length > 0 ? (
            <DetectedHostConfigsStrip
              harnessId={harnessId}
              profileId={profileId}
              items={detectedHostConfigs}
              work={work}
            />
          ) : null}
        </div>
      ) : null}
    </SettingsRow>
  )
}

/** On-demand composer opened by «+ Add key»: provider picker with real brand
 *  icons + «Custom variable» option, matching-height inputs, and Save/Cancel. */
function AddKeyComposer({
  harnessId, profileId, unconfigured, work, onClose,
}: {
  harnessId: string
  profileId: string
  unconfigured: readonly ProviderRow[]
  work: Work
  onClose: () => void
}) {
  const [selected, setSelected] = useState('')
  const [varName, setVarName] = useState('')
  const [key, setKey] = useState('')
  const addPart = `${harnessId}:add-key`
  const adding = work.busy === addPart
  const addFailure = work.failed(addPart)

  const activeId = selected === CUSTOM_VAR_OPTION || unconfigured.some(p => p.id === selected)
    ? selected
    : (unconfigured[0]?.id ?? CUSTOM_VAR_OPTION)
  const isCustom = activeId === CUSTOM_VAR_OPTION
  const activeProvider = isCustom ? undefined : unconfigured.find(p => p.id === activeId)

  const options: SelectOption<string>[] = [
    ...unconfigured.map(p => ({
      value: p.id,
      label: p.title,
      icon: <ProviderIcon id={p.id} className="size-3.5" />,
    })),
    {
      value: CUSTOM_VAR_OPTION,
      label: t('Custom variable'),
      icon: <ProviderIcon id="custom" className="size-3.5" />,
      separatorBefore: unconfigured.length > 0,
    },
  ]

  const canSave = Boolean(key.trim()) && (!isCustom || Boolean(varName.trim()))

  const save = async () => {
    const trimmedKey = key.trim()
    const trimmedVar = varName.trim()
    if (!trimmedKey || work.busy !== null) return
    if (isCustom && !trimmedVar) return
    const ok = isCustom
      ? await work.change(addPart, () => api.setVariable(profileId, trimmedVar, trimmedKey))
      : await work.key(addPart, activeId, trimmedKey)
    if (ok !== false) {
      setKey('')
      setVarName('')
      setSelected('')
      onClose()
    }
  }

  return (
    <div role="group" aria-label={t('Add API key')} className="space-y-2 rounded-md border border-border/60 bg-muted/40 p-2.5">
      <div className="flex flex-wrap items-center gap-2">
        <OptionSelect
          value={activeId}
          options={options}
          label={t('Provider')}
          disabled={work.busy !== null}
          className="w-48"
          onChange={setSelected}
        />
        {isCustom ? (
          <Input
            font="mono"
            spellCheck={false}
            placeholder="MY_PROVIDER_API_KEY"
            aria-label={t('Variable name')}
            value={varName}
            className="min-w-44 flex-1"
            onChange={e => setVarName(e.currentTarget.value.toUpperCase())}
            onKeyDown={e => {
              if (e.key === 'Enter') void save()
              if (e.key === 'Escape') onClose()
            }}
          />
        ) : null}
        <PasswordInput
          font="mono"
          autoComplete="off"
          spellCheck={false}
          placeholder={t('Paste API key…')}
          aria-label={isCustom
            ? t('API key')
            : activeProvider ? t('API key of {provider}', { provider: activeProvider.title }) : t('Add API key')}
          showLabel={t('Show the API key')}
          hideLabel={t('Hide the API key')}
          value={key}
          className="min-w-48 flex-1"
          onChange={e => setKey(e.currentTarget.value)}
          onKeyDown={e => {
            if (e.key === 'Enter') void save()
            if (e.key === 'Escape') onClose()
          }}
        />
        <Button size="sm" variant="ghost-muted" disabled={work.busy !== null} onClick={onClose}>
          {t('Cancel')}
        </Button>
        <Button size="sm" variant="outline" disabled={work.busy !== null || !canSave} onClick={() => { void save() }}>
          {adding ? <Spinner /> : null}
          {t('Save')}
        </Button>
      </div>
      {addFailure ? <div className="text-xs">{addFailure}</div> : null}
    </div>
  )
}
