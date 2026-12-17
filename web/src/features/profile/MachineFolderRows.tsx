/* Folders of the machine's `~/work` that no project syncs (ADR 0006), as rows
   of the «Projects» card (docs/DESIGN.md §13): a folder with a grey dot, its
   name, «Only in the machine · ~/work/<name>», and the one thing it needs —
   «Save on this computer». */
import { FolderIcon, HardDriveDownloadIcon } from 'lucide-react'

import type { MachineFolder } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { VisibleText } from '~/shared/ui/visible-text'

import { folderName } from './project-words'

/** One folder only in the machine, as a row of the «Projects» card. */
export function MachineFolderRow({ folder: f, onSave }: { folder: MachineFolder; onSave: (folder: MachineFolder) => void }) {
  const name = folderName(f.path)
  return (
    <SettingsRow
      data-machine-folder={f.path}
      className="rounded-none first:rounded-t-2xl last:rounded-b-2xl"
      icon={
        <span className="relative flex">
          <FolderIcon aria-hidden />
          <Dot tone="off" className="absolute -right-0.5 -bottom-0.5 ring-2 ring-card" />
        </span>
      }
      title={<VisibleText text={name} />}
      description={<VisibleText text={t('Only in the machine · {path}', { path: `~/work/${name}` })} />}
      control={
        <Button size="xs" variant="outline" onClick={() => onSave(f)}>
          <HardDriveDownloadIcon aria-hidden />
          {t('Save on this computer')}
        </Button>
      }
    />
  )
}
