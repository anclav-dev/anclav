/* «Add your own» computer tool (ADR 0038): a program, a library folder or an
   SDK folder of this computer that the search did not find. Picked with the
   system's file picker (or typed), named, then enabled for this profile.
   Fixed size: the window keeps its height whatever is chosen. */
import { useEffect, useRef, useState } from 'react'

import { api, type ComputerToolsStatus, type CustomToolKind } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { ChoiceCard } from '~/shared/ui/choice-card'
import {
  Dialog, DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { showError } from '~/shared/ui/error-toast'
import { Input } from '~/shared/ui/input'
import { SettingsField } from '~/shared/ui/settings/settings-layout'
import { Spinner } from '~/shared/ui/spinner'

import { nameFromPath } from './computer-tools-words'

const KINDS: readonly CustomToolKind[] = ['program', 'library', 'sdk']

function kindTitle(kind: CustomToolKind): string {
  switch (kind) {
    case 'program': return t('Program')
    case 'library': return t('Library folder')
    case 'sdk': return t('SDK folder')
  }
}

function kindNote(kind: CustomToolKind): string {
  switch (kind) {
    case 'program': return t('The agent can run it')
    case 'library': return t('Programs can read it, nothing writes to it')
    case 'sdk': return t('Programs build against it, read only')
  }
}

export function AddComputerToolDialog({ open, profileId, onClose, onAdded }: {
  open: boolean
  profileId: string
  onClose: () => void
  onAdded: (next: ComputerToolsStatus) => void
}) {
  const [kind, setKind] = useState<CustomToolKind>('program')
  const [path, setPath] = useState('')
  const [name, setName] = useState('')
  const [picking, setPicking] = useState(false)
  const [adding, setAdding] = useState(false)
  const sessionRef = useRef(0)
  const shownName = name || nameFromPath(path)

  useEffect(() => {
    if (!open) sessionRef.current += 1
    return () => { sessionRef.current += 1 }
  }, [open])

  const reset = () => {
    setKind('program')
    setPath('')
    setName('')
    setPicking(false)
    setAdding(false)
  }

  const close = () => {
    if (adding) return
    sessionRef.current += 1
    reset()
    onClose()
  }

  const pick = () => {
    const session = sessionRef.current
    setPicking(true)
    api.chooseCustomToolPath(kind).then(
      chosen => { if (session === sessionRef.current && chosen) setPath(chosen) },
      (e: unknown) => { if (session === sessionRef.current) showError(e) },
    ).finally(() => { if (session === sessionRef.current) setPicking(false) })
  }

  const add = () => {
    const session = sessionRef.current
    setAdding(true)
    api.addCustomTool(profileId, kind, path.trim(), shownName.trim()).then(
      next => {
        if (session !== sessionRef.current) return
        onAdded(next)
        sessionRef.current += 1
        reset()
        onClose()
      },
      (e: unknown) => { if (session === sessionRef.current) showError(e) },
    ).finally(() => { if (session === sessionRef.current) setAdding(false) })
  }

  return (
    <Dialog open={open} onOpenChange={o => { if (!o) close() }}>
      <DialogPopup className="max-w-dialog-md dialog-h-sm" fixedHeight showCloseButton={!adding}>
        <DialogHeader>
          <DialogTitle>{t('Add your own tool')}</DialogTitle>
        </DialogHeader>
        <DialogPanel>
          <div role="radiogroup" aria-label={t('What it is')} className="grid grid-cols-3 gap-2">
            {KINDS.map(k => (
              <ChoiceCard key={k} role="radio" aria-checked={kind === k} chosen={kind === k} size="compact"
                title={kindTitle(k)} description={kindNote(k)} onClick={() => setKind(k)} />
            ))}
          </div>
          <SettingsField label={kind === 'program' ? t('Program') : t('Folder')}>
            <div className="flex items-center gap-2">
              <Input font="mono" spellCheck={false} className="flex-1" value={path}
                placeholder={kind === 'program' ? '/opt/tools/bin/packer' : '/opt/sdks/vendor'}
                onChange={e => setPath(e.currentTarget.value)} />
              <Button variant="outline" aria-label={t('Choose…')} disabled={picking} onClick={pick}>
                {picking ? <Spinner /> : null}
                {t('Choose…')}
              </Button>
            </div>
          </SettingsField>
          <SettingsField label={t('Name')} hint={t('What the agent calls it')}>
            <Input font="mono" spellCheck={false} value={name} placeholder={nameFromPath(path) || 'packer'}
              onChange={e => setName(e.currentTarget.value)} />
          </SettingsField>
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" disabled={adding} />}>{t('Cancel')}</DialogClose>
          <Button disabled={adding || !path.trim() || !shownName.trim()} onClick={add}>
            {adding ? <Spinner /> : null}
            {t('Add')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}
