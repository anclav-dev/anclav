/* The process monitor's view menu, one list for the «Columns» button and
   the headings' right-click menu: a view's columns to show or hide (the
   name always shows; a column this machine cannot give is not offered), the
   charts on or off where there are charts, and back to the first layout. */
import type { MenuEntry } from '~/shared/lib/context-menu'
import { t } from '~/shared/i18n'

import { COLUMNS, type ColumnKey } from './process-columns'
import type { TabLayout } from './process-layout'

export type ViewMenu = {
  layout: TabLayout
  available: (key: ColumnKey) => boolean
  onToggle: (key: ColumnKey) => void
  onReset: () => void
  /** The charts: shown now, and how to turn them; absent where there are none. */
  charts?: { shown: boolean; onToggle: () => void }
}

/** «Move left» and «Move right» for the column `key` among the `shown` ones
 *  (the way to move a column without a mouse drag); none for the name. */
export function moveEntries(shown: readonly ColumnKey[], key: ColumnKey,
  onMove: (key: ColumnKey, before: ColumnKey | null) => void): MenuEntry[] {
  const at = shown.indexOf(key)
  if (key === 'name' || at < 0) return []
  const left = shown[at - 1]
  const right = shown[at + 1]
  return [
    { label: t('Move left'), disabled: !left || left === 'name', run: () => { if (left) onMove(key, left) } },
    { label: t('Move right'), disabled: !right, run: () => { if (right) onMove(key, shown[at + 2] ?? null) } },
  ]
}

export function viewMenuEntries({ layout, available, onToggle, onReset, charts }: ViewMenu): MenuEntry[] {
  const columns: MenuEntry[] = layout.order.filter(available).map(key => ({
    label: COLUMNS[key].label,
    checked: !layout.hidden.includes(key),
    disabled: key === 'name',
    run: () => onToggle(key),
  }))
  const chart: MenuEntry[] = charts
    ? ['sep', { label: t('Processor and memory charts'), checked: charts.shown, run: charts.onToggle }]
    : []
  return [
    ...columns,
    ...chart,
    'sep',
    { label: t('Reset columns'), hint: t("This view's columns, their order and widths as they first were"), run: onReset },
  ]
}
