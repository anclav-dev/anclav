/* Compact dialog for creating or renaming a profile folder (docs/DESIGN.md §9).
   When creating a new folder and profiles exist, offers an optional checklist
   so profiles can be placed into the new folder immediately (or left empty). */
import { useState } from 'react'

import { api, errorMessage, type FolderColor, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { DEFAULT_FOLDER_COLOR, refreshFolders } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { Button } from '~/shared/ui/button'
import { CheckboxMark } from '~/shared/ui/checkbox'
import {
  Dialog,
  DialogClose,
  DialogFooter,
  DialogHeader,
  DialogPanel,
  DialogPopup,
  DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { FolderColorPicker } from '~/shared/ui/folder-tag'
import { Input } from '~/shared/ui/input'
import { ListRowButton } from '~/shared/ui/list-row'
import { ProfileGlyph } from '~/shared/ui/profile-glyph'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

const DEFAULT_COLOR: FolderColor = DEFAULT_FOLDER_COLOR

export function FolderDialog({ open, folder, profiles, initialProfileIds, onOpenChange, onSaved }: {
  open: boolean
  /** When set, edits this folder; otherwise creates a new one. */
  folder: ProfileFolder | null
  /** Existing profiles offered for optional placement when creating a folder. */
  profiles?: readonly ProfileSummary[]
  /** Profile ids pre-checked when creating a folder (e.g. from «New folder…» on a row). */
  initialProfileIds?: readonly string[]
  onOpenChange: (open: boolean) => void
  onSaved?: (saved: ProfileFolder, movedIds: readonly string[]) => void
}) {
  const [name, setName] = useState('')
  const [color, setColor] = useState<FolderColor>(DEFAULT_COLOR)
  const [selectedIds, setSelectedIds] = useState<Set<string>>(() => new Set())
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)

  // Reset fields whenever the dialog opens or switches target folder.
  const initialKey = initialProfileIds?.join(',') ?? ''
  const key = open ? `${folder?.id ?? '__new__'}:${initialKey}` : ''
  const [lastKey, setLastKey] = useState(key)
  if (key !== lastKey) {
    setLastKey(key)
    if (open) {
      setName(folder?.name ?? '')
      setColor(folder?.color ?? DEFAULT_COLOR)
      setSelectedIds(new Set(folder ? [] : (initialProfileIds ?? [])))
      setError('')
    }
  }

  const editing = folder !== null
  const showPicker = !editing && Boolean(profiles && profiles.length > 0)

  const toggleProfile = (id: string) => {
    setSelectedIds(prev => {
      const next = new Set(prev)
      if (next.has(id)) next.delete(id)
      else next.add(id)
      return next
    })
  }

  const submit = async () => {
    const trimmed = name.trim()
    if (!trimmed || saving) return
    setSaving(true)
    setError('')
    let saved: ProfileFolder
    try {
      saved = editing
        ? await api.updateFolder(folder.id, trimmed, color)
        : await api.createFolder(trimmed, color)
    } catch (e: unknown) {
      setError(errorMessage(e))
      setSaving(false)
      return
    }
    const movedIds: string[] = []
    try {
      if (!editing && selectedIds.size > 0) {
        const ids = [...selectedIds]
        const results = await Promise.allSettled(
          ids.map(id => api.setProfileFolder(id, saved.id)),
        )
        results.forEach((result, index) => {
          if (result.status === 'fulfilled') movedIds.push(ids[index])
          else showError(result.reason)
        })
        refreshProfiles()
      }
      refreshFolders()
      onOpenChange(false)
      onSaved?.(saved, movedIds)
    } finally {
      setSaving(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogPopup className="max-w-dialog-sm">
        <DialogHeader>
          <DialogTitle>{editing ? t('Edit folder') : t('New folder')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <SettingsField label={t('Name')} hint={error ? <span className="text-destructive-foreground">{error}</span> : undefined}>
            <Input
              autoFocus
              placeholder={t('Work')}
              value={name}
              aria-invalid={error ? true : undefined}
              onChange={e => { setName(e.currentTarget.value); if (error) setError('') }}
              onKeyDown={e => { if (e.key === 'Enter') void submit() }}
            />
          </SettingsField>
          <SettingsField label={t('Colour')}>
            <FolderColorPicker value={color} onChange={setColor} label={t('Folder colour')} />
          </SettingsField>
          {showPicker && profiles ? (
            <FolderProfilePicker profiles={profiles} selectedIds={selectedIds} onToggle={toggleProfile} />
          ) : null}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={!name.trim() || saving} onClick={() => { void submit() }}>
            {saving ? <Spinner /> : null}
            {editing ? t('Save') : t('Create')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function FolderProfilePicker({ profiles, selectedIds, onToggle }: {
  profiles: readonly ProfileSummary[]
  selectedIds: ReadonlySet<string>
  onToggle: (id: string) => void
}) {
  return (
    <div className="flex min-w-0 flex-col gap-1.5">
      <span className="text-xs font-medium text-foreground">{t('Add profiles')}</span>
      <div className="flex max-h-40 flex-col gap-0.5 overflow-y-auto rounded-md border border-border/60 p-1">
        {profiles.map(p => {
          const checked = selectedIds.has(p.id)
          return (
            <ListRowButton
              key={p.id}
              size="dense"
              role="checkbox"
              aria-checked={checked}
              leading={(
                <span className="flex items-center gap-2">
                  <CheckboxMark checked={checked} />
                  <ProfileGlyph icon={p.icon} color={p.color} className="size-3.5" />
                </span>
              )}
              label={<VisibleText text={p.name} />}
              onClick={() => onToggle(p.id)}
            />
          )
        })}
      </div>
      <span className="text-2xs text-muted-foreground">{t('Optional — leave empty to add profiles later.')}</span>
    </div>
  )
}
