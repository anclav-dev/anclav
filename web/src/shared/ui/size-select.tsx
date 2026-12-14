/* A size chosen from a list of the usual steps, or typed: the list ends with
   «Custom value…», which turns it into a field (Return or leaving the field
   saves it, Esc puts the list back). The field opens with the current number
   selected, so typing replaces it. A memory or disk size is typed in MB or GB:
   the unit at the end of the field is a button that switches it (converting
   the number), and a unit written after the number («1536 MB», «2G») sets it.
   What the core refuses is not kept as if saved: the reason shows under the
   field and the typed text stays to be corrected; under it, until then, the
   range. */
import { useState, type ReactNode } from 'react'

import { errorMessage } from '~/shared/api'
import { t } from '~/shared/i18n'
import { InputGroup, InputGroupAddon, InputGroupButton, InputGroupInput } from '~/shared/ui/input-group'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { detectUnit, inUnit, naturalUnit, parseCount, parseSizeInput, sizeWords, unitLabel } from '~/shared/size-words'

const CUSTOM = 'custom'

/** What the field takes: a whole number up to `max` (cores), or a size in MiB
 *  between `min` and `max`, typed in MB or GB. */
export type CustomField =
  | { kind: 'count'; unit: string; max: number }
  | { kind: 'size'; min: number; max: number }

type FieldProps = {
  label: string
  value: number
  invalid: boolean
  /** The text changed: an old refusal no longer applies. */
  onEdit: () => void
  /** The text is not a value. */
  onError: (reason: string) => void
  onCommit: (value: number) => void
  onCancel: () => void
}

/** The box: leaving it (not moving inside it) saves, Return leaves it. */
function FieldBox({ label, text, invalid, onChange, onCommit, onCancel, children }: {
  label: string
  text: string
  invalid: boolean
  onChange: (text: string) => void
  onCommit: () => void
  onCancel: () => void
  children: ReactNode
}) {
  return (
    <InputGroup onBlur={e => { if (!e.currentTarget.contains(e.relatedTarget as Node | null)) onCommit() }}>
      <InputGroupInput autoFocus inputMode="decimal" autoComplete="off" spellCheck={false}
        aria-label={label} aria-invalid={invalid ? true : undefined} value={text}
        onChange={e => onChange(e.currentTarget.value)}
        onFocus={e => e.currentTarget.select()}
        onKeyDown={e => {
          if (e.key === 'Enter') e.currentTarget.blur()
          if (e.key === 'Escape') onCancel()
        }} />
      <InputGroupAddon align="inline-end">{children}</InputGroupAddon>
    </InputGroup>
  )
}

function CountField({ unit, ...field }: FieldProps & { unit: string }) {
  const [text, setText] = useState(String(field.value))
  return (
    <FieldBox label={field.label} text={text} invalid={field.invalid} onCancel={field.onCancel}
      onChange={next => { setText(next); field.onEdit() }}
      onCommit={() => {
        const parsed = parseCount(text)
        if (typeof parsed === 'string') field.onError(parsed)
        else field.onCommit(parsed)
      }}>
      {unit}
    </FieldBox>
  )
}

function SizeField(field: FieldProps) {
  const [unit, setUnit] = useState(() => naturalUnit(field.value))
  const [text, setText] = useState(() => inUnit(field.value, naturalUnit(field.value)))
  const change = (next: string) => {
    setText(next)
    field.onEdit()
    // A unit written after the number is the unit.
    const written = detectUnit(next)
    if (written) setUnit(written)
  }
  const commit = () => {
    const parsed = parseSizeInput(text, unit)
    if (typeof parsed === 'string') return field.onError(parsed)
    setUnit(parsed.unit)
    setText(inUnit(parsed.mib, parsed.unit))
    field.onCommit(parsed.mib)
  }
  // The other unit, the same size: 64 GB becomes 65536 MB.
  const flip = () => {
    const parsed = parseSizeInput(text, unit)
    const next = (typeof parsed === 'string' ? unit : parsed.unit) === 'gb' ? 'mb' : 'gb'
    setUnit(next)
    if (typeof parsed !== 'string') setText(inUnit(parsed.mib, next))
    field.onEdit()
  }
  return (
    <FieldBox label={field.label} text={text} invalid={field.invalid} onChange={change} onCommit={commit}
      onCancel={field.onCancel}>
      <InputGroupButton aria-label={t('Unit: {unit}', { unit: unitLabel(unit) })} onClick={flip}>
        {unitLabel(unit)}
      </InputGroupButton>
    </FieldBox>
  )
}

export function SizeSelect({ label, value, options, field, onSave }: {
  label: string
  /** The size now, in the stored unit. */
  value: number
  options: SelectOption<string>[]
  field: CustomField
  /** Saves a size; rejects with the core's refusal. */
  onSave: (value: number) => Promise<unknown>
}) {
  const [typing, setTyping] = useState(false)
  const [reason, setReason] = useState<string | null>(null)

  const [min, max] = field.kind === 'size' ? [field.min, field.max] : [1, field.max]
  const words = (n: number) => field.kind === 'size' ? sizeWords(n) : String(n)
  const close = () => { setTyping(false); setReason(null) }
  // Out of the range is said here, short; the core's refusal stays for the rest.
  const commit = (next: number) => {
    if (next === value) return close()
    if (next < min) return setReason(t('At least {min}', { min: words(min) }))
    if (next > max) return setReason(t('At most {max}', { max: words(max) }))
    void onSave(next).then(close, (e: unknown) => setReason(errorMessage(e)))
  }
  const shared: FieldProps = {
    label, value, invalid: reason !== null,
    onEdit: () => setReason(null), onError: setReason, onCommit: commit, onCancel: close,
  }
  const range = t('From {min} to {max}', { min: words(min), max: words(max) })

  return (
    <div className="flex w-48 flex-col gap-1">
      {typing ? (
        field.kind === 'size' ? <SizeField {...shared} /> : <CountField {...shared} unit={field.unit} />
      ) : (
        <OptionSelect label={label} className="w-full" value={String(value)}
          options={[...options, { value: CUSTOM, label: t('Custom value…') }]}
          onChange={v => {
            if (v === CUSTOM) { setReason(null); setTyping(true) }
            else void onSave(Number(v)).then(close, (e: unknown) => setReason(errorMessage(e)))
          }} />
      )}
      {reason
        ? <span role="alert" className="text-xs text-destructive-foreground">{reason}</span>
        : typing ? <span className="text-xs text-muted-foreground">{range}</span> : null}
    </div>
  )
}
