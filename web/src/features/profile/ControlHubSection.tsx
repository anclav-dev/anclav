/* Shared collapsible section wrapper for Control Hub blocks (Resources,
   Browser, Projects, Connected modules) with persisted collapsed state,
   Geist disclosure animation, inline collapsed summary, and persistent
   right-hand header action. */
import { useState, type ComponentPropsWithoutRef, type ReactNode } from 'react'
import { ChevronRightIcon } from 'lucide-react'

import { cn } from '~/shared/lib/cn'
import { readStored, writeStored, type StoredKey } from '~/shared/storage'
import { Button } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'

export function ControlHubSection({
  title,
  storageKey,
  toggleDataAttr,
  summary,
  summaryDataAttr,
  headerAction,
  grouped = false,
  afterGroup,
  children,
  className,
  ...sectionProps
}: Omit<ComponentPropsWithoutRef<'section'>, 'title'> & {
  title: string
  storageKey: StoredKey
  toggleDataAttr?: 'data-metrics-toggle'
  summary?: ReactNode
  summaryDataAttr?: 'data-metrics-summary'
  headerAction?: ReactNode
  grouped?: boolean
  afterGroup?: ReactNode
  children: ReactNode
}) {
  const [collapsed, setCollapsed] = useState(() => readStored(storageKey) === '1')

  const toggle = () => {
    setCollapsed(prev => {
      const next = !prev
      writeStored(storageKey, next ? '1' : '0')
      return next
    })
  }

  return (
    <section
      aria-label={title}
      {...sectionProps}
      className={cn('flex flex-col', className)}
    >
      <div className="flex min-h-6 items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-2">
          <h2 className="flex min-w-0 items-center">
            <Button
              size="micro"
              variant="ghost-muted"
              data-section-toggle=""
              data-metrics-toggle={toggleDataAttr === 'data-metrics-toggle' ? '' : undefined}
              aria-expanded={!collapsed}
              onClick={toggle}
            >
              <ChevronRightIcon
                aria-hidden
                className={cn(
                  'size-3.5 transition-transform duration-hover ease-out motion-reduce:transition-none',
                  !collapsed && 'rotate-90',
                )}
              />
              <span>{title}</span>
            </Button>
          </h2>
          {collapsed && summary ? (
            <span
              data-section-summary=""
              data-metrics-summary={summaryDataAttr === 'data-metrics-summary' ? '' : undefined}
              className="truncate text-xs text-muted-foreground tabular-nums animate-fade-in motion-reduce:animate-none"
            >
              {summary}
            </span>
          ) : null}
        </div>
        {headerAction ? (
          <div className="flex shrink-0 items-center">{headerAction}</div>
        ) : null}
      </div>
      <Collapsible open={!collapsed}>
        <CollapsiblePanel>
          <div className="pt-2">
            {grouped ? <SettingsGroup>{children}</SettingsGroup> : children}
            {afterGroup}
          </div>
        </CollapsiblePanel>
      </Collapsible>
    </section>
  )
}
