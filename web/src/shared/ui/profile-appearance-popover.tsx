/* Compact, instant Icon & Color popover for customizing a profile's glyph.
   Works both attached to a trigger (ProfileHeader) and controlled with an
   explicit `anchor` element (right-click «Icon & color…» in Sidebar / Home). */
import { useRef, useState, type ReactElement } from 'react'
import { CheckIcon, RotateCcwIcon } from 'lucide-react'

import { api, type ProfileColor, type ProfileDetail, type ProfileIcon } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { refreshProfiles } from '~/shared/profiles-store'

import { Button } from './button'
import { showError } from './error-toast'
import { Popover, PopoverPopup, PopoverTrigger } from './popover'
import {
  PROFILE_COLORS,
  PROFILE_COLOR_SWATCH,
  PROFILE_ICONS,
  ProfileGlyph,
  profileColorLabel,
  profileIconLabel,
} from './profile-glyph'

type ProfileAppearanceTarget = {
  id: string
  icon?: ProfileIcon
  color?: ProfileColor
}

/** Instant icon + colour grid with Reset, rendered inside a Geist popover. */
export function ProfileAppearancePanel({
  profile,
  onUpdated,
}: {
  profile: ProfileAppearanceTarget
  onUpdated?: (detail: ProfileDetail) => void
}) {
  const [pending, setPending] = useState<{ profileId: string; icon: ProfileIcon; color: ProfileColor } | null>(null)
  const reqIdRef = useRef(0)

  const optimistic = pending && pending.profileId === profile.id ? pending : null
  const currentIcon: ProfileIcon = optimistic?.icon ?? profile.icon ?? 'box'
  const currentColor: ProfileColor = optimistic?.color ?? profile.color ?? 'default'
  const hasCustom = currentIcon !== 'box' || currentColor !== 'default'

  const apply = (nextIcon: ProfileIcon, nextColor: ProfileColor) => {
    const reqId = ++reqIdRef.current
    setPending({ profileId: profile.id, icon: nextIcon, color: nextColor })
    const iconArg = nextIcon === 'box' ? null : nextIcon
    const colorArg = nextColor === 'default' ? null : nextColor
    api.setProfileAppearance(profile.id, iconArg, colorArg).then(
      updated => {
        refreshProfiles()
        onUpdated?.(updated)
        if (reqIdRef.current === reqId) setPending(null)
      },
      (e: unknown) => {
        if (reqIdRef.current === reqId) setPending(null)
        showError(e)
      },
    )
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-1.5">
        <span className="text-2xs font-medium text-muted-foreground">{t('Icon')}</span>
        <div role="radiogroup" aria-label={t('Profile icon')} className="grid grid-cols-6 gap-1">
          {PROFILE_ICONS.map(icon => {
            const chosen = currentIcon === icon
            return (
              <button
                key={icon}
                type="button"
                role="radio"
                aria-checked={chosen}
                aria-label={profileIconLabel(icon)}
                onClick={() => apply(icon, currentColor)}
                className={cn(
                  'flex size-7 cursor-pointer items-center justify-center rounded-sm border transition-[transform,background-color,border-color] duration-press ease-out active:scale-[0.98] motion-reduce:transition-none',
                  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring',
                  chosen
                    ? 'border-input bg-accent text-foreground'
                    : 'border-transparent text-muted-foreground any-hover:hover:bg-accent/60 any-hover:hover:text-foreground',
                )}
              >
                <ProfileGlyph icon={icon} color={currentColor} className="size-4" />
              </button>
            )
          })}
        </div>
      </div>

      <div className="flex flex-col gap-1.5">
        <span className="text-2xs font-medium text-muted-foreground">{t('Colour')}</span>
        <div role="radiogroup" aria-label={t('Profile colour')} className="flex items-center gap-1.5">
          {PROFILE_COLORS.map(color => {
            const chosen = currentColor === color
            return (
              <button
                key={color}
                type="button"
                role="radio"
                aria-checked={chosen}
                aria-label={profileColorLabel(color)}
                onClick={() => apply(currentIcon, color)}
                className={cn(
                  'flex size-6 cursor-pointer items-center justify-center rounded-sm border transition-[transform,border-color] duration-press ease-out active:scale-[0.98] motion-reduce:transition-none',
                  'focus-visible:outline-none focus-visible:ring-2 focus-visible:ring-inset focus-visible:ring-ring',
                  chosen ? 'border-foreground' : 'border-transparent any-hover:hover:border-input',
                )}
              >
                <span className={cn('flex size-4 items-center justify-center rounded-xs', PROFILE_COLOR_SWATCH[color])}>
                  {chosen ? <CheckIcon aria-hidden className="size-3 text-background" /> : null}
                </span>
              </button>
            )
          })}
        </div>
      </div>

      <div className="flex items-center justify-end border-t border-border/60 pt-2">
        <Button size="xs" variant="ghost-muted" disabled={!hasCustom} onClick={() => apply('box', 'default')}>
          <RotateCcwIcon aria-hidden />
          {t('Reset')}
        </Button>
      </div>
    </div>
  )
}

/** Popover wrapper usable with either a `trigger` or a controlled `anchor` element. */
export function ProfileAppearancePopover({
  profile,
  open,
  onOpenChange,
  trigger,
  anchor,
  side = 'bottom',
  align = 'start',
  onUpdated,
}: {
  profile: ProfileAppearanceTarget
  open?: boolean
  onOpenChange?: (open: boolean) => void
  trigger?: ReactElement
  anchor?: HTMLElement | null
  side?: 'top' | 'bottom' | 'left' | 'right'
  align?: 'start' | 'center' | 'end'
  onUpdated?: (detail: ProfileDetail) => void
}) {
  return (
    <Popover open={open} onOpenChange={onOpenChange}>
      {trigger ? <PopoverTrigger render={trigger} /> : null}
      <PopoverPopup anchor={anchor} side={side} align={align} padding="compact" className="w-60">
        <ProfileAppearancePanel profile={profile} onUpdated={onUpdated} />
      </PopoverPopup>
    </Popover>
  )
}
