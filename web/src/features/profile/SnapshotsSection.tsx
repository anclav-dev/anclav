/* Instant APFS Copy-on-Write disk snapshots and 1-click rollback for local
   profiles. Shown directly below Resources inside a single SettingsSection
   card (zero nested borders). Engages `beginWork` during create and restore
   so power actions wait cleanly. */
import { useEffect, useRef, useState } from 'react'
import { CameraIcon, HistoryIcon, Trash2Icon } from 'lucide-react'

import { api, CoreError, type ProfileDetail, type SnapshotView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { INLINE_PAGE_SIZE, clampPage, slicePage } from '~/shared/lib/pagination'
import { beginWork } from '~/shared/machine-work'
import { agoWords } from '~/shared/profile-words'
import { refreshProfiles } from '~/shared/profiles-store'
import { startMachineWithCheck } from '~/shared/start-resources'
import { stopMachineAndWait } from '~/shared/stop-and-wait'
import { Button, IconButton } from '~/shared/ui/button'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { showError } from '~/shared/ui/error-toast'
import { FailureNote } from '~/shared/ui/failure-note'
import { Input } from '~/shared/ui/input'
import { PaginatedBody, PaginationBar } from '~/shared/ui/pagination'
import { SettingsNote, SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { VisibleText } from '~/shared/ui/visible-text'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

const SNAPSHOT_NAME_MAX = 80
const SKELETON_ROWS = 2

function NewSnapshotRow({ running, transitioning, busy, label, onLabelChange, onTake }: {
  running: boolean
  transitioning: boolean
  busy: string | null
  label: string
  onLabelChange: (next: string) => void
  onTake: () => void
}) {
  const creating = busy === 'create'
  const disabled = transitioning || busy !== null
  return (
    <SettingsRow
      title={t('New snapshot')}
      icon={<CameraIcon />}
      description={transitioning
        ? t('Wait for the machine to finish changing state.')
        : running
          ? t('Stops the machine briefly, takes an instant copy-on-write backup, and starts it again.')
          : t('Instant copy-on-write backup of this profile’s disk.')}
      control={(
        <div className="flex items-center gap-2">
          <Input
            aria-label={t('Snapshot label')}
            placeholder={t('Optional label')}
            maxLength={SNAPSHOT_NAME_MAX}
            value={label}
            disabled={disabled}
            className="w-48"
            onChange={e => onLabelChange(e.currentTarget.value)}
            onKeyDown={e => { if (e.key === 'Enter' && !disabled) onTake() }}
          />
          <Hint wrap text={running ? t('Stops the machine, then saves its disk as it is now') : t('Save the disk as it is now, to go back to it later')}>
            <Button size="sm" disabled={disabled} onClick={onTake}>
              {creating ? <Spinner /> : null}
              {creating ? t('Taking…') : running ? t('Stop & take snapshot') : t('Take snapshot')}
            </Button>
          </Hint>
        </div>
      )}
    />
  )
}

function SnapshotRow({ snap, running, transitioning, mismatch, busy, restoringThis, onRestore, onDelete }: {
  snap: SnapshotView
  running: boolean
  transitioning: boolean
  mismatch: boolean
  busy: boolean
  restoringThis: boolean
  onRestore: () => void
  onDelete: () => void
}) {
  const facts = `${agoWords(snap.createdAtSecs)} · ${sizeText(snap.sizeBytes)}`
  return (
    <div className="flex items-center justify-between gap-3 px-3 py-2.5 sm:px-4">
      <div className="min-w-0 flex-1 space-y-0.5">
        <div className="truncate text-sm font-medium text-foreground">
          <VisibleText text={snap.name} />
        </div>
        <Hint align="start" text={t('When it was taken, and the space it takes') + ' · ' + snap.id}>
          <div className="text-xs text-muted-foreground tabular-nums">{facts}</div>
        </Hint>
        {mismatch ? (
          <div className="text-xs text-muted-foreground">
            {t('Encryption setting changed since this snapshot.')}
          </div>
        ) : null}
      </div>
      <div className="flex shrink-0 items-center gap-1.5">
        <Hint wrap text={mismatch ? t('The encryption setting changed since, so it can\'t be restored')
          : t('Put the disk back as it was then; later changes are lost')}>
          <Button size="xs" variant="outline" disabled={transitioning || mismatch || busy} onClick={onRestore}>
            {restoringThis ? <Spinner /> : null}
            {restoringThis ? t('Restoring…') : running ? t('Stop & restore') : t('Restore')}
          </Button>
        </Hint>
        <IconButton
          label={t('Delete snapshot')}
          hint={t('Delete this saved copy; the machine stays as it is')}
          variant="ghost-destructive"
          disabled={busy}
          onClick={onDelete}
        >
          <Trash2Icon aria-hidden />
        </IconButton>
      </div>
    </div>
  )
}

function SnapshotDialogs({ restoring, running, deleting, onCloseRestore, onConfirmRestore, onCloseDelete, onConfirmDelete }: {
  restoring: SnapshotView | null
  running: boolean
  deleting: SnapshotView | null
  onCloseRestore: () => void
  onConfirmRestore: (snap: SnapshotView) => void
  onCloseDelete: () => void
  onConfirmDelete: (snap: SnapshotView) => void
}) {
  return (
    <>
      <ConfirmDialog
        open={restoring !== null}
        title={t('Restore snapshot?')}
        action={running ? t('Stop & restore') : t('Restore')}
        onClose={onCloseRestore}
        onConfirm={() => { if (restoring) onConfirmRestore(restoring) }}
      >
        {restoring ? (
          <VisibleText
            text={running
              ? t('Stop the machine and restore snapshot {name}? Current disk changes since then will be replaced.', {
                name: restoring.name,
              })
              : t('Restore snapshot {name}? Current disk changes since then will be replaced.', {
                name: restoring.name,
              })}
          />
        ) : null}
      </ConfirmDialog>
      <ConfirmDialog
        open={deleting !== null}
        title={t('Delete snapshot?')}
        action={t('Delete')}
        destructive
        onClose={onCloseDelete}
        onConfirm={() => { if (deleting) onConfirmDelete(deleting) }}
      >
        {deleting ? (
          <VisibleText
            text={t('Delete snapshot «{name}»? This cannot be undone.', { name: deleting.name })}
          />
        ) : null}
      </ConfirmDialog>
    </>
  )
}

type SnapshotsSettled =
  | { id: string; items: SnapshotView[] }
  | { id: string; error: unknown }

function useSnapshotList(profile: ProfileDetail) {
  const [loaded, setLoaded] = useState<SnapshotsSettled | null>(null)
  const [attempt, setAttempt] = useState(0)
  const aliveRef = useRef(true)

  useEffect(() => {
    aliveRef.current = true
    let active = true
    const id = profile.id
    api.listSnapshots(id).then(
      items => { if (active && aliveRef.current) setLoaded({ id, items }) },
      error => {
        if (active && aliveRef.current) setLoaded({ id, error })
      },
    )
    return () => { active = false; aliveRef.current = false }
  }, [profile.id, profile.encrypted, attempt])

  const retry = () => {
    setLoaded(null)
    setAttempt(n => n + 1)
  }

  return { loaded, setLoaded, retry, aliveRef }
}

function useSnapshotActions(
  profile: ProfileDetail,
  running: boolean,
  transitioning: boolean,
  onChange: (p: ProfileDetail) => void,
  onCreated: () => void,
) {
  const { loaded, setLoaded, retry, aliveRef } = useSnapshotList(profile)
  const profileIdRef = useRef(profile.id)
  useEffect(() => { profileIdRef.current = profile.id }, [profile.id])
  const [recovery, setRecovery] = useState<{ id: string; snap: SnapshotView; stopped: boolean } | null>(null)
  const [label, setLabel] = useState('')
  const [busy, setBusy] = useState<string | null>(null)
  if (recovery !== null && recovery.id !== profile.id) setRecovery(null)

  const syncAfterMutation = (id: string) => {
    refreshProfiles()
    api.getProfile(id).then(
      updated => { if (aliveRef.current && updated.id === profileIdRef.current) onChange(updated) },
      () => { /* optional profile detail refresh */ },
    )
  }

  const take = async () => {
    if (transitioning || busy !== null) return
    const id = profile.id
    const wasRunning = running
    setBusy('create')
    const endWork = beginWork(id)
    try {
      if (wasRunning) await stopMachineAndWait(id)
      const trimmed = label.trim()
      const created = await api.createSnapshot(id, trimmed ? trimmed : null)
      if (aliveRef.current) {
        setLabel('')
        setLoaded(prev => (prev?.id === id && 'items' in prev ? { id, items: [created, ...prev.items] } : prev))
        onCreated()
        showToast(t('Snapshot created'), 'success')
      }
      if (wasRunning) {
        try {
          await startMachineWithCheck(id)
        } catch (restartError: unknown) {
          if (aliveRef.current) showError(restartError)
        }
      }
      syncAfterMutation(id)
    } catch (error: unknown) {
      if (aliveRef.current) showError(error)
    } finally {
      endWork()
      if (aliveRef.current) setBusy(null)
    }
  }

  const restore = async (snap: SnapshotView, withBackup = false, alreadyStopped = false) => {
    if (transitioning || busy !== null || snap.encrypted !== profile.encrypted) return
    const id = profile.id
    const shouldStop = running && !alreadyStopped
    setBusy(snap.id)
    const endWork = beginWork(id)
    try {
      if (shouldStop) {
        await stopMachineAndWait(id)
        syncAfterMutation(id)
      }
      await api.restoreSnapshot(id, snap.id, withBackup)
      syncAfterMutation(id)
      if (aliveRef.current) {
        const message = withBackup ? t('Snapshot restored. The previous disk is in the snapshot list.') : t('Snapshot restored')
        showToast(message, 'success')
      }
    } catch (error: unknown) {
      if (!aliveRef.current) return
      if (!withBackup && error instanceof CoreError && error.code === 'snapshot' && error.params.why === 'backupRequired') {
        setRecovery({ id, snap, stopped: shouldStop || alreadyStopped })
      } else {
        showError(error)
      }
    } finally {
      if (withBackup && aliveRef.current) {
        onCreated()
        retry()
      }
      endWork()
      if (aliveRef.current) setBusy(null)
    }
  }

  const remove = async (snap: SnapshotView) => {
    if (busy !== null) return
    const id = profile.id
    setBusy(`delete:${snap.id}`)
    try {
      await api.deleteSnapshot(id, snap.id)
      syncAfterMutation(id)
      if (!aliveRef.current) return
      setLoaded(prev => (prev?.id === id && 'items' in prev ? { id, items: prev.items.filter(s => s.id !== snap.id) } : prev))
      showToast(t('Snapshot deleted'), 'success')
    } catch (error: unknown) {
      if (aliveRef.current) showError(error)
    } finally {
      if (aliveRef.current) setBusy(null)
    }
  }

  const current = loaded?.id === profile.id ? loaded : null
  const snapshots = current && 'items' in current ? current.items : null
  const loadError = current && 'error' in current ? current.error : null
  return {
    snapshots, loadError, retry, label, setLabel, busy, take, restore, remove,
    recovery: recovery?.id === profile.id ? recovery : null, closeRecovery: () => setRecovery(null),
  }
}

export function SnapshotsSection({ profile, onChange }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
}) {
  const [restoring, setRestoring] = useState<SnapshotView | null>(null)
  const [deleting, setDeleting] = useState<SnapshotView | null>(null)
  const [prevProfileId, setPrevProfileId] = useState(profile.id)
  const [page, setPage] = useState(1)
  if (prevProfileId !== profile.id) {
    setPrevProfileId(profile.id)
    setPage(1)
  }
  const running = profile.state === 'running'
  const transitioning = profile.state === 'starting' || profile.state === 'stopping'
  const {
    snapshots, loadError, retry, label, setLabel, busy, take, restore, remove, recovery, closeRecovery,
  } = useSnapshotActions(profile, running, transitioning, onChange, () => setPage(1))
  const sliced = snapshots ? slicePage(snapshots, page, INLINE_PAGE_SIZE) : null
  if (snapshots && snapshots.length > 0 && sliced && page !== sliced.page) {
    setPage(sliced.page)
  }

  return (
    <SettingsSection title={t('Snapshots')} icon={<HistoryIcon aria-hidden />}>
      <NewSnapshotRow running={running} transitioning={transitioning} busy={busy} label={label} onLabelChange={setLabel} onTake={() => void take()} />
      {loadError !== null ? (
        <SettingsNote>
          <div className="flex flex-wrap items-center justify-between gap-2">
            <FailureNote error={loadError} />
            <Button size="xs" variant="outline" onClick={retry}>{t('Retry')}</Button>
          </div>
        </SettingsNote>
      ) : snapshots === null || sliced === null ? (
        <SettingsRowsSkeleton rows={SKELETON_ROWS} icon={false} description control="actions" label={t('Loading snapshots')} />
      ) : snapshots.length === 0 ? (
        <SettingsNote>
          <p className="text-xs text-muted-foreground">
            {t('No snapshots yet. Take a snapshot before risky changes to roll back in one click.')}
          </p>
        </SettingsNote>
      ) : (
        <>
          <PaginatedBody divided active={sliced.totalPages > 1} isFullPage={sliced.items.length === INLINE_PAGE_SIZE}
            page={sliced.page} resetKey={profile.id}>
            {sliced.items.map(snap => (
              <SnapshotRow key={snap.id} snap={snap} running={running} transitioning={transitioning}
                mismatch={snap.encrypted !== profile.encrypted} busy={busy !== null} restoringThis={busy === snap.id}
                onRestore={() => setRestoring(snap)} onDelete={() => setDeleting(snap)} />
            ))}
          </PaginatedBody>
          <PaginationBar page={sliced.page} totalPages={sliced.totalPages} from={sliced.from} to={sliced.to}
            total={snapshots.length} label={t('Snapshot pages')}
            onPage={next => setPage(clampPage(next, sliced.totalPages))} />
        </>
      )}
      <ConfirmDialog
        open={recovery !== null}
        title={t('Back up the current disk first?')}
        action={t('Back up and restore')}
        discouraged
        onClose={closeRecovery}
        onConfirm={() => { if (recovery) void restore(recovery.snap, true, recovery.stopped) }}
      >
        {recovery && (
          <VisibleText text={t('The older snapshot {name} has no recorded disk size and may be incomplete. anclav will back up the current disk before restoring this snapshot.', {
            name: recovery.snap.name,
          })} />
        )}
      </ConfirmDialog>
      <SnapshotDialogs
        restoring={restoring} running={running} deleting={deleting}
        onCloseRestore={() => setRestoring(null)} onConfirmRestore={snap => void restore(snap)}
        onCloseDelete={() => setDeleting(null)} onConfirmDelete={snap => void remove(snap)}
      />
    </SettingsSection>
  )
}
