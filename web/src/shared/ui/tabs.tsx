/* `Tabs`: views of one card or page, one at a time (docs/DESIGN.md §1).
   An underlined strip: 32 px tabs with 14 px text, the inactive ones quiet,
   the active one in the foreground colour with a 2 px line under it on the
   strip's border; a count after the label in `TabsCount`. Base UI gives
   the roles, the ids that tie a tab to its panel and the keys (arrows,
   Home, End). Hover — the text steps up; the shared focus ring.

   `look="chip"` is the dense strip inside a block or a panel header (the
   participants of a comparison, a source-control view): 24 px chips with
   12 px text, the active one on `bg-accent`.

       <Tabs value={tab} onValueChange={setTab}>
         <TabsList aria-label="…">
           <TabsTab value="a">{label} <TabsCount>{count}</TabsCount></TabsTab>
         </TabsList>
         <TabsPanel value="a">…</TabsPanel>
       </Tabs>

   `className` on the parts is for layout only (margins, width). */
import { Tabs as TabsPrimitive } from '@base-ui/react/tabs'
import { createContext, use, type ComponentProps, type ReactNode } from 'react'

const join = (...parts: (string | false | undefined)[]) => parts.filter(Boolean).join(' ')
const FOCUS = 'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring focus-visible:ring-offset-1 focus-visible:ring-offset-background'

export type TabsLook = 'underline' | 'chip' | 'header'
const LookContext = createContext<TabsLook>('underline')

/* The list is positioned: Base UI scrolls the open tab into view by its
   offset from the nearest positioned box, which must be the list itself. */
const LIST: Record<TabsLook, string> = {
  underline: 'relative flex min-w-0 flex-wrap items-end gap-1 border-b border-border/60',
  chip: 'relative flex min-w-0 items-center gap-1',
  header: 'relative flex h-10 min-w-0 items-stretch gap-1 overflow-x-auto [scrollbar-width:none] [&::-webkit-scrollbar]:hidden',
}
const TAB: Record<TabsLook, string> = {
  underline: join(
    '-mb-px flex h-8 min-w-0 cursor-pointer items-center gap-1.5 border-b border-transparent px-2.5 text-sm text-muted-foreground',
    'any-hover:hover:text-foreground data-active:border-foreground data-active:font-medium data-active:text-foreground'),
  chip: join(
    'flex h-6 min-w-0 shrink-0 cursor-pointer items-center gap-1.5 rounded-md px-2 text-xs text-muted-foreground',
    'any-hover:hover:bg-accent/60 any-hover:hover:text-foreground data-active:bg-accent data-active:text-foreground'),
  header: join(
    '-mb-px flex h-10 min-w-0 shrink-0 cursor-pointer items-center gap-1.5 border-b border-transparent px-2 text-xs text-muted-foreground',
    'any-hover:hover:text-foreground data-active:border-foreground data-active:font-medium data-active:text-foreground'),
}

export function Tabs<Value extends string>({ value, onValueChange, look = 'underline', className, children }: {
  value: Value
  onValueChange: (value: Value) => void
  look?: TabsLook
  className?: string
  children: ReactNode
}) {
  return (
    <TabsPrimitive.Root data-slot="tabs" data-look={look} value={value} className={className}
      onValueChange={next => { if (typeof next === 'string') onValueChange(next as Value) }}>
      <LookContext value={look}>{children}</LookContext>
    </TabsPrimitive.Root>
  )
}

export function TabsList({ className, ...props }: ComponentProps<typeof TabsPrimitive.List>) {
  const look = use(LookContext)
  return (
    <TabsPrimitive.List data-slot="tabs-list"
      className={join(LIST[look], typeof className === 'string' && className)}
      {...props} />
  )
}

export function TabsTab({ className, ...props }: ComponentProps<typeof TabsPrimitive.Tab>) {
  return (
    <TabsPrimitive.Tab data-slot="tabs-tab"
      className={join(TAB[use(LookContext)], 'transition-colors duration-hover ease-out',
        'data-disabled:cursor-not-allowed data-disabled:opacity-64',
        FOCUS, typeof className === 'string' && className)}
      {...props} />
  )
}

/** A count or a short note after a tab's label. */
export function TabsCount({ className, ...props }: ComponentProps<'span'>) {
  return <span data-slot="tabs-count" className={join('truncate text-2xs font-normal text-muted-foreground tabular-nums', className)} {...props} />
}

/** The panel leaving is hidden at once (`data-ending-style`): Base UI removes
 *  it only on the next frame, and both panels would show in the meantime (a
 *  window that is not painted never gets that frame at all). */
export function TabsPanel({ className, ...props }: ComponentProps<typeof TabsPrimitive.Panel>) {
  return (
    <TabsPrimitive.Panel data-slot="tabs-panel"
      className={join('min-w-0 rounded-lg animate-section-in motion-reduce:animate-none data-ending-style:hidden', FOCUS, typeof className === 'string' && className)}
      {...props} />
  )
}
