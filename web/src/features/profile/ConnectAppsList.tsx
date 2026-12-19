/* Folder picker and installed apps list used inside `ConnectEditorDialog`. */
import {
  ChevronRightIcon, CopyIcon, ExternalLinkIcon, FolderIcon, HelpCircleIcon, HomeIcon, PlusIcon, SquareTerminalIcon,
} from 'lucide-react'

import type { ExternalAppView, ProjectView } from '~/shared/api'
import { appDisplayTitle } from '~/shared/external-apps-store'
import { t } from '~/shared/i18n'
import { Button, IconButton } from '~/shared/ui/button'
import { withHint } from '~/shared/ui/hint'
import { ListRowButton } from '~/shared/ui/list-row'
import { OptionSelect, type SelectOption } from '~/shared/ui/option-select'
import { SettingsRowsSkeleton, Skeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { AppIcon } from './ConnectHandoffBox'
import { appHarnessCompatibility, appRoleDescription, splitExternalApps, type AppCompatibility } from './connect-editor-model'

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

function ConnectAppRow({
  app, compat, connectingId, onSelect, onLaunch, onOpenProviders,
}: {
  app: ExternalAppView
  compat: AppCompatibility
  connectingId: string | null
  onSelect: (app: ExternalAppView) => void
  onLaunch: (app: ExternalAppView) => void
  onOpenProviders?: () => void
}) {
  if (!compat.compatible) {
    return (
      <div className="flex items-center">
        {withHint(
          <span
            data-slot="hint-box"
            tabIndex={0}
            className="inline-flex min-w-0 flex-1 cursor-not-allowed rounded-sm outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring"
          >
            <ListRowButton
              flush
              disabled
              className="pointer-events-none w-full min-w-0 opacity-60"
              leading={<AppIcon app={app} />}
              label={appDisplayTitle(app)}
              description={compat.reason}
            />
          </span>,
          compat.reason,
          { side: 'top', align: 'start' },
        )}
        {onOpenProviders ? (
          <div className="shrink-0 pe-2">
            <Button size="xs" variant="outline" onClick={onOpenProviders}>
              {t('AI Agents')}
            </Button>
          </div>
        ) : null}
      </div>
    )
  }
  if (app.directRemote) {
    return (
      <div className="flex items-center">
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
    )
  }
  return (
    <ListRowButton
      flush
      leading={<AppIcon app={app} />}
      label={appDisplayTitle(app)}
      description={appRoleDescription(app)}
      trailing={<ChevronRightIcon aria-hidden className="size-3.5 text-muted-foreground" />}
      disabled={connectingId !== null}
      onClick={() => onSelect(app)}
    />
  )
}

export function ConnectAppsList({
  apps, alias, connectingId, installedHarnessIds = null, agentsEnabled = true, onSelect, onLaunch, onTerminal,
  onOpenProviders,
}: {
  apps: ExternalAppView[] | null
  alias: string
  connectingId: string | null
  installedHarnessIds?: ReadonlySet<string> | null
  agentsEnabled?: boolean
  onSelect: (app: ExternalAppView) => void
  onLaunch: (app: ExternalAppView) => void
  onTerminal: () => void
  onOpenProviders?: () => void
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
  const rows = installed
    .map(app => ({ app, compat: appHarnessCompatibility(app, installedHarnessIds, agentsEnabled) }))
    .sort((a, b) => Number(b.compat.compatible) - Number(a.compat.compatible))
  return (
    <div className="flex flex-col gap-2">
      <span className="text-xs font-medium text-foreground">{t('Apps on this computer')}</span>
      <div className="divide-y divide-border/60 overflow-hidden rounded-md border border-border/60">
        {rows.map(({ app, compat }) => (
          <ConnectAppRow
            key={app.id}
            app={app}
            compat={compat}
            connectingId={connectingId}
            onSelect={onSelect}
            onLaunch={onLaunch}
            onOpenProviders={onOpenProviders}
          />
        ))}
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
