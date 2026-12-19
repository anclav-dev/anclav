/* «Computer tools» (ADR 0038): what this computer has, found and grouped into
   sets, each a folding row with one switch for the whole set; inside, every
   tool with its own switch and, for programs, how its runs are allowed. Above
   the sets: looking through the computer again and «Add your own». */
import { useState, type ReactNode } from 'react'
import {
  BoxIcon, CoffeeIcon, CogIcon, FileCode2Icon, FolderPlusIcon, HexagonIcon, LaptopIcon, PlusIcon, RefreshCwIcon,
  WrenchIcon, type LucideIcon,
} from 'lucide-react'

import { api, type ComputerToolsStatus, type HostBuildMode, type ToolGrant, type ToolSet, type ToolSetId } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, IconButton, InlineButton } from '~/shared/ui/button'
import { FoldRow } from '~/shared/ui/fold-row'
import { SettingsNote, SettingsSection } from '~/shared/ui/settings/settings-layout'
import { SettingsGroup } from '~/shared/ui/settings/settings-group'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { AddComputerToolDialog } from './AddComputerToolDialog'
import { ComputerToolRow } from './ComputerToolRow'
import { allowedGrants, closedGrantsWhy, setSummary, setSwitch, toolSetName } from './computer-tools-words'
import { useComputerTools } from './useComputerTools'

const PREVIEW = import.meta.env.VITE_PREVIEW === '1'

const SET_ICONS: Record<ToolSetId, LucideIcon> = {
  apple: LaptopIcon,
  rust: CogIcon,
  python: FileCode2Icon,
  node: HexagonIcon,
  go: FileCode2Icon,
  java: CoffeeIcon,
  blender: BoxIcon,
  common: WrenchIcon,
  custom: FolderPlusIcon,
}

export function ComputerToolsSection({ profileId, mode }: {
  profileId: string
  mode: Exclude<HostBuildMode, 'off'>
}) {
  const tools = useComputerTools(profileId)
  const [adding, setAdding] = useState(false)
  const ready = tools.status.kind === 'ready' ? tools.status.data : null

  return (
    <SettingsSection
      title={t('Computer tools')}
      headerAction={(
        <span className="flex items-center gap-1">
          <IconButton label={t('Look through this computer again')} disabled={tools.scanning || !ready}
            onClick={tools.rescan}>
            {tools.scanning ? <Spinner size="xs" /> : <RefreshCwIcon aria-hidden />}
          </IconButton>
          <Button size="xs" variant="ghost" disabled={!ready} onClick={() => setAdding(true)}>
            <PlusIcon aria-hidden />
            {t('Add your own')}
          </Button>
        </span>
      )}
    >
      <ToolsBody tools={tools} mode={mode} />
      {PREVIEW && ready ? (
        <PreviewToolsBar profileId={profileId} mode={mode} cage={ready.cage} onReload={tools.retry} />
      ) : null}
      {ready ? (
        <AddComputerToolDialog open={adding} profileId={profileId} onClose={() => setAdding(false)}
          onAdded={tools.apply} />
      ) : null}
    </SettingsSection>
  )
}

function ToolsBody({ tools, mode }: { tools: ReturnType<typeof useComputerTools>; mode: Exclude<HostBuildMode, 'off'> }) {
  const { status } = tools
  if (status.kind === 'loading') {
    return <div className="px-4 py-2"><RowsSkeleton rows={4} label={t('Looking through this computer')} /></div>
  }
  if (status.kind === 'error') {
    return (
      <SettingsNote>
        <p className="flex flex-wrap items-center gap-x-3">
          <span><VisibleText text={status.message} /></span>
          <InlineButton tone="muted" onClick={tools.retry}>{t('Retry')}</InlineButton>
        </p>
      </SettingsNote>
    )
  }
  return <ToolSets data={status.data} tools={tools} mode={mode} />
}

function ToolSets({ data, tools, mode }: {
  data: ComputerToolsStatus
  tools: ReturnType<typeof useComputerTools>
  mode: Exclude<HostBuildMode, 'off'>
}) {
  const [open, setOpen] = useState<ReadonlySet<ToolSetId>>(new Set())
  const allowed = allowedGrants(mode, data.cage)
  const closedWhy = closedGrantsWhy(mode, data.cage)
  if (data.sets.length === 0) {
    return <SettingsNote>{t('No developer tools found on this computer. Add your own.')}</SettingsNote>
  }
  const toggle = (id: ToolSetId, next: boolean) => setOpen(prev => {
    const copy = new Set(prev)
    if (next) copy.add(id)
    else copy.delete(id)
    return copy
  })
  return (
    <>
      <SettingsNote>
        {mode === 'full'
          ? t('Even in Unrestricted mode, agents can only run the tools you turn on below — everything else on this computer stays hidden.')
          : t('Only the tools you turn on below are exposed to agents in the sandbox.')}
      </SettingsNote>
      {data.cage === 'none' && mode !== 'full' ? (
        <SettingsNote>{t('This computer has no sandbox: every run asks you first.')}</SettingsNote>
      ) : null}
      {data.sets.map(set => (
        <SetRow key={set.id} set={set} open={open.has(set.id)} onOpenChange={next => toggle(set.id, next)}
          busy={tools.busy} onSet={on => tools.change(`set:${set.id}`, () => setEnabled(tools.profileId, set.id, on))}>
          <SettingsGroup variant="fold">
            {set.tools.map(tool => (
              <ComputerToolRow key={tool.id} tool={tool} allowed={allowed} closedWhy={closedWhy}
                busy={tools.busy !== null}
                onEnabled={on => tools.change(tool.id, () => toolEnabled(tools.profileId, tool.id, on))}
                onGrant={grant => tools.change(tool.id, () => toolGrant(tools.profileId, tool.id, grant))}
                onRemove={tool.custom ? () => tools.change(tool.id, () => removeTool(tools.profileId, tool.id)) : undefined}
              />
            ))}
          </SettingsGroup>
        </SetRow>
      ))}
    </>
  )
}

function SetRow({ set, open, onOpenChange, busy, onSet, children }: {
  set: ToolSet
  open: boolean
  onOpenChange: (open: boolean) => void
  busy: string | null
  onSet: (on: boolean) => void
  children: ReactNode
}) {
  const Icon = SET_ICONS[set.id]
  const sw = setSwitch(set)
  const name = toolSetName(set.id)
  return (
    <div data-tool-set={set.id}>
      <FoldRow
        icon={<Icon aria-hidden />}
        tone={sw.checked || sw.mixed ? 'ok' : 'off'}
        title={name}
        summary={<VisibleText text={setSummary(set)} />}
        open={open}
        onOpenChange={onOpenChange}
        actions={(
          <Switch aria-label={t('Enable all of {name}', { name })} checked={sw.checked} mixed={sw.mixed}
            disabled={busy !== null} onCheckedChange={() => onSet(!sw.checked)} />
        )}
      >
        {children}
      </FoldRow>
    </div>
  )
}

function PreviewToolsBar({ profileId, mode, cage, onReload }: {
  profileId: string
  mode: Exclude<HostBuildMode, 'off'>
  cage: ComputerToolsStatus['cage']
  onReload: () => void
}) {
  const trigger = (scenario: 'run' | 'changedScripts' | 'enable') => {
    void import('~/shared/api-preview-computer-tools').then(m => m.triggerPreviewToolAsk(profileId, scenario, mode))
  }
  const toggleCage = () => {
    void import('~/shared/api-preview-computer-tools').then(m => {
      m.togglePreviewToolCage()
      onReload()
    })
  }
  return (
    <SettingsNote>
      <div className="flex flex-wrap items-center gap-1.5">
        <span className="me-1 text-2xs text-muted-foreground">{t('Preview')}</span>
        <Button size="xs" variant="outline" onClick={() => trigger('run')}>{t('Ask to run')}</Button>
        <Button size="xs" variant="outline" onClick={() => trigger('changedScripts')}>{t('Changed build files')}</Button>
        <Button size="xs" variant="outline" onClick={() => trigger('enable')}>{t('Ask to enable')}</Button>
        <Button size="xs" variant="outline" onClick={toggleCage}>
          {cage === 'none' ? t('Simulate sandbox') : t('Simulate no sandbox')}
        </Button>
      </div>
    </SettingsNote>
  )
}

const setEnabled = (profileId: string, setId: ToolSetId, on: boolean) => api.setToolSetEnabled(profileId, setId, on)
const toolEnabled = (profileId: string, toolId: string, on: boolean) => api.setToolEnabled(profileId, toolId, on)
const toolGrant = (profileId: string, toolId: string, grant: ToolGrant) =>
  api.setToolGrant(profileId, toolId, grant)
const removeTool = (profileId: string, toolId: string) => api.removeCustomTool(profileId, toolId)
