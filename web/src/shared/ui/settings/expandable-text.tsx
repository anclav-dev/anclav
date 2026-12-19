/* A row explanation: one sentence in view, the rest behind «More».

   In T3 the short and full texts are different strings (`collapsedText`
   and `text`), the «Show more» button is lowercase and grey. Ours: the
   short one is the explanation itself (what turning it on gives), the full
   one is its continuation: why so, what happens when it is off, the
   history of the decision. The technique is Geist Toggle: «description
   explains ON only». */
import type { ReactNode } from 'react'
import { useId, useState } from 'react'

import { InlineButton } from '~/shared/ui/button'
import { Collapsible, CollapsiblePanel } from '~/shared/ui/collapsible'
import { cn } from '~/shared/lib/cn'
import { t } from '~/shared/i18n'

export function ExpandableText({ text, more, subject, className }: {
  text: ReactNode
  more?: ReactNode
  /** What the text explains: a screen reader hears «More about «subject»», not one «More» per row. */
  subject?: string
  className?: string
}) {
  const id = useId()
  const [open, setOpen] = useState(false)
  return (
    <div className={cn('min-w-0', className)}>
      <span>{text}</span>
      {more ? (
        <>
          {' '}
          <InlineButton tone="muted" className="align-baseline font-normal underline decoration-dotted underline-offset-2"
            aria-expanded={open} aria-controls={id} onClick={() => setOpen(v => !v)}
            aria-label={subject ? (open ? t('Collapse «{subject}»', { subject }) : t('More about «{subject}»', { subject })) : undefined}>
            {open ? t('Collapse') : t('More')}
          </InlineButton>
          <Collapsible open={open} onOpenChange={setOpen}>
            <CollapsiblePanel id={id}>
              <span className="block pt-1">{more}</span>
            </CollapsiblePanel>
          </Collapsible>
        </>
      ) : null}
    </div>
  )
}
