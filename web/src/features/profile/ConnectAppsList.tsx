/* Folder picker and installed apps list used inside `ConnectEditorDialog`. */
import {
  ChevronRightIcon, CopyIcon, ExternalLinkIcon, FolderIcon, HelpCircleIcon, HomeIcon, PlusIcon, SquareTerminalIcon,
} from 'lucide-react'

import type { ExternalAppView, ProjectView } from '~/shared/api'
import { appDisplayTitle } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRowsSkeleton, Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { AppIcon } from './ConnectHandoffBox'
import { appRoleDescription, splitExternalApps } from './connect-editor-model'

const APPS_SKELETON_ROWS = 3

export function FolderPickerBlock({ projects, homePath, selectedPath, onSelect, onAddFolder, onCopy }: {
  projects: readonly ProjectView[]
  homePath: string
  selectedPath: string
  onSelect: (path: string) => void
  onAddFolder: () => void
  onCopy: (value: string, toast: string) => void
}) {
  const options: SelectOption<string>[] = [
    ...projects.map(p => ({ value: p.guestPath, label: p.name, icon: <FolderIcon aria-hidden /> })),
    { value: homePath, label: t('Machine home (~)'), icon: <HomeIcon aria-hidden /> },
  ]
  if (!options.some(o => o.value === selectedPath)) {
    options.unshift({ value: selectedPath, label: selectedPath, icon: <FolderIcon aria-hidden /> })
  }
  return (
    <div className="flex flex-col gap-2">
      <div className="flex items-center justify-between gap-2">
        <span className="text-xs font-medium text-foreground">{t('Project folder')}</span>
        <Button size="xs" variant="outline" onClick={onAddFolder}>
          <PlusIcon aria-hidden />
          {t('Add folder…')}
        </Button>
      </div>
      <OptionSelect
        value={selectedPath}
        options={options}
        onChange={onSelect}
        label={t('Choose a folder in the machine')}
      />
      <div className="flex items-center justify-between gap-2 rounded-md border border-border/60 bg-muted/40 px-2.5 py-1.5">
        <span className="min-w-0 flex-1 truncate font-mono text-xs text-foreground/80 select-text">
          <VisibleText text={selectedPath} />
        </span>
        <IconButton
          label={t('Copy path {path}', { path: selectedPath })}
          onClick={() => onCopy(selectedPath, t('Copied {path}', { path: selectedPath }))}
        >
          <CopyIcon aria-hidden />
        </IconButton>
      </div>
    </div>
  )
}

export function ConnectAppsList({ apps, alias, connectingId, onSelect, onLaunch, onTerminal }: {
  apps: ExternalAppView[] | null
  alias: string
  connectingId: string | null
  onSelect: (app: ExternalAppView) => void
  onLaunch: (app: ExternalAppView) => void
  onTerminal: () => void
}) {
  if (apps === null) {
    return (
      <div className="flex flex-col gap-2">
        <Skeleton className="h-3.5 w-32" />
        <div className="overflow-hidden rounded-md border border-border/60">
          <SettingsRowsSkeleton rows={APPS_SKELETON_ROWS} description control="none" label={t('Loading apps')} />
        </div>
      </div>
    )
  }
  const { installed, notInstalled } = splitExternalApps(apps)
  return (
    <div className="flex flex-col gap-2">
      <span className="text-xs font-medium text-foreground">{t('Apps on this computer')}</span>
      <div className="divide-y divide-border/60 overflow-hidden rounded-md border border-border/60">
        {installed.map(app => (app.directRemote ? (
          <div key={app.id} className="flex items-center">
            <ListRowButton
              flush
              className="min-w-0 flex-1"
              leading={<AppIcon app={app} />}
              label={appDisplayTitle(app)}
              description={appRoleDescription(app)}
              trailing={connectingId === app.id
                ? <Spinner size="xs" />
                : <ExternalLinkIcon aria-hidden className="size-3.5 text-muted-foreground" />}
              disabled={connectingId !== null}
              onClick={() => onLaunch(app)}
            />
            <div className="shrink-0 pe-1.5">
              <IconButton
                label={t('How to use {app}', { app: appDisplayTitle(app) })}
                disabled={connectingId !== null}
                onClick={() => onSelect(app)}
              >
                <HelpCircleIcon aria-hidden />
              </IconButton>
            </div>
          </div>
        ) : (
          <ListRowButton
            key={app.id}
            flush
            leading={<AppIcon app={app} />}
            label={appDisplayTitle(app)}
            description={appRoleDescription(app)}
            trailing={<ChevronRightIcon aria-hidden className="size-3.5 text-muted-foreground" />}
            disabled={connectingId !== null}
            onClick={() => onSelect(app)}
          />
        )))}
        <ListRowButton
          flush
          leading={<SquareTerminalIcon aria-hidden className="size-4 text-muted-foreground" />}
          label={t('Terminal')}
          note={<span className="font-mono"><VisibleText text={`ssh ${alias}`} /></span>}
          description={t('Run claude, opencode, or codex in the machine')}
          trailing={<ExternalLinkIcon aria-hidden className="size-3.5 text-muted-foreground" />}
          onClick={onTerminal}
        />
      </div>
      {notInstalled.length > 0 ? (
        <span className="text-xs text-muted-foreground">
          {t('Not installed: {apps}', { apps: notInstalled.map(a => a.title).join(', ') })}
        </span>
      ) : null}
    </div>
  )
}
