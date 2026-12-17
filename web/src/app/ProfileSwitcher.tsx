/* ⌘K from anywhere: a profile by a few letters of its name/folder/tag, or a
   quick command such as «Lock all machines» (Panic lock). ↑↓ move, Enter (or a
   click) runs it. */
import { useEffect, useMemo, useRef, useState } from 'react'
import { LockIcon } from 'lucide-react'

import { api, type ProfileFolder, type ProfileSummary } from '~/shared/api'
import { useFolders } from '~/shared/folders-store'
import { t } from '~/shared/i18n'
import { stateTone, stateWord } from '~/shared/profile-words'
import { useProfiles } from '~/shared/profiles-store'
import { panicLockSummary } from '~/shared/secret-store-words'
import { Badge } from '~/shared/ui/badge'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Dialog, DialogPopup, DialogTitle } from '~/shared/ui/dialog'
import { Dot } from '~/shared/ui/dot'
import { showError } from '~/shared/ui/error-toast'
import { FolderTag } from '~/shared/ui/folder-tag'
import { SearchInput } from '~/shared/ui/input-group'
import { Kbd } from '~/shared/ui/kbd'
import { ListRow } from '~/shared/ui/list-row'
import { ProfileGlyph } from '~/shared/ui/profile-glyph'
import { ScrollArea } from '~/shared/ui/scroll-area'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'

/** Rows the skeleton shows while the list loads. */
const SKELETON_ROWS = 3
/** Maximum tags shown on a single switcher row. */
const MAX_SWITCHER_TAGS = 2

function matchesPanicLock(words: string): boolean {
  if (!words) return false
  const targets = ['lock all machines', 'panic lock', t('Lock all machines').toLowerCase(), t('Panic lock').toLowerCase()]
  return targets.some(label => label.includes(words))
}

function SwitcherList({ found, chosen, showPanicLock, loading, hasAny, folderById, listRef, onPick, onPanicLock }: {
  found: ProfileSummary[]
  chosen: number
  showPanicLock: boolean
  loading: boolean
  hasAny: boolean
  folderById: Map<string, ProfileFolder>
  listRef: React.RefObject<HTMLDivElement | null>
  onPick: (id: string) => void
  onPanicLock: () => void
}) {
  const totalCount = found.length + (showPanicLock ? 1 : 0)
  return (
    <div ref={listRef} role="listbox" aria-label={t('Profiles')} className="flex flex-col gap-0.5">
      {found.map((p, i) => {
        const folder = p.folder ? folderById.get(p.folder) : undefined
        const tags = p.tags ?? []
        return (
          <ListRow key={p.id} selected={i === chosen} onSelect={() => onPick(p.id)}
            aria-label={[p.name, stateWord(p.state, p), folder?.name, ...tags].filter(Boolean).join(', ')}
            leading={(
              <span className="relative flex">
                <ProfileGlyph icon={p.icon} color={p.color} className="size-4 text-muted-foreground" />
                <Dot tone={stateTone(p.state, p.exitDown, p.imageOlder)} className="absolute -right-0.5 -bottom-0.5" />
              </span>
            )}
            label={<VisibleText text={p.name} />} note={stateWord(p.state, p)}
            trailing={(folder || tags.length > 0) ? (
              <span className="flex shrink-0 items-center gap-1">
                {tags.slice(0, MAX_SWITCHER_TAGS).map(tag => (
                  <Badge key={tag} variant="secondary" size="sm" className="max-w-20 font-normal text-muted-foreground">
                    <span className="truncate"><VisibleText text={tag} /></span>
                  </Badge>
                ))}
                {folder ? <FolderTag name={folder.name} color={folder.color} /> : null}
              </span>
            ) : undefined} />
        )
      })}
      {showPanicLock ? (
        <ListRow
          selected={chosen === found.length}
          onSelect={onPanicLock}
          aria-label={t('Lock all machines')}
          leading={<LockIcon aria-hidden className="size-4 text-muted-foreground" />}
          label={t('Lock all machines')}
          note={t('Panic lock')}
        />
      ) : null}
      {loading ? <RowsSkeleton rows={SKELETON_ROWS} label={t('Loading profiles')} /> : null}
      {!loading && totalCount === 0 ? (
        <div className="flex h-8 items-center px-2 text-sm text-muted-foreground">
          {hasAny ? t('No matching profile or folder') : t('No profiles yet')}
        </div>
      ) : null}
    </div>
  )
}

export function ProfileSwitcher({ open, onOpenChange, onPick }: {
  open: boolean
  onOpenChange: (open: boolean) => void
  onPick: (id: string) => void
}) {
  const { state } = useProfiles()
  const { folders } = useFolders()
  const [query, setQuery] = useState('')
  const [at, setAt] = useState(0)
  const [confirmLock, setConfirmLock] = useState(false)
  const listRef = useRef<HTMLDivElement>(null)
  const folderById = useMemo(() => new Map(folders.map(f => [f.id, f])), [folders])
  const all = state.status === 'ready' ? state.profiles : []
  const hasTags = all.some(p => (p.tags?.length ?? 0) > 0)
  const words = query.trim().toLowerCase()
  const tagNeedle = words.startsWith('#') ? words.slice(1) : words
  const found = words
    ? all.filter(p => {
        if (words.startsWith('#')) {
          return (p.tags ?? []).some(tag => tag.toLowerCase().includes(tagNeedle))
        }
        if (p.name.toLowerCase().includes(words)) return true
        if ((p.tags ?? []).some(tag => tag.toLowerCase().includes(words))) return true
        const folder = p.folder ? folderById.get(p.folder) : undefined
        return folder ? folder.name.toLowerCase().includes(words) : false
      })
    : all
  const showPanicLock = matchesPanicLock(words)
  const totalCount = found.length + (showPanicLock ? 1 : 0)
  const chosen = Math.min(at, Math.max(totalCount - 1, 0))
  const runningLocal = all.some(p => p.location !== 'server' && (p.state === 'running' || p.state === 'starting'))

  useEffect(() => {
    if (!open) return
    const selected = listRef.current?.querySelector<HTMLElement>('[aria-selected="true"]')
    if (selected && typeof selected.scrollIntoView === 'function') selected.scrollIntoView({ block: 'nearest' })
  }, [open, chosen])

  const runPanicLock = () => {
    api.panicLockAll().then(res => showToast(panicLockSummary(res), res.errors.length > 0 ? 'error' : 'success'), showError)
  }
  const triggerPanicLock = () => {
    onOpenChange(false)
    if (runningLocal) setConfirmLock(true)
    else runPanicLock()
  }
  const pick = (id: string) => { onOpenChange(false); onPick(id) }

  // Each opening starts with an empty field.
  const [was, setWas] = useState(open)
  if (was !== open) { setWas(open); if (open) { setQuery(''); setAt(0) } }

  const searchLabel = hasTags
    ? t('Profile, folder, or tag')
    : folders.length ? t('Profile or folder') : t('Profile name')

  return (
    <>
      <Dialog open={open} onOpenChange={onOpenChange}>
        <DialogPopup showCloseButton={false} className="max-w-dialog-sm max-h-[min(26rem,calc(100dvh-2rem))] overflow-hidden">
          <DialogTitle className="sr-only">{t('Go to a profile')}</DialogTitle>
          <SearchInput autoFocus variant="spotlight" value={query}
            aria-label={searchLabel}
            placeholder={searchLabel}
            onChange={e => { setQuery(e.target.value); setAt(0) }}
            onKeyDown={e => {
              if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
                e.preventDefault()
                if (totalCount) setAt((chosen + (e.key === 'ArrowDown' ? 1 : totalCount - 1)) % totalCount)
              } else if (e.key === 'Enter' && totalCount > 0) {
                e.preventDefault()
                if (chosen < found.length) pick(found[chosen].id)
                else if (showPanicLock) triggerPanicLock()
              }
            }} />
          <ScrollArea scrollFade radius="none" className="min-h-0">
            <div className="p-1.5">
              <SwitcherList found={found} chosen={chosen} showPanicLock={showPanicLock}
                loading={state.status === 'loading'} hasAny={all.length > 0} folderById={folderById}
                listRef={listRef} onPick={pick} onPanicLock={triggerPanicLock} />
            </div>
          </ScrollArea>
          <div data-slot="switcher-footer" className="flex shrink-0 items-center gap-2 border-t border-border/60 px-3 py-1.5 text-2xs text-muted-foreground">
            <span className="inline-flex items-center gap-1"><Kbd>↑↓</Kbd><span>{t('Navigate')}</span></span>
            <span aria-hidden>·</span>
            <span className="inline-flex items-center gap-1"><Kbd>↵</Kbd><span>{t('Open')}</span></span>
            <span aria-hidden>·</span>
            <span className="inline-flex items-center gap-1"><Kbd>Esc</Kbd><span>{t('Close')}</span></span>
          </div>
        </DialogPopup>
      </Dialog>
      <ConfirmDialog open={confirmLock} title={t('Lock all machines?')} action={t('Lock all')} destructive
        onClose={() => setConfirmLock(false)} onConfirm={runPanicLock}>
        {t('Stops all running local machines, closes their windows, locks encrypted disks, and clears cached vault keys.')}
      </ConfirmDialog>
    </>
  )
}
