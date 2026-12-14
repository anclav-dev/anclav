/* The gallery's layout pieces: a titled card per primitive and a labelled row
   of specimens inside it. */
import type { ReactNode } from 'react'

import { Panel, PanelHeader } from '~/shared/ui/panel'

export function Section({ title, hint, children }: { title: string; hint?: string; children: ReactNode }) {
  return (
    <Panel id={title.toLowerCase().replace(/\s+/g, '-')}>
      <PanelHeader title={title} hint={hint} />
      <div className="flex flex-col gap-4">{children}</div>
    </Panel>
  )
}

export function Specimen({ label, children }: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[8rem_minmax(0,1fr)] items-center gap-4">
      <span className="text-xs text-muted-foreground">{label}</span>
      <div className="flex flex-wrap items-center gap-2">{children}</div>
    </div>
  )
}
