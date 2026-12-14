/* A single file tab in the Work Area (docs/DESIGN.md §17): a thin `PaneFrame`
   wrapping `PreviewPane`, contributing «Reveal in tree» and «Download to this
   computer…» into its group's toolbar. */
import { DownloadIcon, FolderTreeIcon } from 'lucide-react'

import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { PaneFrame, type PaneControls } from '~/shared/ui/pane-frame'

import { PreviewPane } from './FilePreview'
import { names } from './paths'
import { downloadFile } from './transfers'

export function FilePane({ profileId, path, running, controls, onStart, onReveal }: {
  profileId: string
  path: string
  running: boolean
  controls: PaneControls
  onStart: () => void
  onReveal: () => void
}) {
  const title = names(path).at(-1) ?? path
  const download = () => downloadFile(profileId, path, false)
  const actions = running ? (
    <>
      <IconButton label={t('Reveal in tree')} onClick={onReveal}>
        <FolderTreeIcon aria-hidden />
      </IconButton>
      <IconButton label={t('Download to this computer…')} onClick={download}>
        <DownloadIcon aria-hidden />
      </IconButton>
    </>
  ) : null

  return (
    <PaneFrame title={title} controls={controls} actions={actions}>
      {running ? (
        <PreviewPane key={path} profileId={profileId} path={path} onUp={onReveal} onDownload={download} />
      ) : (
        <div className="flex min-h-9 flex-wrap items-center gap-2 px-3 py-1 text-xs text-muted-foreground">
          <span>{t('The machine is off: start it to see its files.')}</span>
          <Button size="xs" variant="outline" onClick={onStart}>{t('Start')}</Button>
        </div>
      )}
    </PaneFrame>
  )
}
