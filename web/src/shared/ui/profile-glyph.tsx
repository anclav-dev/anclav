/* Bare Lucide SVG glyph for a profile, tinted with its chosen Geist semantic
   colour (no bordered boxes, no shadows; docs/DESIGN.md §6–§7). */
import type { ComponentType, SVGProps } from 'react'
import {
  BoxIcon,
  BriefcaseIcon,
  CodeIcon,
  CpuIcon,
  DatabaseIcon,
  FlaskConicalIcon,
  GlobeIcon,
  LockIcon,
  RocketIcon,
  ShieldIcon,
  SparklesIcon,
  TerminalIcon,
} from 'lucide-react'

import type { ProfileColor, ProfileIcon } from '~/shared/api-types'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'

export const PROFILE_ICONS: readonly ProfileIcon[] = [
  'box', 'terminal', 'globe', 'code', 'shield', 'cpu',
  'flask', 'briefcase', 'sparkles', 'database', 'lock', 'rocket',
]

export const PROFILE_COLORS: readonly ProfileColor[] = [
  'default', 'copper', 'blue', 'green', 'violet', 'amber', 'rose', 'cyan',
]

type SvgComponent = ComponentType<SVGProps<SVGSVGElement>>

const ICON_COMPONENTS: Record<ProfileIcon, SvgComponent> = {
  box: BoxIcon,
  terminal: TerminalIcon,
  globe: GlobeIcon,
  code: CodeIcon,
  shield: ShieldIcon,
  cpu: CpuIcon,
  flask: FlaskConicalIcon,
  briefcase: BriefcaseIcon,
  sparkles: SparklesIcon,
  database: DatabaseIcon,
  lock: LockIcon,
  rocket: RocketIcon,
}

/** Semantic text classes for tinting bare profile SVGs (zero raw palette colours). */
export const PROFILE_COLOR_TEXT: Record<ProfileColor, string> = {
  default: '',
  copper: 'text-info-foreground',
  blue: 'text-tag-5-foreground',
  green: 'text-tag-3-foreground',
  violet: 'text-tag-7-foreground',
  amber: 'text-warning-foreground',
  rose: 'text-destructive-foreground',
  cyan: 'text-tag-4-foreground',
}

/** Semantic background classes for swatch chips in the appearance picker. */
export const PROFILE_COLOR_SWATCH: Record<ProfileColor, string> = {
  default: 'bg-muted-foreground',
  copper: 'bg-primary',
  blue: 'bg-tag-5',
  green: 'bg-tag-3',
  violet: 'bg-tag-7',
  amber: 'bg-warning',
  rose: 'bg-destructive',
  cyan: 'bg-tag-4',
}

export function profileIconLabel(icon: ProfileIcon): string {
  switch (icon) {
    case 'box': return t('Box')
    case 'terminal': return t('Terminal')
    case 'globe': return t('Globe')
    case 'code': return t('Code')
    case 'shield': return t('Shield')
    case 'cpu': return t('CPU')
    case 'flask': return t('Lab')
    case 'briefcase': return t('Work')
    case 'sparkles': return t('Sparkles')
    case 'database': return t('Database')
    case 'lock': return t('Lock')
    case 'rocket': return t('Rocket')
  }
}

export function profileColorLabel(color: ProfileColor): string {
  switch (color) {
    case 'default': return t('Default')
    case 'copper': return t('Copper')
    case 'blue': return t('Blue')
    case 'green': return t('Green')
    case 'violet': return t('Violet')
    case 'amber': return t('Amber')
    case 'rose': return t('Rose')
    case 'cyan': return t('Cyan')
  }
}

/** Bare SVG icon tinted with the profile's chosen colour (inherits neutral when default). */
export function ProfileGlyph({
  icon,
  color,
  className,
}: {
  icon?: ProfileIcon
  color?: ProfileColor
  className?: string
}) {
  const Svg = ICON_COMPONENTS[icon ?? 'box']
  const tint = PROFILE_COLOR_TEXT[color ?? 'default']
  return <Svg aria-hidden className={cn('size-4 shrink-0', className, tint)} />
}
