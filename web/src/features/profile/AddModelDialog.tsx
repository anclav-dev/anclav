/* Adding one of the person's own model endpoints (ADR 0016): where it is and
   what API it speaks, its name, URL, key and models. The model list is fetched
   by the profile's machine, through its own network, with the key typed here. */
import { useEffect, useRef, useState } from 'react'

import { api, type EndpointDraft, type EndpointKind, type HarnessesView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { FailureNote } from '~/shared/ui/failure-note'
import { Input } from '~/shared/ui/input'
import { OptionSelect } from '~/shared/ui/option-select'
import { PasswordInput } from '~/shared/ui/password-input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { Textarea } from '~/shared/ui/textarea'

import {
  KINDS, MODEL_PRESETS, blockedHost, isLocal, kindTitle, kindUrl, matchingPreset, parseHeadersInput,
  urlPlaceholder, type ModelPreset,
} from './endpoint-words'
import { ModelPicker } from './ModelPicker'

function useAddModelForm({ profileId, open, onClose, onAdded }: {
  profileId: string
  open: boolean
  onClose: () => void
  onAdded: (view: HarnessesView) => void
}) {
  const [kind, setKind] = useState<EndpointKind>('openai-compatible')
  const [name, setName] = useState('')
  const [url, setUrl] = useState('')
  const [key, setKey] = useState('')
  const [headersRaw, setHeadersRaw] = useState('')
  const [models, setModels] = useState<string[]>([])
  const [pickerKey, setPickerKey] = useState(0)
  const [formKey, setFormKey] = useState(0)
  const [adding, setAdding] = useState(false)
  const [failure, setFailure] = useState<unknown>(null)
  const mountedRef = useRef(true)
  const sessionSeqRef = useRef(0)

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      sessionSeqRef.current += 1
    }
  }, [])

  useEffect(() => { sessionSeqRef.current += 1 }, [open, profileId])

  const reset = () => {
    setKind('openai-compatible')
    setName('')
    setUrl('')
    setKey('')
    setHeadersRaw('')
    setModels([])
    setFailure(null)
    setAdding(false)
    setPickerKey(k => k + 1)
    setFormKey(k => k + 1)
  }

  const [wasOpen, setWasOpen] = useState(open)
  if (open !== wasOpen) {
    setWasOpen(open)
    if (!open) reset()
  }

  const draft = (): EndpointDraft => {
    const headers = parseHeadersInput(headersRaw)
    return {
      name: name.trim(),
      kind,
      url: url.trim(),
      models,
      key: key.trim() || null,
      ...(headers.length > 0 ? { headers } : {}),
    }
  }
  const activePreset = matchingPreset(kind, name, url)
  const choose = (next: EndpointKind) => {
    if (url === '' || url === kindUrl(kind) || activePreset !== null) setUrl(kindUrl(next))
    setKind(next)
    setPickerKey(k => k + 1)
  }
  const applyPreset = (preset: ModelPreset) => {
    setKind(preset.kind)
    setName(preset.name)
    setUrl(preset.url)
    setFailure(null)
    setPickerKey(k => k + 1)
  }
  const add = () => {
    if (adding) return
    const seq = sessionSeqRef.current
    const isCurrent = () => mountedRef.current && sessionSeqRef.current === seq
    setAdding(true)
    setFailure(null)
    api.addEndpoint(profileId, draft()).then(view => {
      if (!isCurrent()) return
      onAdded(view)
      reset()
      onClose()
    }, err => {
      if (isCurrent()) setFailure(err)
    }).finally(() => {
      if (isCurrent()) setAdding(false)
    })
  }

  return {
    kind, name, setName, url, setUrl, key, setKey, headersRaw, setHeadersRaw,
    models, setModels, pickerKey, formKey, adding, failure,
    draft, activePreset, choose, applyPreset, add,
  }
}

export function AddModelDialog({ profileId, blocked, open, onClose, onAdded }: {
  profileId: string
  /** The person's own refused hosts: a URL on one of them is told at once. */
  blocked: readonly string[]
  open: boolean
  onClose: () => void
  onAdded: (view: HarnessesView) => void
}) {
  const f = useAddModelForm({ profileId, open, onClose, onAdded })
  const options = KINDS.map(k => ({ value: k, label: kindTitle(k) }))
  const refused = blockedHost(f.url, blocked)

  return (
    <Dialog open={open} onOpenChange={o => { if (!o && !f.adding) onClose() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-lg">
        <DialogHeader>
          <DialogTitle>{t('Add model')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <PresetBar active={f.activePreset} onPick={f.applyPreset} />
          <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
            <SettingsField label={t('Where')}>
              <OptionSelect value={f.kind} options={options} onChange={f.choose} label={t('Where the model is')} />
            </SettingsField>
            <SettingsField label={t('Name')}>
              <Input font="mono" autoFocus spellCheck={false} placeholder="deepseek" value={f.name}
                onChange={e => f.setName(e.currentTarget.value)} />
            </SettingsField>
          </div>
          <SettingsField label={t('URL')}
            hint={refused ? (
              <span className="text-warning-foreground">
                {t('{host} is blocked for this profile: nothing will reach it.', { host: refused })}
              </span>
            ) : isLocal(f.kind) ? t('Only this address and port open for the profile.') : undefined}>
            <Input font="mono" spellCheck={false} placeholder={urlPlaceholder(f.kind)} value={f.url}
              onChange={e => f.setUrl(e.currentTarget.value)} />
          </SettingsField>
          <SettingsField label={t('API key')}>
            <PasswordInput key={f.formKey} font="mono" autoComplete="off" spellCheck={false} value={f.key}
              placeholder={isLocal(f.kind) ? t('Not needed') : undefined}
              showLabel={t('Show the API key')} hideLabel={t('Hide the API key')}
              onChange={e => f.setKey(e.currentTarget.value)} />
          </SettingsField>
          <SettingsField label={t('Custom headers')} hint={t('Optional, one Header-Name: value per line.')}>
            <Textarea size="sm" spellCheck={false} rows={2} value={f.headersRaw}
              placeholder="X-Gateway-Tenant: team-alpha" className="font-mono"
              onChange={e => f.setHeadersRaw(e.currentTarget.value)} />
          </SettingsField>
          <div className="flex flex-col gap-1.5">
            <span className="text-xs font-medium text-foreground">{t('Models')}</span>
            <ModelPicker key={f.pickerKey} models={f.models} onChange={f.setModels}
              disabled={f.adding || !f.name.trim() || !f.url.trim()}
              fetch={() => api.fetchModels(profileId, f.draft())} />
          </div>
          {f.failure ? <FailureNote error={f.failure} /> : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={f.adding} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={f.adding || !f.name.trim() || !f.url.trim()} onClick={f.add}>
            {f.adding ? <Spinner /> : null}
            {t('Add')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function PresetBar({ active, onPick }: { active: string | null; onPick: (preset: ModelPreset) => void }) {
  return (
    <div className="flex flex-col gap-1.5">
      <span className="text-xs font-medium text-muted-foreground">{t('Quick setup')}</span>
      <div className="flex flex-wrap gap-1.5">
        {MODEL_PRESETS.map(p => {
          const picked = active === p.id
          return (
            <Button key={p.id} size="xs" variant="outline" aria-pressed={picked}
              data-pressed={picked ? '' : undefined} onClick={() => onPick(p)}>
              {p.label}
            </Button>
          )
        })}
      </div>
    </div>
  )
}
