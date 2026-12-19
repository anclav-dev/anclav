/* «Save on this computer» for a folder of the machine (ADR 0006): a new folder
   here, in the profile's place (`~/anclav/<profile>`) or one the person picks
   with the in-app directory picker, kept in sync with `~/work/<name>`; a
   folder elsewhere in the machine moves there first. The first sync brings the
   machine's files; the project's row says so meanwhile (`first-copies.ts`).
   One fixed size whatever it shows. */
import { useEffect, useId, useRef, useState } from 'react'

import { api, errorMessage, type FolderChoice, type ProjectView, type SavePlan } from '~/shared/api'
import { t } from '~/shared/i18n'
import { useLoad } from '~/shared/lib/use-load'
import { Button, InlineButton } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { DirectoryPicker, type DirectorySelection } from './DirectoryPicker'
import { markFirstCopy } from './first-copies'
import { folderName } from './project-words'

export function SaveToComputerDialog({ profileId, path, onClose, onSaved }: {
  profileId: string
  /** The folder in the machine; the dialog is open while it is set. */
  path: string | null
  onClose: () => void
  /** The profile's projects now, and the name of the one just saved. */
  onSaved: (projects: ProjectView[], name: string) => void
}) {
  const targetKey = path !== null ? `${profileId}:${path}` : null
  const [savingKey, setSavingKey] = useState<string | null>(null)
  const saving = targetKey !== null && savingKey === targetKey
  const open = path !== null
  return (
    <Dialog open={open} onOpenChange={next => { if (!next && !saving) onClose() }}>
      <DialogPopup fixedHeight className="max-w-dialog-md dialog-h-lg">
        <DialogHeader>
          <DialogTitle>{t('Save on this computer')}</DialogTitle>
          <DialogDescription>
            <VisibleText text={t('«{name}» from the machine gets a folder on this computer and stays in sync with it.',
              { name: folderName(path ?? '') })} />
          </DialogDescription>
        </DialogHeader>
        {path ? (
          <SaveBody
            key={targetKey!}
            profileId={profileId}
            path={path}
            saving={saving}
            onSavingChange={next => setSavingKey(next ? targetKey : null)}
            onClose={onClose}
            onSaved={onSaved}
          />
        ) : null}
      </DialogPopup>
    </Dialog>
  )
}

function SaveBody({ profileId, path, saving, onSavingChange, onClose, onSaved }: {
  profileId: string
  path: string
  saving: boolean
  onSavingChange: (saving: boolean) => void
  onClose: () => void
  onSaved: (projects: ProjectView[], name: string) => void
}) {
  const { state, reload } = useLoad(() => api.planMachineProject(profileId, path), `${profileId}:${path}`)
  const [choosing, setChoosing] = useState(false)
  const [selection, setSelection] = useState<DirectorySelection | null>(null)
  const [finder, setFinder] = useState<FolderChoice | null>(null)
  const [finderBusy, setFinderBusy] = useState(false)
  const [error, setError] = useState('')
  const mountedRef = useRef(true)
  useEffect(() => {
    mountedRef.current = true
    return () => { mountedRef.current = false }
  }, [])
  const plan = state.status === 'ready' ? state.value : null
  // While another place is being picked, the footer says where it goes.
  const target = plan && choosing && selection ? `${selection.displayPath}/${plan.project}` : ''

  const pickFinder = () => {
    if (finderBusy) return
    setFinderBusy(true)
    api.chooseProjectFolder(profileId).then(picked => {
      if (!mountedRef.current || !picked) return
      setFinder(picked)
      setSelection({ path: picked.path, displayPath: picked.path })
    }, (e: unknown) => { if (mountedRef.current) setError(errorMessage(e)) })
      .finally(() => { if (mountedRef.current) setFinderBusy(false) })
  }
  // A folder picked in Finder has its token already; one picked here is checked now.
  const parentToken = async (picked: DirectorySelection) => {
    if (finder && finder.path === picked.path) {
      setFinder(null)
      return finder.token
    }
    return (await api.chooseHostDir(profileId, picked.path)).token
  }

  const save = async () => {
    if (!plan || saving || (choosing && !selection)) return
    onSavingChange(true)
    setError('')
    try {
      const parent = choosing && selection ? await parentToken(selection) : null
      if (!mountedRef.current) return
      const projects = await api.saveMachineProject(profileId, path, parent)
      markFirstCopy(profileId, plan.project)
      if (!mountedRef.current) return
      onSavingChange(false)
      onSaved(projects, plan.project)
      onClose()
    } catch (e: unknown) {
      if (mountedRef.current) setError(errorMessage(e))
    } finally {
      if (mountedRef.current) onSavingChange(false)
    }
  }

  return (
    <>
      <DialogPanel>
        {plan ? (
          <PlanFields plan={plan} choosing={choosing} error={error} onChoose={setChoosing} onSelect={setSelection}
            finder={{ path: finder?.path ?? null, busy: finderBusy, pick: pickFinder }} />
        ) : state.status === 'error' ? (
          <div className="flex items-center gap-3 text-xs">
            <span className="text-muted-foreground"><VisibleText text={state.message} /></span>
            <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
          </div>
        ) : (
          <RowsSkeleton rows={3} label={t('Loading the folder')} />
        )}
      </DialogPanel>
      <DialogFooter className="sm:items-center">
        <span className="min-w-0 flex-1 truncate font-mono text-2xs text-muted-foreground">
          {target ? <VisibleText text={target} /> : null}
        </span>
        <DialogClose disabled={saving} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
        <Button disabled={!plan || saving || (choosing && !selection)} onClick={() => void save()}>
          {saving ? <Spinner /> : null}
          {t('Save')}
        </Button>
      </DialogFooter>
    </>
  )
}

/** Where it goes in the machine (when it moves) and on this computer. */
function PlanFields({ plan, choosing, error, onChoose, onSelect, finder }: {
  plan: SavePlan
  choosing: boolean
  error: string
  onChoose: (choosing: boolean) => void
  onSelect: (selection: DirectorySelection | null) => void
  /** The system's folder panel: the folder it gave, whether it is open, and how to open it. */
  finder: { path: string | null; busy: boolean; pick: () => void }
}) {
  const labelId = useId()
  const hint = error
    ? <span className="text-destructive-foreground"><VisibleText text={error} /></span>
    : t('A new folder named «{name}». The machine’s files arrive with the first sync.', { name: plan.project })
  return (
    <>
      {plan.movesTo ? (
        <p className="text-xs text-muted-foreground">
          <VisibleText text={t('In the machine it moves to {path} first: only what is there syncs.', { path: plan.movesTo })} />
        </p>
      ) : null}
      {/* Not a <label>: it holds buttons, which would take its words as their name. */}
      <div role="group" aria-labelledby={labelId} className="flex min-w-0 flex-col gap-1.5">
        <span id={labelId} className="text-xs font-medium text-foreground">{t('On this computer')}</span>
        {choosing ? (
          <div className="flex flex-col gap-2">
            <DirectoryPicker open externalPath={finder.path} onSelect={onSelect}
              onPickFinder={finder.pick} finderBusy={finder.busy} />
            <div>
              <InlineButton tone="quiet" onClick={() => { onSelect(null); onChoose(false) }}>
                <span className="text-xs"><VisibleText text={t('Back to {place}', { place: plan.place })} /></span>
              </InlineButton>
            </div>
          </div>
        ) : (
          <div className="flex min-w-0 items-center gap-3">
            <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground">
              <VisibleText text={`${plan.place}/${plan.project}`} />
            </span>
            <InlineButton tone="muted" onClick={() => onChoose(true)}>{t('Another place…')}</InlineButton>
          </div>
        )}
        <span className="text-xs text-muted-foreground">{hint}</span>
      </div>
    </>
  )
}
