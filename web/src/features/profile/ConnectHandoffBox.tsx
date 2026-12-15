/* App icon renderer and guided launch screen for ConnectEditorDialog. */
import { ArrowLeftIcon, BotIcon, CopyIcon, ExternalLinkIcon } from 'lucide-react'

import type { ExternalAppView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

import { appGuide } from './connect-editor-model'
import { ExternalAppGlyph } from './ExternalAppGlyph'

const PNG_DATA_URL_PREFIX = 'data:image/png;base64,'

/** Renders the real extracted app bundle PNG when available, else a brand SVG glyph or neutral icon. */
export function AppIcon({ app, size = 'md' }: {
  app: Pick<ExternalAppView, 'kind' | 'iconDataUrl'> & { id?: string }
  size?: 'sm' | 'md'
}) {
  const imgSize = size === 'sm' ? 'size-4' : 'size-5'
  const fallbackSize = size === 'sm' ? 'size-3.5' : 'size-4'
  if (app.iconDataUrl?.startsWith(PNG_DATA_URL_PREFIX)) {
    return (
      <img
        src={app.iconDataUrl}
        alt=""
        aria-hidden
        className={`${imgSize} shrink-0 rounded-sm object-contain`}
      />
    )
  }
  return <ExternalAppGlyph id={app.id} kind={app.kind} className={fallbackSize} />
}

export { AppIcon as ExternalAppIcon }

export function ConnectHandoffBox({ app, sshAlias, guestPath, launching, onBack, onLaunch, onCopy, onOpenProviders }: {
  app: ExternalAppView
  sshAlias: string
  guestPath: string
  launching: boolean
  onBack: () => void
  onLaunch: (app: ExternalAppView) => void
  onCopy: (value: string, toast: string) => void
  onOpenProviders?: () => void
}) {
  const guide = appGuide(app, sshAlias, guestPath)
  return (
    <div className="flex flex-col gap-3 rounded-md border border-border/60 bg-muted/40 p-3">
      <div className="flex items-center justify-between gap-2">
        <Button
          variant="ghost"
          aria-label={t('Back to apps')}
          onClick={onBack}
          className="group -ms-1.5 h-auto min-w-0 justify-start gap-2 rounded-sm px-1.5 py-0.5 text-left hover:bg-accent/60"
        >
          <ArrowLeftIcon aria-hidden className="size-4 shrink-0 text-muted-foreground transition-colors group-hover:text-foreground" />
          <AppIcon app={app} />
          <span className="truncate text-sm font-medium text-foreground">{app.title}</span>
        </Button>
        <Button
          size="xs"
          aria-label={t('Open {app}', { app: app.title })}
          disabled={launching}
          onClick={() => onLaunch(app)}
        >
          {launching ? <Spinner size="xs" /> : <ExternalLinkIcon aria-hidden />}
          {t('Open')}
        </Button>
      </div>
      <div className="flex flex-col gap-1.5">
        <CopyRow
          label={t('SSH host')}
          value={sshAlias}
          copyLabel={t('Copy host')}
          toast={t('Copied {host}', { host: sshAlias })}
          onCopy={onCopy}
        />
        <CopyRow
          label={t('Project folder')}
          value={guestPath}
          copyLabel={t('Copy path {path}', { path: guestPath })}
          toast={t('Copied {path}', { path: guestPath })}
          onCopy={onCopy}
        />
        {guide.command ? (
          <CopyRow
            label={guide.command.label}
            value={guide.command.value}
            copyLabel={t('Copy {command}', { command: guide.command.value })}
            toast={t('Copied {command}', { command: guide.command.value })}
            onCopy={onCopy}
          />
        ) : null}
      </div>
      <ol className="flex flex-col gap-1.5 font-sans text-xs text-foreground">
        {guide.steps.map((step, index) => (
          <li key={index} className="flex items-baseline gap-2 leading-relaxed">
            <span className="shrink-0 font-medium text-muted-foreground tabular-nums">{`${index + 1}.`}</span>
            <span className="min-w-0 flex-1"><VisibleText text={step} /></span>
          </li>
        ))}
      </ol>
      {onOpenProviders ? (
        <div className="flex items-center border-t border-border/60 pt-2">
          <InlineButton tone="muted" className="gap-1.5 text-xs" onClick={onOpenProviders}>
            <BotIcon aria-hidden className="size-3.5" />
            {t('Open AI Agents')}
          </InlineButton>
        </div>
      ) : null}
    </div>
  )
}

function CopyRow({ label, value, copyLabel, toast, onCopy }: {
  label: string
  value: string
  copyLabel: string
  toast: string
  onCopy: (value: string, toast: string) => void
}) {
  return (
    <div className="flex items-center justify-between gap-2 rounded-md stage-panel px-2.5 py-1.5">
      <span className="shrink-0 text-xs text-muted-foreground">{label}</span>
      <span className="min-w-0 flex-1 truncate text-right font-mono text-xs text-foreground select-text">
        <VisibleText text={value} />
      </span>
      <Button size="xs" variant="outline" aria-label={copyLabel} onClick={() => onCopy(value, toast)}>
        <CopyIcon aria-hidden />
        {t('Copy')}
      </Button>
    </div>
  )
}
