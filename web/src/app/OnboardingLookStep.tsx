/* Step 2 (Look & feel) for first-run onboarding (`app/OnboardingScreen.tsx`):
   live colour presets, segmented interface size, menu bar icon, and idle
   auto-stop toggles, plus a slim background download status strip. */
import { ALargeSmallIcon, PaletteIcon, PanelTopIcon, PowerOffIcon } from 'lucide-react'

import type { ImageDownloadState } from '~/features/image'
import type { ImageDownload } from '~/shared/api'
import type { Appearance } from '~/shared/appearance'
import { COLOR_PRESETS, matchColorPreset, type AppearanceColors } from '~/shared/color-math'
import { t } from '~/shared/i18n'
import { desktopPlatform } from '~/shared/lib/platform'
import { Button, InlineButton } from '~/shared/ui/button'
import { Dot } from '~/shared/ui/dot'
import { Panel } from '~/shared/ui/panel'
import { Spinner } from '~/shared/ui/spinner'
import { Switch } from '~/shared/ui/switch'
import { Toggle, ToggleGroup } from '~/shared/ui/toggle-group'

import type { OnboardingMode } from './image-gate-session'

const UI_SIZE_PRESETS = [15, 17, 19] as const

function presetLabel(id: string): string {
  switch (id) {
    case 'anclav': return 'anclav'
    case 'midnight': return t('Midnight')
    case 'obsidian': return t('Obsidian')
    case 'graphite': return t('Graphite')
    case 'emerald': return t('Emerald')
    case 'violet': return t('Violet')
    default: return id
  }
}

function runningLabel(download: Extract<ImageDownload, { state: 'running' }>): string {
  const pct = download.step === 'download' && download.total > 0
    ? Math.round(Math.min(1, Math.max(0, download.done / download.total)) * 100)
    : null
  if (pct !== null) return t('Downloading VM runtime… {pct}%', { pct })
  switch (download.step) {
    case 'download': return t('Downloading…')
    case 'check': return t('Verifying…')
    case 'import': return t('Installing…')
  }
}

function uiSizeBucket(uiSize: number): string {
  if (uiSize <= UI_SIZE_PRESETS[0]) return String(UI_SIZE_PRESETS[0])
  if (uiSize >= UI_SIZE_PRESETS[2]) return String(UI_SIZE_PRESETS[2])
  return String(UI_SIZE_PRESETS[1])
}

function BackgroundImageStrip({ downloadState, isReady, importing }: {
  downloadState: ImageDownloadState
  isReady: boolean
  importing: boolean
}) {
  if (downloadState.download?.state === 'running') {
    return (
      <div role="status" className="mt-4 flex items-center gap-2 text-xs text-muted-foreground tabular-nums">
        <Spinner size="xs" aria-hidden />
        <span>{runningLabel(downloadState.download)}</span>
      </div>
    )
  }
  if (importing) {
    return (
      <div role="status" className="mt-4 flex items-center gap-2 text-xs text-muted-foreground">
        <Spinner size="xs" aria-hidden />
        <span>{t('Installing VM runtime…')}</span>
      </div>
    )
  }
  if (isReady) {
    return (
      <div role="status" className="mt-4 flex items-center gap-2 text-xs text-foreground">
        <Dot tone="ok" />
        <span>{t('VM runtime ready')}</span>
      </div>
    )
  }
  return null
}

function AppearancePanel({ look, onPickColors, onPickUiSize }: {
  look: Appearance
  onPickColors: (colors: AppearanceColors) => void
  onPickUiSize: (uiSize: number) => void
}) {
  const activePreset = matchColorPreset(look.colors)
  const sizeValue = uiSizeBucket(look.uiSize)
  return (
    <Panel flush className="mt-5">
      <div className="stage-panel-divided">
        <div className="px-5 py-4">
          <div className="flex items-center gap-2 text-sm font-medium text-foreground">
            <PaletteIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
            <span>{t('Colour theme')}</span>
          </div>
          <div className="mt-2.5 flex flex-wrap gap-1.5" role="group" aria-label={t('Colour presets')}>
            {COLOR_PRESETS.map(preset => {
              const active = preset.id === activePreset
              return (
                <Button
                  key={preset.id}
                  size="xs"
                  variant={active ? 'outline' : 'surface'}
                  aria-pressed={active}
                  data-pressed={active ? '' : undefined}
                  onClick={() => onPickColors({ ...preset.colors })}
                >
                  <span aria-hidden className="flex shrink-0 overflow-hidden rounded-xs border border-border/60">
                    <span className="size-2.5" style={{ backgroundColor: preset.preview.background }} />
                    <span className="size-2.5" style={{ backgroundColor: preset.preview.surface }} />
                    <span className="size-2.5" style={{ backgroundColor: preset.preview.foreground }} />
                    <span className="size-2.5" style={{ backgroundColor: preset.preview.accent }} />
                  </span>
                  <span>{presetLabel(preset.id)}</span>
                </Button>
              )
            })}
          </div>
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3 px-5 py-4">
          <div className="flex items-center gap-2 text-sm font-medium text-foreground">
            <ALargeSmallIcon aria-hidden className="size-4 shrink-0 text-muted-foreground" />
            <span>{t('Interface size')}</span>
          </div>
          <ToggleGroup
            aria-label={t('Interface size')}
            value={[sizeValue]}
            onValueChange={v => {
              const next = Number(v[0])
              if (Number.isFinite(next) && next > 0) onPickUiSize(next)
            }}
          >
            <Toggle value="15">{t('Compact')}</Toggle>
            <Toggle value="17">{t('Default')}</Toggle>
            <Toggle value="19">{t('Large')}</Toggle>
          </ToggleGroup>
        </div>
      </div>
    </Panel>
  )
}

function BehaviorPanel({
  menuBarIcon, idleStop, settingsLoading, menuBarBusy, idleBusy, onToggleMenuBar, onToggleIdleStop,
}: {
  menuBarIcon: boolean
  idleStop: boolean
  settingsLoading: boolean
  menuBarBusy: boolean
  idleBusy: boolean
  onToggleMenuBar: (next: boolean) => void
  onToggleIdleStop: (next: boolean) => void
}) {
  const platform = desktopPlatform()
  const isLinux = platform === 'linux'
  const trayTitle = isLinux ? t('System tray icon') : t('Menu bar icon')
  const trayDesc = isLinux
    ? t('Show running machines and quick controls in the system tray.')
    : t('Show running machines and quick controls in the menu bar.')
  return (
    <Panel flush className="mt-4">
      <div className="stage-panel-divided">
        {platform !== 'windows' ? (
          <div className="flex items-start justify-between gap-4 px-5 py-4">
            <div className="flex min-w-0 items-start gap-2.5">
              <PanelTopIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
              <div className="min-w-0">
                <p className="text-sm font-medium text-foreground">{trayTitle}</p>
                <p className="mt-0.5 text-xs text-muted-foreground">{trayDesc}</p>
              </div>
            </div>
            <Switch
              aria-label={trayTitle}
              checked={menuBarIcon}
              disabled={settingsLoading || menuBarBusy}
              onCheckedChange={v => onToggleMenuBar(Boolean(v))}
            />
          </div>
        ) : null}

        <div className="flex items-start justify-between gap-4 px-5 py-4">
          <div className="flex min-w-0 items-start gap-2.5">
            <PowerOffIcon aria-hidden className="mt-0.5 size-4 shrink-0 text-muted-foreground" />
            <div className="min-w-0">
              <p className="text-sm font-medium text-foreground">{t('Auto-stop idle machines')}</p>
              <p className="mt-0.5 text-xs text-muted-foreground">
                {t('Automatically pause inactive machines to save RAM and battery.')}
              </p>
            </div>
          </div>
          <Switch
            aria-label={t('Auto-stop idle machines')}
            checked={idleStop}
            disabled={settingsLoading || idleBusy}
            onCheckedChange={v => onToggleIdleStop(Boolean(v))}
          />
        </div>
      </div>
    </Panel>
  )
}

export function LookAndFeelStep({
  mode, downloadState, isReady, importing, look, onPickColors, onPickUiSize,
  menuBarIcon, idleStop, settingsLoading, menuBarBusy, idleBusy,
  onToggleMenuBar, onToggleIdleStop, onBack, onNext, onSkip,
}: {
  mode: OnboardingMode
  downloadState: ImageDownloadState
  isReady: boolean
  importing: boolean
  look: Appearance
  onPickColors: (colors: AppearanceColors) => void
  onPickUiSize: (uiSize: number) => void
  menuBarIcon: boolean
  idleStop: boolean
  settingsLoading: boolean
  menuBarBusy: boolean
  idleBusy: boolean
  onToggleMenuBar: (next: boolean) => void
  onToggleIdleStop: (next: boolean) => void
  onBack: () => void
  onNext: () => void
  onSkip: () => void
}) {
  return (
    <section className="mt-6">
      <h1 className="text-2xl font-medium tracking-tight text-foreground">{t('Look & feel')}</h1>
      <p className="mt-1.5 text-sm text-muted-foreground">
        {t('Tune the interface now or change anything later in Settings.')}
      </p>

      {mode === 'local' ? (
        <BackgroundImageStrip downloadState={downloadState} isReady={isReady} importing={importing} />
      ) : null}

      <AppearancePanel look={look} onPickColors={onPickColors} onPickUiSize={onPickUiSize} />
      <BehaviorPanel
        menuBarIcon={menuBarIcon}
        idleStop={idleStop}
        settingsLoading={settingsLoading}
        menuBarBusy={menuBarBusy}
        idleBusy={idleBusy}
        onToggleMenuBar={onToggleMenuBar}
        onToggleIdleStop={onToggleIdleStop}
      />

      <div className="mt-6 flex flex-wrap items-center justify-between gap-3">
        <div className="flex items-center gap-3">
          <Button variant="ghost" size="lg" onClick={onBack}>{t('Back')}</Button>
          <InlineButton
            tone="quiet"
            className="text-2xs text-muted-foreground/60 hover:text-muted-foreground"
            onClick={onSkip}
          >
            {t('Skip setup')}
          </InlineButton>
        </div>
        <Button size="lg" onClick={onNext}>{t('Continue')}</Button>
      </div>
    </section>
  )
}
