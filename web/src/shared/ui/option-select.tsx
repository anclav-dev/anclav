/* A choice from a list (veil's `OptionSelect`): T3's dropdown (`ui/select`)
   with ready labels — the control of a settings row. An empty value
   («— choose —») is an ordinary item with the value `''`. */
import { Fragment, type ReactNode } from 'react'
import { TriangleAlertIcon } from 'lucide-react'
import {
  Select, SelectGroup, SelectGroupLabel, SelectItem, SelectPopup, SelectSeparator, SelectTrigger, SelectValue,
} from '~/shared/ui/select'
import { VisibleText } from '~/shared/ui/visible-text'
import { cn } from '~/shared/lib/cn'
import { withHint } from '~/shared/ui/hint'

/** `icon` — an icon before the label. */
export type SelectOption<T extends string> = { value: T; label: string; icon?: ReactNode
  /** Optional section heading when separating distinct groups of options. */
  group?: string
  /** Optional muted secondary mono detail shown right after the label (e.g. proxy endpoint). */
  detail?: string
  /** The label in its own font — a font choice is visible right in the list. */
  font?: string
  /** Offered but not choosable now (the reason is in the row's text). */
  disabled?: boolean
  /** Allowed, but with a cost the row says: a yellow warning icon after the
   *  label (docs/DESIGN.md §6: yellow only on icons that report a problem). */
  warning?: boolean
  /** Optional subtle trailing badge rendered after the label (e.g. Beta). */
  badge?: ReactNode
  /** Optional trigger-only caption (keeps the dropdown list label clean). */
  triggerLabel?: string
  /** Draws a hairline divider above this option in the list. */
  separatorBefore?: boolean
  /** A quiet line under the label in the list only (why it cannot be
   *  chosen): the list keeps a bounded width, the line wraps and ends with
   *  an ellipsis past two lines. */
  hint?: string
  /** What choosing it does, as a hover hint beside the list (§15). */
  tip?: string }

function OptionIcon({ icon }: { icon: ReactNode }) {
  return (
    <span aria-hidden="true" className="inline-flex shrink-0 items-center text-muted-foreground [&>svg]:size-3.5">
      {icon}
    </span>
  )
}

function OptionLabel({ option }: {
  option: { label: string; icon?: ReactNode; detail?: string; font?: string; warning?: boolean; badge?: ReactNode }
}) {
  if (option.font) {
    return <span style={{ fontFamily: option.font }}><VisibleText text={option.label} /></span>
  }
  if (option.warning || option.badge || option.detail || option.icon) {
    return (
      <span className="flex min-w-0 items-center gap-2">
        {option.icon ? <OptionIcon icon={option.icon} /> : null}
        <span className="min-w-0 truncate"><VisibleText text={option.label} /></span>
        {option.detail ? (
          <span className="min-w-0 shrink truncate font-mono text-xs text-muted-foreground">
            <VisibleText text={option.detail} />
          </span>
        ) : null}
        {option.badge ? <span aria-hidden="true" className="inline-flex shrink-0">{option.badge}</span> : null}
        {option.warning ? <TriangleAlertIcon aria-hidden className="size-3.5 shrink-0 text-warning-foreground" /> : null}
      </span>
    )
  }
  return <VisibleText text={option.label} />
}

function ListLabel({ option }: { option: SelectOption<string> }) {
  if (!option.hint) return <OptionLabel option={option} />
  return (
    <span className="flex min-w-0 flex-col py-0.5">
      <OptionLabel option={option} />
      <span className={cn('line-clamp-2 text-muted-foreground text-xs', option.icon ? 'ps-6' : '')}>{option.hint}</span>
    </span>
  )
}

const TIP = { side: 'inline-end', align: 'center' } as const

type OptionRun<T extends string> = { group?: string; items: SelectOption<T>[] }

function groupOptions<T extends string>(options: readonly SelectOption<T>[]): OptionRun<T>[] {
  const runs: OptionRun<T>[] = []
  for (const option of options) {
    const group = option.group || undefined
    const last = runs[runs.length - 1]
    if (last && last.group === group) last.items.push(option)
    else runs.push({ group, items: [option] })
  }
  return runs
}

export function OptionSelect<T extends string>({ value, options, onChange, label, className, disabled }: {
  value: T
  options: readonly SelectOption<T>[]
  onChange: (value: T) => void
  /** The list name for a screen reader: there is no label above it in
   *  the row. */
  label: string
  className?: string
  /** Anclav: a row whose setting does not exist yet shows its list, closed. */
  disabled?: boolean
}) {
  const runs = groupOptions(options)
  return (
    <Select value={value} items={options as SelectOption<T>[]} disabled={disabled}
      onValueChange={next => { if (typeof next === 'string') onChange(next as T) }}>
      <SelectTrigger aria-label={label} className={cn('w-full', className)}>
        <SelectValue>{(v: T) => { const o = options.find(x => x.value === v); return o ? <OptionLabel option={o.triggerLabel ? { ...o, label: o.triggerLabel } : o} /> : null }}</SelectValue>
      </SelectTrigger>
      <SelectPopup className={options.some(o => o.hint) ? 'max-w-dialog-sm' : undefined}>
        {runs.map((run, idx) => (
          <Fragment key={run.group ? `group:${run.group}:${idx}` : `ungrouped:${idx}`}>
            {idx > 0 ? <SelectSeparator /> : null}
            {run.group ? (
              <SelectGroup>
                <SelectGroupLabel>{run.group}</SelectGroupLabel>
                {run.items.map(o => (
                  <Fragment key={o.value}>
                    {withHint(<SelectItem value={o.value} disabled={o.disabled}><ListLabel option={o} /></SelectItem>, o.tip, TIP)}
                  </Fragment>
                ))}
              </SelectGroup>
            ) : (
              run.items.map(o => (
                <Fragment key={o.value}>
                  {o.separatorBefore ? <SelectSeparator /> : null}
                  {withHint(<SelectItem value={o.value} disabled={o.disabled}><ListLabel option={o} /></SelectItem>, o.tip, TIP)}
                </Fragment>
              ))
            )}
          </Fragment>
        ))}
      </SelectPopup>
    </Select>
  )
}
