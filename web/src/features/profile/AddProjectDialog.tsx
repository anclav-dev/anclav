/* Adding a project: seamless in-app directory picker (with Finder fallback),
   editable name in the machine, and optional ignore rules. */
import { useState } from 'react'

import { api, errorMessage, type FolderChoice, type ProjectView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Input } from '~/shared/ui/input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { DirectoryPicker, type DirectorySelection } from './DirectoryPicker'
import { suggestProjectName } from './directory-picker-model'
import { splitPatterns } from './project-words'

export function AddProjectDialog({ profileId, open, onClose, onAdded }: {
  profileId: string
  open: boolean
  onClose: () => void
  onAdded: (projects: ProjectView[]) => void
}) {
  const [selection, setSelection] = useState<DirectorySelection | null>(null)
  const [finderChoice, setFinderChoice] = useState<FolderChoice | null>(null)
  const [finderBusy, setFinderBusy] = useState(false)
  const [name, setName] = useState('')
  const [nameEdited, setNameEdited] = useState(false)
  const [ignore, setIgnore] = useState('')
  const [showSkip, setShowSkip] = useState(false)
  const [error, setError] = useState('')
  const [adding, setAdding] = useState(false)
  const [wasOpen, setWasOpen] = useState(false)

  if (open !== wasOpen) {
    setWasOpen(open)
    if (open) {
      setSelection(null)
      setFinderChoice(null)
      setName('')
      setNameEdited(false)
      setIgnore('')
      setShowSkip(false)
      setError('')
    }
  }

  const handleSelect = (next: DirectorySelection | null) => {
    setSelection(next)
    setError('')
    const keepFinder = Boolean(finderChoice && next && finderChoice.path === next.path)
    if (!keepFinder) setFinderChoice(null)
    if (next && !nameEdited && !keepFinder) setName(suggestProjectName(next.path))
  }

  const pickFinder = () => {
    if (finderBusy) return
    setFinderBusy(true)
    setError('')
    api.chooseProjectFolder(profileId).then(picked => {
      if (!picked) return
      setFinderChoice(picked)
      setSelection({ path: picked.path, displayPath: picked.path })
      setName(picked.name)
      setNameEdited(false)
    }, (e: unknown) => setError(errorMessage(e))).finally(() => setFinderBusy(false))
  }

  const add = async () => {
    if (!selection || adding) return
    setAdding(true)
    setError('')
    try {
      const usingFinder = Boolean(finderChoice && finderChoice.path === selection.path)
      const choice = usingFinder && finderChoice
        ? finderChoice
        : await api.chooseHostDir(profileId, selection.path)
      // A Finder token is consumed once by `addProject`: clear it before the
      // call so retrying after a validation error mints a fresh token.
      if (usingFinder) setFinderChoice(null)
      const projects = await api.addProject(profileId, choice.token, name.trim(), splitPatterns(ignore))
      onAdded(projects)
      onClose()
    } catch (e: unknown) {
      setError(errorMessage(e))
    } finally {
      setAdding(false)
    }
  }

  return (
    <Dialog open={open} onOpenChange={next => { if (!next) onClose() }}>
      <DialogPopup className="max-w-dialog-md">
        <DialogHeader>
          <DialogTitle>{t('Add project')}</DialogTitle>
          <DialogDescription>
            {t('Kept in sync with ~/work/{name} in the machine while it runs.', { name: name.trim() || '…' })}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          <DirectoryPicker open={open} externalPath={finderChoice?.path ?? null} onSelect={handleSelect}
            onPickFinder={pickFinder} finderBusy={finderBusy} />
          <ProjectFields name={name} ignore={ignore} showSkip={showSkip} error={error}
            onName={v => { setName(v); setNameEdited(true) }} onIgnore={setIgnore}
            onShowSkip={() => setShowSkip(true)} onSubmit={() => void add()} />
        </DialogPanel>
        <DialogFooter className="sm:items-center">
          <span className="min-w-0 flex-1 truncate font-mono text-2xs text-muted-foreground">
            {selection ? <VisibleText text={selection.displayPath} /> : null}
          </span>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={!selection || adding} onClick={() => void add()}>
            {adding ? <Spinner /> : null}
            {t('Add project')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

function ProjectFields({ name, ignore, showSkip, error, onName, onIgnore, onShowSkip, onSubmit }: {
  name: string
  ignore: string
  showSkip: boolean
  error: string
  onName: (value: string) => void
  onIgnore: (value: string) => void
  onShowSkip: () => void
  onSubmit: () => void
}) {
  return (
    <>
      <SettingsField
        label={t('Name in the machine')}
        hint={error ? <span className="text-destructive-foreground">{error}</span> : t('This name is visible inside the machine.')}
      >
        <Input size="compact" font="mono" spellCheck={false} value={name} aria-invalid={error ? true : undefined}
          onChange={e => onName(e.currentTarget.value)}
          onKeyDown={e => { if (e.key === 'Enter') onSubmit() }} />
      </SettingsField>
      {showSkip ? (
        <SettingsField
          label={t('Also skip')}
          hint={t('Names, *.ext or prefix*, separated by spaces. Build outputs and system files are skipped anyway.')}
        >
          <Input size="compact" font="mono" spellCheck={false} placeholder="*.log dist" value={ignore}
            onChange={e => onIgnore(e.currentTarget.value)}
            onKeyDown={e => { if (e.key === 'Enter') onSubmit() }} />
        </SettingsField>
      ) : (
        <div>
          <InlineButton tone="quiet" onClick={onShowSkip}>
            <span className="text-xs">{t('Also skip…')}</span>
          </InlineButton>
        </div>
      )}
    </>
  )
}
