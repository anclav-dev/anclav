/* One tool of a set in «Computer tools» (ADR 0038): its kind's icon, its
   name and version, where it is on this computer, and at the right how its
   runs are allowed (programs only) and its switch. A tool of the person's own
   can be removed. */
import { BookOpenIcon, LayersIcon, PackageIcon, SquareTerminalIcon, Trash2Icon } from 'lucide-react'

import type { ComputerTool, ToolGrant, ToolKind } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Badge } from '~/shared/ui/badge'
import { IconButton } from '~/shared/ui/button'
import { OptionSelect } from '~/shared/ui/option-select'
import { SettingsRow } from '~/shared/ui/settings/settings-layout'
import { Switch } from '~/shared/ui/switch'
import { VisibleText } from '~/shared/ui/visible-text'

import { effectiveGrant, isRunnable, toolGrantHint, toolGrantWord, toolKindWord } from './computer-tools-words'

const ALL_GRANTS: readonly ToolGrant[] = ['ask', 'session', 'always']

function KindIcon({ kind }: { kind: ToolKind }) {
  switch (kind) {
    case 'program': return <SquareTerminalIcon aria-hidden />
    case 'library': return <BookOpenIcon aria-hidden />
    case 'sdk': return <PackageIcon aria-hidden />
    case 'manager': return <LayersIcon aria-hidden />
  }
}

export function ComputerToolRow({ tool, allowed, closedWhy, busy, onEnabled, onGrant, onRemove }: {
  tool: ComputerTool
  /** The ways a run may be allowed here (`allowedGrants`). */
  allowed: readonly ToolGrant[]
  /** Why the other ways are closed (`closedGrantsWhy`). */
  closedWhy: string
  busy: boolean
  onEnabled: (enabled: boolean) => void
  onGrant: (grant: ToolGrant) => void
  onRemove?: () => void
}) {
  const grant = effectiveGrant(tool.grant, allowed)
  return (
    <SettingsRow
      data-computer-tool={tool.id}
      icon={<KindIcon kind={tool.kind} />}
      title={<VisibleText text={tool.name} />}
      inheritance={tool.version ? <Badge variant="secondary" size="sm"><VisibleText text={tool.version} /></Badge> : null}
      description={isRunnable(tool) ? undefined : `${toolKindWord(tool.kind)} · ${t('read only')}`}
      status={<span className="font-mono"><VisibleText text={tool.path} /></span>}
      control={(
        <>
          {isRunnable(tool) && tool.enabled ? (
            <OptionSelect<ToolGrant>
              label={t('How runs are allowed')}
              value={grant}
              disabled={busy}
              onChange={onGrant}
              options={ALL_GRANTS.map(g => ({
                value: g,
                label: toolGrantWord(g),
                disabled: !allowed.includes(g),
                hint: allowed.includes(g) ? toolGrantHint(g) : closedWhy,
              }))}
            />
          ) : null}
          {onRemove ? (
            <IconButton label={t('Remove')} disabled={busy} onClick={onRemove}>
              <Trash2Icon aria-hidden />
            </IconButton>
          ) : null}
          <Switch
            aria-label={t('Enable {name}', { name: tool.name })}
            checked={tool.enabled}
            disabled={busy}
            onCheckedChange={onEnabled}
          />
        </>
      )}
    />
  )
}
