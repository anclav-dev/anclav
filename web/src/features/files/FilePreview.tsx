/* A file of the machine, read only (veil's file view): a head with its name,
   size and format, «Copy», wrapping and — for Markdown — «Text | View»; its
   text with line numbers and colours by format, a part at a time with «Show
   more» (hidden characters shown by their codes); or an image from memory.
   Anything else says what it is and offers the download. Everything in it is
   data: colours and the Markdown page are built as text, an SVG is text. */
import { Suspense, lazy, useEffect, useMemo, useState } from 'react'
import { CopyIcon, WrapTextIcon } from 'lucide-react'

import { api, type FilePreview as Preview } from '~/shared/api'
import { t } from '~/shared/i18n'
import { codeLanguage, type CodeLanguage } from '~/shared/lib/code-language'
import { visibleText } from '~/shared/lib/hidden-chars'
import { isMacPlatform } from '~/shared/lib/keybindings'
import { useHighlight } from '~/shared/lib/use-highlight'
import { useLoad } from '~/shared/lib/use-load'

import { Button, InlineButton } from '~/shared/ui/button'
import { CodeLines } from '~/shared/ui/code-lines'
import { clipboard } from '~/shared/ui/context-menu'
import { DiffView } from '~/shared/ui/diff-view'
import { showError } from '~/shared/ui/error-toast'
import { FileGlyph } from '~/shared/ui/file-glyph'
import { CodeLinesSkeleton } from '~/shared/ui/surface-skeletons'
import { Spinner } from '~/shared/ui/spinner'
import { showToast } from '~/shared/ui/toast'
import { Toggle } from '~/shared/ui/toggle'
import { Toggle as Segment, ToggleGroup } from '~/shared/ui/toggle-group'
import { Tooltip, TooltipPopup, TooltipTrigger } from '~/shared/ui/tooltip'
import { VisibleText } from '~/shared/ui/visible-text'

import { names } from './paths'
import { useWrapLines } from './view-prefs'
import { Hint } from '~/shared/ui/hint'
import { sizeText } from '~/shared/format'

/** How far «Show more» goes: the core stops there too. */
const PREVIEW_MAX = 16 * 1024 * 1024
/** Past this a Markdown file is only text: a page of megabytes would hold
 *  the window. */
const PAGE_MAX = 512 * 1024
/** Images the core reads by their first bytes; anything else is not drawn. */
const IMAGE_TYPES = new Set(['image/png', 'image/jpeg', 'image/gif', 'image/webp'])

// The Markdown page loads the first time one is shown.
const MarkdownView = lazy(() => import('~/shared/ui/markdown-view').then(m => ({ default: m.MarkdownView })))

/** The preview where the list was: ⌫ goes back to the folder, ⌘↓ downloads,
 *  as in the list. */
export function PreviewPane({ profileId, path, onUp, onDownload }: {
  profileId: string
  path: string
  onUp: () => void
  onDownload: () => void
}) {
  return (
    <div role="region" aria-label={t('File')} tabIndex={0}
      className="flex min-h-0 min-w-0 flex-1 flex-col overflow-hidden rounded-sm @container focus-visible:ring-2 focus-visible:ring-ring focus-visible:ring-inset"
      onKeyDown={e => {
        const mod = isMacPlatform() ? e.metaKey : e.ctrlKey
        if (e.key === 'Backspace') onUp()
        else if (e.key === 'ArrowDown' && mod) onDownload()
        else return
        e.preventDefault()
      }}>
      <FilePreview profileId={profileId} path={path} onDownload={onDownload} />
    </div>
  )
}

function FilePreview({ profileId, path, onDownload }: {
  profileId: string
  path: string
  onDownload: () => void
}) {
  const { state, reload } = useLoad(() => api.filesPreview(profileId, path, 0), `${profileId}:${path}`)
  if (state.status === 'loading') return <Loading />
  if (state.status === 'error') {
    return (
      <div className="flex flex-wrap items-center gap-3 p-4 text-xs">
        <span className="text-muted-foreground"><VisibleText text={state.message} /></span>
        <InlineButton tone="muted" onClick={reload}>{t('Retry')}</InlineButton>
      </div>
    )
  }
  const p = state.value
  if (p.kind === 'text') return <TextView key={path} profileId={profileId} path={path} first={p} />
  if (p.kind === 'image' && IMAGE_TYPES.has(p.mime)) {
    return (
      <div className="flex min-h-0 flex-1 items-center justify-center overflow-auto p-4 animate-fade-in motion-reduce:animate-none">
        <img src={`data:${p.mime};base64,${p.data}`} alt="" className="max-h-full max-w-full object-contain" />
      </div>
    )
  }
  return (
    <div className="flex flex-wrap items-center gap-3 p-4 text-xs text-muted-foreground">
      <span>
        {p.kind === 'tooLarge'
          ? t('An image of {size} is too large to show.', { size: sizeText(p.size) })
          : t('Nothing to show: not text or an image ({size}).', { size: sizeText(p.size) })}
      </span>
      <Button size="xs" variant="outline" onClick={onDownload}>{t('Copy to this computer…')}</Button>
    </div>
  )
}

const PREVIEW_SKELETON_DELAY_MS = 120

function Loading({ withHeader = true }: { withHeader?: boolean }) {
  const [shown, setShown] = useState(false)
  useEffect(() => {
    const timer = setTimeout(() => setShown(true), PREVIEW_SKELETON_DELAY_MS)
    return () => clearTimeout(timer)
  }, [])
  if (!shown) return <div className="min-h-0 flex-1" />
  return (
    <div className="flex min-h-0 flex-1 flex-col animate-fade-in motion-reduce:animate-none">
      <CodeLinesSkeleton withHeader={withHeader} lines={withHeader ? 8 : 6} label={t('Loading the file')} />
    </div>
  )
}

function TextView({ profileId, path, first }: {
  profileId: string
  path: string
  first: Extract<Preview, { kind: 'text' }>
}) {
  const name = names(path).at(-1) ?? path
  const [text, setText] = useState(first.text)
  const [next, setNext] = useState(first.next)
  const [loading, setLoading] = useState(false)
  const [wrap, setWrap] = useWrapLines()
  const language = useMemo(() => codeLanguage(name, first.text.split('\n', 1)[0] ?? ''), [name, first.text])
  const canPage = language?.id === 'markdown' && text.length <= PAGE_MAX
  const canDiff = language?.id === 'diff' && text.length <= PAGE_MAX
  const [page, setPage] = useState(true)
  const asPage = canPage && page
  const asDiff = canDiff && page
  const painted = useHighlight(text, asPage || asDiff ? null : language?.id ?? null)
  // Lines, not one text: a line break is the text's own, never a hidden mark.
  const lines = useMemo(() => text.split('\n'), [text])
  const more = next < first.size && next < PREVIEW_MAX
  const showMore = () => {
    setLoading(true)
    api.filesPreview(profileId, path, next).then(p => {
      if (p.kind === 'text') {
        setText(x => x + p.text)
        setNext(p.next)
      } else {
        setNext(first.size)
      }
    }, showError).finally(() => setLoading(false))
  }
  const copy = () => {
    clipboard.write(text).then(
      () => showToast(more ? t('Copied the part shown: {shown}', { shown: sizeText(next) }) : t('Copied')),
      showError,
    )
  }
  return (
    <div className="flex min-h-0 flex-1 flex-col animate-fade-in motion-reduce:animate-none">
      <TextHead path={path} name={name} size={first.size} language={language} onCopy={copy}
        page={canPage || canDiff ? page : null} pageLabel={canDiff ? t('Diff') : t('View')} onPage={setPage}
        wrap={asPage || asDiff ? null : wrap} onWrap={setWrap} />
      <div className="min-h-0 flex-1 overflow-auto">
        {asPage ? <Suspense fallback={<Loading withHeader={false} />}><MarkdownView source={text} /></Suspense>
          : asDiff ? <div className="p-3"><DiffView patch={text} path={name} defaultWrap={wrap} /></div>
            : <CodeLines lines={lines} painted={painted} wrap={wrap} />}
        {more ? (
          <div className="flex items-center gap-2 px-4 pb-3 text-xs text-muted-foreground">
            <span>{t('Shown {shown} of {size}', { shown: sizeText(next), size: sizeText(first.size) })}</span>
            <InlineButton tone="quiet" disabled={loading} onClick={showMore}>{t('Show more')}</InlineButton>
            {loading ? <Spinner className="size-3.5" /> : null}
          </div>
        ) : null}
      </div>
    </div>
  )
}

/** The file's head: what it is, and how it is shown. `page`/`wrap` — `null`
 *  where the choice does not apply. */
function TextHead({ path, name, size, language, onCopy, page, pageLabel, onPage, wrap, onWrap }: {
  path: string
  name: string
  size: number
  language: CodeLanguage | null
  onCopy: () => void
  page: boolean | null
  pageLabel: string
  onPage: (page: boolean) => void
  wrap: boolean | null
  onWrap: (wrap: boolean) => void
}) {
  const wrapLabel = t('Wrap lines')
  const copyLabel = t('Copy', undefined, 'ru2')
  const pageHint = pageLabel === t('Diff') ? t('The changes, as added and removed lines') : t('The formatted page, as it reads')
  const dir = path.length > name.length ? path.slice(0, path.length - name.length) : ''
  return (
    <div className="flex h-9 min-w-0 shrink-0 items-center gap-2 overflow-hidden border-b border-border/60 px-3 text-xs">
      <FileGlyph name={name} />
      <Hint align="start" text={visibleText(path)}>
        <span className="hidden min-w-0 truncate @[380px]:inline">
          {dir ? <span className="font-mono text-muted-foreground"><VisibleText text={dir} /></span> : null}
          <span className="font-medium text-foreground"><VisibleText text={name} /></span>
        </span>
      </Hint>
      <Hint text={t('File size, and the language its text is coloured as')}>
        <span className="min-w-0 truncate text-muted-foreground tabular-nums">
          {sizeText(size)} · {language?.label ?? t('Plain text')}
        </span>
      </Hint>
      <div className="ms-auto flex shrink-0 items-center gap-1">
        {page !== null ? (
          <ToggleGroup aria-label={t('Show as')} value={[page ? 'page' : 'text']}
            onValueChange={v => { if (v[0]) onPage(v[0] === 'page') }}>
            <Hint text={t('The raw text, with line numbers')}><Segment value="text">{t('Text')}</Segment></Hint>
            <Hint text={pageHint}><Segment value="page">{pageLabel}</Segment></Hint>
          </ToggleGroup>
        ) : null}
        {wrap !== null ? (
          <Tooltip>
            <TooltipTrigger
              render={<Toggle size="xs" variant="ghost" pressed={wrap} onPressedChange={onWrap} aria-label={wrapLabel} />}
            >
              <WrapTextIcon aria-hidden />
              <span className="hidden @[320px]:inline">{wrapLabel}</span>
            </TooltipTrigger>
            <TooltipPopup side="top" hint={t('Break long lines to fit, instead of scrolling sideways')}>{wrapLabel}</TooltipPopup>
          </Tooltip>
        ) : null}
        <Tooltip>
          <TooltipTrigger
            render={<Button size="xs" variant="ghost" onClick={onCopy} aria-label={copyLabel} />}
          >
            <CopyIcon aria-hidden />
            <span className="hidden @[320px]:inline">{copyLabel}</span>
          </TooltipTrigger>
          <TooltipPopup side="top" hint={t('Copy the text; only the loaded part of a long file')}>{copyLabel}</TooltipPopup>
        </Tooltip>
      </div>
    </div>
  )
}
