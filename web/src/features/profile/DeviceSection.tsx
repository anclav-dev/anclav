/* The profile's isolated device identity: what its machine reports about itself.
   Above it, read-only, what programs in the machine see of its size:
   the real cores, memory and disk, set on the Resources tab. Names
   are edited here and saved at once (when the field is left); the identifiers
   are drawn, never typed. An own CPU identity is offered beside the catalog's
   models. «New device» at the top draws the whole machine anew (asked
   first). A running machine applies a change on its next start (the header
   says when one waits). */
import { useState, type ReactNode } from 'react'
import {
  BinaryIcon, ChevronDownIcon, ClockIcon, CpuIcon, FingerprintIcon, GaugeIcon, LanguagesIcon, MonitorIcon, ServerIcon,
  ShuffleIcon, UserRoundIcon,
} from 'lucide-react'

import { api, errorMessage, type DeviceChange, type ProfileDetail } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { useLoad } from '~/shared/lib/use-load'
import { findingText } from '~/shared/profile-words'
import { sizeWords } from '~/shared/size-words'
import { Button, InlineButton } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { ConfirmDialog } from '~/shared/ui/confirm-dialog'
import { Input } from '~/shared/ui/input'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { SettingsRow, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SearchSelect } from '~/shared/ui/search-select'
import { Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { showError } from '~/shared/ui/error-toast'
import { VisibleText } from '~/shared/ui/visible-text'

import { SEP } from './overview-words'
import { SummaryRow } from '~/shared/ui/summary-row'
import { Hint } from '~/shared/ui/hint'


/** What a saved name leaves under its field: why it was refused, or what it
 *  gives away. */
type Note = { text: string; tone: 'error' | 'warning' }


function loadErrorNote(state: { status: string; message?: string }) {
  return state.status === 'error'
    ? <span role="alert" className="text-xs text-destructive-foreground"><VisibleText text={state.message ?? ''} /></span>
    : undefined
}

export function DeviceSection({ profile, onChange, onResources, hideTitle = false }: {
  profile: ProfileDetail
  onChange: (p: ProfileDetail) => void
  /** Opens the Resources tab, where the real limits are set. */
  onResources: () => void
  /** Suppress the section title when a parent `ModuleDetailHeader` already names it. */
  hideTitle?: boolean
}) {
  const d = profile.device
  const models = useLoad(() => api.cpuModels(), 'cpu-models')
  const choices = useLoad(() => api.deviceChoices(), 'device-choices')
  const [drawing, setDrawing] = useState(false)
  const [advancedOpen, setAdvancedOpen] = useState(false)
  // A new device is another machine to whatever saw this one: asked first.
  const [asking, setAsking] = useState(false)

  /** Saves a change from a list; a refusal is told in a toast. */
  const save = (change: DeviceChange) => {
    api.updateDevice(profile.id, change).then(onChange, (e: unknown) => showError(e))
  }
  /** Saves a typed value; the reason when the core refused it, or what of this
   *  computer the saved name shows, under the field. */
  const saveTyped = (change: DeviceChange): Promise<Note | null> =>
    api.updateDevice(profile.id, change).then(
      p => {
        onChange(p)
        const shown = p.namesHost?.map(findingText).join('; ')
        return shown ? { text: shown, tone: 'warning' } : null
      },
      (e: unknown) => ({ text: errorMessage(e), tone: 'error' }),
    )
  const newDevice = () => {
    setDrawing(true)
    api.newDevice(profile.id)
      .then(onChange, (e: unknown) => showError(e))
      .finally(() => setDrawing(false))
  }
  const model = models.state.status === 'ready' ? models.state.value.find(m => m.key === d.cpu) : undefined

  return (
    <SettingsSection title={hideTitle ? undefined : t('Device')} icon={hideTitle ? undefined : <MonitorIcon aria-hidden />}
      headerAction={
        <Hint wrap text={t('Make up a new name, user, processor and serial numbers; applies on next start')}>
          <Button size="xs" variant="outline" disabled={drawing} onClick={() => setAsking(true)}>
            {drawing ? <Spinner /> : <ShuffleIcon aria-hidden />}
            {t('New device')}
          </Button>
        </Hint>
      }>
      <SummaryRow icon={<GaugeIcon />} title={t('Programs see')}
        summary={[
          tn(profile.resources.cores, { one: '{n} core', other: '{n} cores' }),
          sizeWords(profile.resources.memoryMib),
          sizeWords(profile.resources.diskMib),
        ].join(SEP)}
        control={(
          <Hint text={t('The real cores, memory and disk are set in Resources')}>
            <InlineButton tone="muted" onClick={onResources}>{t('Change in Resources')}</InlineButton>
          </Hint>
        )} />
      <SettingsRow title={t('Computer name')} icon={<ServerIcon />}
        control={<TypedField label={t('Computer name')} value={d.hostname} onSave={hostname => saveTyped({ hostname })} />} />
      <SettingsRow title={t('User')} icon={<UserRoundIcon />}
        control={<TypedField label={t('User')} value={d.user} onSave={user => saveTyped({ user })} />} />
      <SettingsRow
        title={t('CPU')}
        icon={<CpuIcon />}
        description={t('The processor programs in the machine see: a real server or board model.')}
        status={loadErrorNote(models.state)}
        control={
          models.state.status === 'ready' ? (
            <OptionSelect label={t('CPU')} className="w-48" value={d.cpu} onChange={cpu => save({ cpu })}
              options={models.state.value.map(m => ({ value: m.key, label: m.name, hint: m.seenIn }))} />
          ) : models.state.status === 'error' ? (
            <Button size="xs" variant="outline" onClick={models.reload}>{t('Retry')}</Button>
          ) : (
            <Skeleton shape="control" className="h-7 w-48" />
          )
        }
      />
      <SettingsRow title={t('Time zone')} icon={<ClockIcon />} status={loadErrorNote(choices.state)}
        control={choices.state.status === 'ready' ? (
          <SearchSelect label={t('Time zone')} className="w-64" value={d.timezone} empty={t('No such time zone')}
            options={choices.state.value.zones} onChange={timezone => save({ timezone })} />
        ) : choices.state.status === 'error' ? (
          <Button size="xs" variant="outline" onClick={choices.reload}>{t('Retry')}</Button>
        ) : <Skeleton shape="control" className="h-7 w-64" />} />
      <SettingsRow title={t('Language')} icon={<LanguagesIcon />} status={loadErrorNote(choices.state)}
        control={choices.state.status === 'ready' ? (
          <SearchSelect label={t('Language')} className="w-64" value={d.locale} empty={t('No such language')}
            options={choices.state.value.locales} onChange={locale => save({ locale })} />
        ) : choices.state.status === 'error' ? (
          <Button size="xs" variant="outline" onClick={choices.reload}>{t('Retry')}</Button>
        ) : <Skeleton shape="control" className="h-7 w-64" />} />
      <AdvancedIdentifiers open={advancedOpen} onOpenChange={setAdvancedOpen} device={d} modelMidr={model?.midr} saveTyped={saveTyped} />
      <ConfirmDialog open={asking} title={t('Make a new device?')} action={t('Generate')}
        onClose={() => setAsking(false)} onConfirm={newDevice}>
        <span className="block">{t('Computer name, user, CPU model, MAC, machine-id and serials change; the limits in Resources stay.')}</span>
        <span className="mt-2 block">{t('It applies at the next start. Sites may take it for a new device and ask you to sign in again.')}</span>
        <span className="mt-2 block">{t('Your own Hardware ID, time zone and language are kept.')}</span>
      </ConfirmDialog>
    </SettingsSection>
  )
}

function AdvancedIdentifiers({ open, onOpenChange, device: d, modelMidr, saveTyped }: {
  open: boolean
  onOpenChange: (next: boolean) => void
  device: ProfileDetail['device']
  modelMidr?: string
  saveTyped: (change: DeviceChange) => Promise<Note | null>
}) {
  return (
    <Collapsible open={open} onOpenChange={onOpenChange} className="overflow-clip last:rounded-b-lg">
      <ListRowButton
        flush
        aria-expanded={open}
        leading={<FingerprintIcon aria-hidden className="size-4 text-muted-foreground" />}
        label={t('Advanced identifiers')}
        description={t('Hardware ID, MAC address, machine-id, and disk serial')}
        trailing={(
          <ChevronDownIcon aria-hidden className={cn(
            'size-4 text-muted-foreground transition-transform duration-hover ease-out motion-reduce:transition-none',
            open && 'rotate-180',
          )} />
        )}
        onClick={() => onOpenChange(!open)}
      />
      <CollapsiblePanel>
        <SettingsGroup variant="fold">
          <SettingsRow title={t('Hardware ID')} icon={<BinaryIcon />}
            description={t('Hardware ID code programs read as the processor’s. Empty: the model’s own.')}
            control={<TypedField label={t('Hardware ID')} value={d.midr ?? ''} placeholder={modelMidr} empty
              onSave={midr => saveTyped({ midr })} />} />
          <SettingsRow title={t('Identifiers')} icon={<FingerprintIcon />}
            description={t('MAC address, machine-id and disk serial, drawn for this profile.')}>
            <dl className="grid grid-cols-[auto_1fr] gap-x-6 gap-y-1 ps-6 pt-2 pb-2 text-xs">
              <Id label={t('MAC')}>{d.mac}</Id>
              <Id label="machine-id">{d.machineId}</Id>
              <Id label={t('Disk serial')}>{d.diskSerial}</Id>
            </dl>
          </SettingsRow>
        </SettingsGroup>
      </CollapsiblePanel>
    </Collapsible>
  )
}

/** A value saved when the field is left or Return is pressed; Esc puts it back.
 *  A value the core refuses is not left in the field as if it were saved: the
 *  field shows the saved one again, and under it what was typed and why it was
 *  refused. One saved with a caveat shows it there too. `empty`: an empty
 *  field is a value too (the default back). */
function TypedField({ label, value, placeholder, empty, onSave }: {
  label: string
  value: string
  placeholder?: string
  empty?: boolean
  onSave: (v: string) => Promise<Note | null>
}) {
  const [text, setText] = useState(value)
  const [shown, setShown] = useState(value)
  const [note, setNote] = useState<Note | null>(null)
  // A new value from the core (a save, another profile) replaces what is typed.
  if (shown !== value) {
    setShown(value)
    setText(value)
    if (note?.tone === 'error') setNote(null)
  }
  const commit = () => {
    const next = text.trim()
    if ((next || empty) && next !== value) {
      void onSave(next).then(note => {
        if (note?.tone === 'error') {
          setText(value)
          setNote({ ...note, text: t('«{value}» was not saved: {reason}', { value: next, reason: note.text }) })
        } else setNote(note)
      })
    }
    else {
      setText(value)
      if (note?.tone === 'error') setNote(null)
    }
  }
  return (
    <div className="flex w-64 flex-col gap-1">
      <Input font="mono" spellCheck={false} aria-label={label} value={text} placeholder={placeholder}
        onChange={e => setText(e.currentTarget.value)} onBlur={commit}
        onKeyDown={e => {
          if (e.key === 'Enter') e.currentTarget.blur()
          if (e.key === 'Escape') {
            e.preventDefault()
            setText(value)
            setNote(null)
          }
        }} />
      {note ? (
        <span role={note.tone === 'error' ? 'alert' : 'status'}
          className={note.tone === 'error' ? 'text-xs text-destructive-foreground' : 'text-xs text-warning-foreground'}>
          {note.text}
        </span>
      ) : null}
    </div>
  )
}

function Id({ label, children }: { label: string; children: ReactNode }) {
  return (
    <>
      <dt className="text-muted-foreground">{label}</dt>
      <dd className="font-mono text-foreground tabular-nums select-text">{children}</dd>
    </>
  )
}
