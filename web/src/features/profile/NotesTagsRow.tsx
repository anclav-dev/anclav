/* Compact, zero-clutter «Notes & tags» row inside Profile → Overview:
   collapsed to a single quiet line when unused, expanding inline into a clean
   tag-chip + notes editor (`bg-field`) on demand. Every user-entered tag and
   note renders through `<VisibleText />`. */
import { useEffect, useRef, useState } from 'react'
import { PlusIcon, TagIcon } from 'lucide-react'

import { api, errorMessage, type ProfileDetail } from '~/shared/api'
import { t } from '~/shared/i18n'
import { refreshProfiles } from '~/shared/profiles-store'
import { Badge } from '~/shared/ui/badge'
import { Button } from '~/shared/ui/button'
import { Chip } from '~/shared/ui/chip'
import { Input } from '~/shared/ui/input'
import { Spinner } from '~/shared/ui/spinner'
import { SummaryRow } from '~/shared/ui/summary-row'
import { Textarea } from '~/shared/ui/textarea'
import { VisibleText } from '~/shared/ui/visible-text'

const MAX_NOTES = 2000
const MAX_TAGS = 12
const MAX_TAG_LEN = 32
const MAX_PREVIEW_TAGS = 4

function normalizeTagDraft(raw: string): string {
  return raw.replaceAll(',', '').trim().toLowerCase()
}

function firstLine(notes: string): string {
  const line = notes.split('\n').find(l => l.trim().length > 0) ?? ''
  return line.trim()
}

/** Validates and appends one tag draft to `current`, returning either the next list or a localized error. */
function appendTag(current: readonly string[], raw: string): { next: string[]; error?: string } {
  const clean = normalizeTagDraft(raw)
  if (!clean) return { next: [...current] }
  if (clean.length > MAX_TAG_LEN) return { next: [...current], error: t('A tag is at most {max} characters.', { max: MAX_TAG_LEN }) }
  if (current.includes(clean)) return { next: [...current] }
  if (current.length >= MAX_TAGS) return { next: [...current], error: t('A profile can have at most {max} tags.', { max: MAX_TAGS }) }
  return { next: [...current, clean] }
}

/** Splits comma-entered tag input into committed tags plus the remaining draft. */
function splitTagDraft(current: readonly string[], raw: string): { next: string[]; rest: string } {
  if (!raw.includes(',')) return { next: [...current], rest: raw }
  const parts = raw.split(',')
  const rest = parts.pop() ?? ''
  let next = [...current]
  for (const part of parts) {
    const clean = normalizeTagDraft(part)
    if (clean && clean.length <= MAX_TAG_LEN && !next.includes(clean) && next.length < MAX_TAGS) {
      next = [...next, clean]
    }
  }
  return { next, rest }
}

export function NotesTagsRow({ profile, onChange }: {
  profile: ProfileDetail
  onChange?: (p: ProfileDetail) => void
}) {
  const savedNotes = profile.notes ?? ''
  const savedTags = profile.tags ?? []
  const hasAny = savedNotes.length > 0 || savedTags.length > 0
  const [editing, setEditing] = useState(false)
  const [notes, setNotes] = useState(savedNotes)
  const [tags, setTags] = useState<string[]>(savedTags)
  const [tagDraft, setTagDraft] = useState('')
  const [error, setError] = useState('')
  const [saving, setSaving] = useState(false)

  const activeIdRef = useRef(profile.id)
  const mountedRef = useRef(true)
  const saveSeqRef = useRef(0)

  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])

  useEffect(() => {
    activeIdRef.current = profile.id
    saveSeqRef.current += 1
  }, [profile.id])

  const [lastProfileId, setLastProfileId] = useState(profile.id)
  if (lastProfileId !== profile.id) {
    setLastProfileId(profile.id)
    setEditing(false)
    setSaving(false)
    setNotes(savedNotes)
    setTags(savedTags)
    setTagDraft('')
    setError('')
  }

  const openEditor = () => {
    setNotes(savedNotes)
    setTags(savedTags)
    setTagDraft('')
    setError('')
    setEditing(true)
  }

  const handleAddTag = () => {
    const res = appendTag(tags, tagDraft)
    setTagDraft('')
    setTags(res.next)
    setError(res.error ?? '')
  }

  const handleSave = async () => {
    if (saving) return
    const pending = tagDraft.trim() ? appendTag(tags, tagDraft) : { next: tags }
    if (pending.error) {
      setError(pending.error)
      return
    }
    const targetId = profile.id
    const seq = ++saveSeqRef.current
    const isCurrent = () => mountedRef.current && activeIdRef.current === targetId && saveSeqRef.current === seq
    setSaving(true)
    setError('')
    try {
      const trimmedNotes = notes.trim()
      const updated = await api.setProfileMeta(targetId, trimmedNotes ? trimmedNotes : null, pending.next)
      refreshProfiles()
      if (!isCurrent()) return
      onChange?.(updated)
      setTagDraft('')
      setEditing(false)
    } catch (e: unknown) {
      if (!isCurrent()) return
      setError(errorMessage(e))
    } finally {
      if (isCurrent()) setSaving(false)
    }
  }

  return (
    <SummaryRow
      icon={<TagIcon />}
      title={t('Notes & tags')}
      summary={!editing && !hasAny ? t('None') : ''}
      after={!editing && hasAny ? <NotesTagsPreview notes={savedNotes} tags={savedTags} /> : null}
      control={!editing ? (
        <Button size="xs" variant="outline" onClick={openEditor}>
          {hasAny ? t('Edit') : t('Add')}
        </Button>
      ) : null}
    >
      {editing ? (
        <NotesTagsEditor
          notes={notes}
          tags={tags}
          tagDraft={tagDraft}
          error={error}
          saving={saving}
          onNotesChange={v => { setNotes(v); if (error) setError('') }}
          onTagDraftChange={v => {
            const { next, rest } = splitTagDraft(tags, v)
            setTags(next)
            setTagDraft(rest)
            if (error) setError('')
          }}
          onAddTag={handleAddTag}
          onRemoveTag={tag => { if (saving) return; setTags(prev => prev.filter(x => x !== tag)); if (error) setError('') }}
          onCancel={() => { setEditing(false); setError(''); setTagDraft('') }}
          onSave={() => { void handleSave() }}
        />
      ) : null}
    </SummaryRow>
  )
}

function NotesTagsPreview({ notes, tags }: { notes: string; tags: readonly string[] }) {
  const previewTags = tags.slice(0, MAX_PREVIEW_TAGS)
  const previewNote = notes ? firstLine(notes) : ''
  return (
    <span className="inline-flex min-w-0 max-w-full flex-wrap items-center gap-1.5 align-middle">
      {previewTags.map(tag => (
        <Badge key={tag} variant="secondary" size="sm" className="max-w-32 font-normal">
          <span className="truncate"><VisibleText text={tag} /></span>
        </Badge>
      ))}
      {tags.length > MAX_PREVIEW_TAGS ? (
        <Badge variant="quiet" size="sm">+{tags.length - MAX_PREVIEW_TAGS}</Badge>
      ) : null}
      {previewNote ? (
        <span className="min-w-0 truncate text-xs text-muted-foreground">
          <VisibleText text={previewNote} />
        </span>
      ) : null}
    </span>
  )
}

function NotesTagsEditor({
  notes, tags, tagDraft, error, saving,
  onNotesChange, onTagDraftChange, onAddTag, onRemoveTag, onCancel, onSave,
}: {
  notes: string
  tags: string[]
  tagDraft: string
  error: string
  saving: boolean
  onNotesChange: (v: string) => void
  onTagDraftChange: (v: string) => void
  onAddTag: () => void
  onRemoveTag: (tag: string) => void
  onCancel: () => void
  onSave: () => void
}) {
  return (
    <div className="flex flex-col gap-3 pt-1">
      <div className="flex flex-col gap-2">
        {tags.length > 0 ? (
          <div className="flex flex-wrap items-center gap-1.5">
            {tags.map(tag => (
              <Chip key={tag} disabled={saving} removeLabel={t('Remove {tag}', { tag })} onRemove={() => onRemoveTag(tag)}>
                <VisibleText text={tag} />
              </Chip>
            ))}
          </div>
        ) : null}
        {tags.length < MAX_TAGS ? (
          <div className="flex items-center gap-1.5">
            <Input
              size="sm"
              className="max-w-56"
              value={tagDraft}
              disabled={saving}
              maxLength={MAX_TAG_LEN}
              aria-label={t('Add tag')}
              placeholder={t('Add tag…')}
              onChange={e => onTagDraftChange(e.currentTarget.value)}
              onKeyDown={e => {
                if (e.key === 'Enter' && !e.nativeEvent.isComposing) {
                  e.preventDefault()
                  onAddTag()
                }
              }}
            />
            <Button size="xs" variant="outline" disabled={saving || !tagDraft.trim()} onClick={onAddTag}>
              <PlusIcon aria-hidden />
              {t('Add tag')}
            </Button>
          </div>
        ) : null}
      </div>
      <div className="flex flex-col gap-1">
        <Textarea
          size="sm"
          rows={3}
          value={notes}
          disabled={saving}
          maxLength={MAX_NOTES}
          aria-label={t('Notes')}
          placeholder={t('Add notes about this profile…')}
          onChange={e => onNotesChange(e.currentTarget.value)}
        />
        <div className="flex items-center justify-between gap-2">
          <span className="text-xs text-destructive-foreground">{error}</span>
          <span className="text-2xs tabular-nums text-muted-foreground">{notes.length}/{MAX_NOTES}</span>
        </div>
      </div>
      <div className="flex items-center justify-end gap-1.5">
        <Button size="xs" variant="ghost" disabled={saving} onClick={onCancel}>{t('Cancel')}</Button>
        <Button size="xs" disabled={saving} onClick={onSave}>
          {saving ? <Spinner /> : null}
          {t('Save')}
        </Button>
      </div>
    </div>
  )
}
