/* A single file tab in the Work Area (docs/DESIGN.md §17): a thin `PaneFrame`
   wrapping `PreviewPane`, contributing «Reveal in tree» and «Download to this
   computer…» into its group's toolbar. */
import { DownloadIcon, FolderTreeIcon } from 'lucide-react'

import type { ProfileState } from '~/shared/api'
import { t } from '~/shared/i18n'
import { IconButton } from '~/shared/ui/button'
import { PaneFrame, type PaneControls } from '~/shared/ui/pane-frame'
import { Spinner } from '~/shared/ui/spinner'
import { StartButton } from '~/shared/ui/start-button'

import { PreviewPane } from './FilePreview'
import { names } from './paths'
import { downloadFile } from './transfers'

export function FilePane({ profileId, path, running, state, controls, onStart, onReveal }: {
  profileId: string
  path: string
  running: boolean
  state?: ProfileState
  controls: PaneControls
  onStart: () => void
  onReveal: () => void
}) {
  const title = names(path).at(-1) ?? path
  const transitioning = state === 'starting' || state === 'stopping'
  const download = () => downloadFile(profileId, path, false)
  const actions = running ? (
    <>
      <IconButton label={t('Reveal in tree')} hint={t('Find and select this file in the tree on the left')} onClick={onReveal}>
        <FolderTreeIcon aria-hidden />
      </IconButton>
      <IconButton label={t('Copy to this computer…')} hint={t('A one-time copy of this file; you pick where it goes')} onClick={download}>
        <DownloadIcon aria-hidden />
      </IconButton>
    </>
  ) : null

  return (
    <PaneFrame title={title} controls={controls} actions={actions}>
      {running ? (
        <PreviewPane key={path} profileId={profileId} path={path} onUp={onReveal} onDownload={download} />
      ) : transitioning ? (
        <div role="status" aria-busy="true" className="flex min-h-9 flex-wrap items-center gap-2 px-3 py-1 text-xs text-muted-foreground">
          <Spinner className="size-3.5" />
          <span>{state === 'starting' ? t('Starting…') : t('Stopping')}</span>
        </div>
      ) : (
        <div className="flex min-h-9 flex-wrap items-center gap-2 px-3 py-1 text-xs text-muted-foreground">
          <span>{t('The machine is off: start it to see its files.')}</span>
          <StartButton size="xs" variant="outline" onClick={onStart} />
        </div>
      )}
    </PaneFrame>
  )
}
