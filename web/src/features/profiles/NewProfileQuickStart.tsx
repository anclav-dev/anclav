/* Flagship 3-preset selector (`QuickStartBar`) + compact header overflow menu
   (`NewProfileTemplatesMenu`) for «New profile»: `AI Agent` (default),
   `Private Browser`, and `Clean Linux` as crisp hairline `ChoiceCard` items,
   while saved templates, «From profile…», and «Save template» live quietly in
   the dialog header menu so brand-new users never see an empty template bar. */
import { useState, type ReactNode } from 'react'
import {
  BookmarkIcon, BookmarkPlusIcon, BotIcon, CheckIcon, CompassIcon, CopyIcon, TerminalIcon, Trash2Icon,
} from 'lucide-react'

import type { ProfileSummary, ProfileTemplateView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import { ChoiceCard } from '~/shared/ui/choice-card'
import { Input } from '~/shared/ui/input'
import {
  Menu, MenuGroup, MenuGroupLabel, MenuItem, MenuPopup, MenuSeparator,
  MenuSub, MenuSubPopup, MenuSubTrigger, MenuTrigger,
} from '~/shared/ui/menu'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { QUICK_PRESETS, type QuickPresetId } from './new-profile-model'
import type { NewProfileImageState } from './use-new-profile'

function browserUnavailableCopy(imageState: NewProfileImageState | null): string {
  if (imageState === 'missing') return t('Install a VM runtime first')
  if (imageState === 'outdated') return t('Update the VM runtime first')
  return t('The VM runtime has no Browser component')
}

function presetMeta(id: QuickPresetId, imageState: NewProfileImageState | null, browserUnavailable: boolean): {
  icon: ReactNode
  title: string
  description: string
} {
  if (id === 'ai-agent') {
    return {
      icon: <BotIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />,
      title: t('AI Agent'),
      description: t('AI Agents + browser for OAuth login'),
    }
  }
  if (id === 'private-browser') {
    return {
      icon: <CompassIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />,
      title: t('Private Browser'),
      description: browserUnavailable
        ? browserUnavailableCopy(imageState)
        : t('Isolated Browser, Device Identity, Vault'),
    }
  }
  return {
    icon: <TerminalIcon aria-hidden className="size-3.5 shrink-0 text-muted-foreground" />,
    title: t('Clean Linux'),
    description: t('Bare Debian 13 VM without agents or browser'),
  }
}

function SaveTemplateForm({
  onSave,
  onCancel,
}: {
  onSave: (name: string) => Promise<string | null>
  onCancel: () => void
}) {
  const [templateName, setTemplateName] = useState('')
  const [saving, setSaving] = useState(false)
  const [saveError, setSaveError] = useState('')

  const submitSave = async () => {
    if (!templateName.trim() || saving) return
    setSaving(true)
    setSaveError('')
    const err = await onSave(templateName.trim())
    setSaving(false)
    if (err) {
      setSaveError(err)
      return
    }
    setTemplateName('')
    onCancel()
  }

  return (
    <div className="flex flex-col gap-1.5 border-t border-border/60 pt-2.5">
      <div className="flex items-center gap-2">
        <Input
          size="compact"
          placeholder={t('Template name')}
          value={templateName}
          aria-label={t('Template name')}
          aria-invalid={saveError ? true : undefined}
          onChange={e => {
            setTemplateName(e.currentTarget.value)
            if (saveError) setSaveError('')
          }}
          onKeyDown={e => {
            if (e.key === 'Enter') {
              e.preventDefault()
              void submitSave()
            } else if (e.key === 'Escape') {
              e.stopPropagation()
              onCancel()
            }
          }}
        />
        <Button size="compact" variant="default" disabled={!templateName.trim() || saving} onClick={() => { void submitSave() }}>
          {saving ? <Spinner size="xs" /> : null}
          {t('Save')}
        </Button>
        <Button size="compact" variant="outline" onClick={onCancel}>{t('Cancel')}</Button>
      </div>
      {saveError ? <span className="text-xs text-destructive-foreground"><VisibleText text={saveError} /></span> : null}
    </div>
  )
}

function PresetCards({
  imageState,
  activePreset,
  onSelectPreset,
}: {
  imageState: NewProfileImageState | null
  activePreset: QuickPresetId | null
  onSelectPreset: (id: QuickPresetId) => void
}) {
  return (
    <div role="group" aria-label={t('Presets')} className="grid grid-cols-1 gap-2.5 sm:grid-cols-3">
      {QUICK_PRESETS.map(p => {
        const disabled = p.id === 'private-browser' && imageState !== null && imageState !== 'ready'
        const meta = presetMeta(p.id, imageState, disabled)
        return (
          <ChoiceCard
            key={p.id}
            chosen={activePreset === p.id}
            aria-pressed={activePreset === p.id}
            aria-label={meta.title}
            disabled={disabled}
            className="w-full"
            title={(
              <span className="inline-flex items-center gap-1.5">
                {meta.icon}
                <span>{meta.title}</span>
              </span>
            )}
            description={meta.description}
            onClick={() => onSelectPreset(p.id)}
          />
        )
      })}
    </div>
  )
}

/** Compact header overflow menu tucking saved templates, «From profile…», and «Save template». */
export function NewProfileTemplatesMenu({
  activeTemplateId,
  templates,
  profiles,
  copyingProfile,
  onSelectTemplate,
  onDeleteTemplate,
  onCopyProfile,
  onStartSaveTemplate,
}: {
  activeTemplateId: string | null
  templates: readonly ProfileTemplateView[]
  profiles: readonly ProfileSummary[]
  copyingProfile: boolean
  onSelectTemplate: (tpl: ProfileTemplateView) => void
  onDeleteTemplate: (id: string) => void
  onCopyProfile: (profileId: string) => void
  onStartSaveTemplate: () => void
}) {
  return (
    <Menu>
      <MenuTrigger
        render={
          <Button size="xs" variant="outline" disabled={copyingProfile}>
            {copyingProfile ? <Spinner size="xs" /> : <BookmarkIcon aria-hidden />}
            {t('Templates')}
          </Button>
        }
      />
      <MenuPopup align="end">
        {templates.length > 0 ? (
          <>
            <MenuGroup>
              <MenuGroupLabel>{t('Templates')}</MenuGroupLabel>
              {templates.map(tpl => (
                <MenuItem key={tpl.id} onClick={() => onSelectTemplate(tpl)}>
                  <CheckIcon aria-hidden className={cn('size-3.5', activeTemplateId === tpl.id ? 'opacity-100' : 'opacity-0')} />
                  <span className="truncate"><VisibleText text={tpl.name} /></span>
                </MenuItem>
              ))}
            </MenuGroup>
            <MenuSub>
              <MenuSubTrigger>
                <Trash2Icon aria-hidden />
                <span>{t('Delete template')}</span>
              </MenuSubTrigger>
              <MenuSubPopup>
                {templates.map(tpl => (
                  <MenuItem key={tpl.id} variant="destructive" onClick={() => onDeleteTemplate(tpl.id)}>
                    <span className="truncate"><VisibleText text={tpl.name} /></span>
                  </MenuItem>
                ))}
              </MenuSubPopup>
            </MenuSub>
            <MenuSeparator />
          </>
        ) : null}
        {profiles.length > 0 ? (
          <MenuSub>
            <MenuSubTrigger>
              <CopyIcon aria-hidden />
              <span>{t('From profile…')}</span>
            </MenuSubTrigger>
            <MenuSubPopup>
              {profiles.map(p => (
                <MenuItem key={p.id} onClick={() => onCopyProfile(p.id)}>
                  <span className="truncate"><VisibleText text={p.name} /></span>
                </MenuItem>
              ))}
            </MenuSubPopup>
          </MenuSub>
        ) : null}
        <MenuItem onClick={onStartSaveTemplate}>
          <BookmarkPlusIcon aria-hidden />
          <span>{t('Save template')}</span>
        </MenuItem>
      </MenuPopup>
    </Menu>
  )
}

export function QuickStartBar({
  imageState,
  activePreset,
  savingOpen,
  hidePresets = false,
  onSelectPreset,
  onSaveTemplate,
  onCancelSave,
}: {
  imageState: NewProfileImageState | null
  activePreset: QuickPresetId | null
  savingOpen: boolean
  hidePresets?: boolean
  onSelectPreset: (id: QuickPresetId) => void
  onSaveTemplate: (name: string) => Promise<string | null>
  onCancelSave: () => void
}) {
  if (hidePresets && !savingOpen) return null
  return (
    <div className="flex flex-col gap-2">
      {hidePresets ? null : (
        <PresetCards imageState={imageState} activePreset={activePreset} onSelectPreset={onSelectPreset} />
      )}
      {savingOpen ? (
        <SaveTemplateForm onSave={onSaveTemplate} onCancel={onCancelSave} />
      ) : null}
    </div>
  )
}
