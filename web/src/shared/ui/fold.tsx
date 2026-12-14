/* A collapsed «Details»: a chevron and a caption, on a click — the
   content.

   What is rarely needed goes here: the raw error in English, the file
   path, the manual fallback. The chevron and the rotation are like T3's
   collapsed section; closed by default (Geist Collapse: «default
   closed»). */
import type { ReactNode } from 'react'
import { ChevronRightIcon } from 'lucide-react'

import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from '~/shared/ui/collapsible'
import { t } from '~/shared/i18n'

export function Fold({ title = t('Details'), defaultOpen = false, className, children }: {
  title?: ReactNode
  defaultOpen?: boolean
  className?: string
  children: ReactNode
}) {
  return (
    <Collapsible defaultOpen={defaultOpen} className={className}>
      <CollapsibleTrigger className="group/fold flex items-center gap-1 rounded-md text-xs text-muted-foreground outline-none hover:text-foreground focus-visible:ring-2 focus-visible:ring-ring">
        <ChevronRightIcon aria-hidden
          className="size-3.5 shrink-0 transition-transform duration-hover ease-out motion-reduce:transition-none group-data-panel-open/fold:rotate-90" />
        {title}
      </CollapsibleTrigger>
      <CollapsiblePanel>
        <div className="pt-1.5 ps-4.5 text-xs text-muted-foreground [overflow-wrap:anywhere]">{children}</div>
      </CollapsiblePanel>
    </Collapsible>
  )
}
