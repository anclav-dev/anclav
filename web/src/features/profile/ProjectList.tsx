/* The rows of the profile's «Projects» card (`ProjectsSection`): a skeleton
   while the core answers, the reason and «Retry» when it fails, the projects
   (those that wait for the person — an error, a conflict, a change to review —
   first, and all of them shown however many) and then the folders only in
   the machine — at most five rows together otherwise,
   the rest behind a quiet «N more projects» that unfolds them in place
   («Collapse» folds them back; the shared `MoreList`) — or one quiet row when
   there are none.
   The «Computer bridge» row is the card's, always under this list. */
import type { ReactNode } from 'react'

import type { ProjectView } from '~/shared/api'
import { t, tn } from '~/shared/i18n'
import type { Load } from '~/shared/lib/use-load'
import { InlineButton } from '~/shared/ui/button'
import { MORE_LIST_SHOWN, MoreList } from '~/shared/ui/more-list'
import { SettingsRowsSkeleton } from '~/shared/ui/skeleton'
import { VisibleText } from '~/shared/ui/visible-text'

import { needsAttention } from './project-words'

/** Rows the skeleton shows: about what a profile keeps. */
const SKELETON_ROWS = 2

export function ProjectList({ projects, state, reload, row, onlyInMachine }: {
  projects: ProjectView[] | null
  state: Load<ProjectView[]>
  reload: () => void
  row: (p: ProjectView) => ReactNode
  /** The rows of the folders only in the machine (they count toward the five). */
  onlyInMachine: ReactNode[]
}) {
  if (projects) {
    // The ones that wait for the person come first and are all shown, even
    // more than five of them: none is ever folded away.
    const waiting = projects.filter(needsAttention)
    const ordered = [...waiting, ...projects.filter(p => !needsAttention(p))]
    const rows = [...ordered.map(row), ...onlyInMachine]
    if (rows.length > 0) {
      return (
        <MoreList items={rows} shown={Math.max(MORE_LIST_SHOWN, waiting.length)}
          more={n => tn(n, { one: '{n} more project', other: '{n} more projects' })} />
      )
    }
    return <div className="px-4 py-3 text-sm text-muted-foreground">{t('No projects yet.')}</div>
  }
  if (state.status === 'error') {
    return (
      <div className="flex items-center gap-3 px-4 py-3 text-xs">
        <span className="text-muted-foreground"><VisibleText text={state.message} /></span>
        <InlineButton tone="muted" onClick={reload}>
          {t('Retry')}
        </InlineButton>
      </div>
    )
  }
  return (
    <SettingsRowsSkeleton rows={SKELETON_ROWS} description control="actions" label={t('Loading projects')} />
  )
}
