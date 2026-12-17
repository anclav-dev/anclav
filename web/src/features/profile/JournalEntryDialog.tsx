/* One request of the journal: its request and its answer (a stream as the
   one message it carried), pretty JSON line by line with long lines folded,
   and their headers, secrets already taken out by the machine's process. A
   dialog of a fixed size; long bodies show a part at a time. */
import { useEffect, useState } from 'react'

import { api, errorMessage, type JournalBody, type JournalEntry } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button, InlineButton } from '~/shared/ui/button'
import {
  DialogClose, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { Fold } from '~/shared/ui/fold'
import { Skeleton } from '~/shared/ui/skeleton'
import { CodeLinesSkeleton } from '~/shared/ui/surface-skeletons'
import { Tabs, TabsList, TabsPanel, TabsTab } from '~/shared/ui/tabs'
import { VisibleText } from '~/shared/ui/visible-text'
import { clockText, spanText } from '~/shared/format'

import { statusWord, tokenWords } from './journal-words'

/** Lines shown at first, and added by «Show more». */
const LINES = 400
/** A line longer than this is folded to its start. */
const LONG_LINE = 240

type Side = 'request' | 'response'

export function JournalEntryDialog({ profileId, row }: { profileId: string; row: number }) {
  const [entry, setEntry] = useState<JournalEntry | null | { error: string } | undefined>(undefined)
  const [side, setSide] = useState<Side>('response')
  useEffect(() => {
    let live = true
    api.journalEntry(profileId, row).then(e => { if (live) setEntry(e) },
      (e: unknown) => { if (live) setEntry({ error: errorMessage(e) }) })
    return () => { live = false }
  }, [profileId, row])
  const e = entry && 'row' in entry ? entry : null
  const r = e?.row
  return (
    <DialogPopup fixedHeight className="max-w-dialog-xl dialog-h-xl">
      <DialogHeader>
        <DialogTitle>{r ? <VisibleText text={r.model ?? r.host} /> : t('Request')}</DialogTitle>
        {r ? (
          <span className="truncate text-xs text-muted-foreground">
            <VisibleText text={[clockText(r.atMs, { seconds: true }), r.tool, r.provider, `${r.method} ${r.host}${r.path}`, tokenWords(r), spanText(r.durationMs),
              statusWord(r), r.stop].filter(Boolean).join(' · ')} />
          </span>
        ) : null}
      </DialogHeader>
      <DialogPanel>
        {entry === undefined ? (
          <div role="status" aria-busy="true" aria-label={t('Loading the request')} className="flex flex-col gap-3">
            <div className="flex items-center gap-4 border-b border-border/60 pb-2">
              <Skeleton className="h-3.5 w-16" />
              <Skeleton className="h-3.5 w-16" />
            </div>
            <Skeleton className="h-3.5 w-28" />
            <div className="rounded-md border border-border/60 bg-field">
              <CodeLinesSkeleton withHeader={false} lines={8} decorative />
            </div>
          </div>
        )
          : entry === null ? <span className="text-xs text-muted-foreground">{t('This request is no longer in the journal.')}</span>
            : 'error' in entry ? <span className="text-xs text-muted-foreground"><VisibleText text={entry.error} /></span>
              : (
                <Tabs value={side} onValueChange={setSide}>
                  <TabsList>
                    <TabsTab value="request">{t('Request')}</TabsTab>
                    <TabsTab value="response">{t('Answer')}</TabsTab>
                  </TabsList>
                  <TabsPanel value="request"><Body body={entry.request} /></TabsPanel>
                  <TabsPanel value="response"><Body body={entry.response} /></TabsPanel>
                </Tabs>
              )}
      </DialogPanel>
      <DialogFooter>
        <DialogClose render={<Button variant="ghost" />}>{t('Close')}</DialogClose>
      </DialogFooter>
    </DialogPopup>
  )
}

function Body({ body }: { body: JournalBody }) {
  const [shown, setShown] = useState(LINES)
  const lines = body.text ? body.text.split('\n') : []
  return (
    <div className="flex flex-col gap-3 pt-3">
      <Fold title={t('Headers ({n})', { n: body.headers.length })}>
        <div className="flex flex-col font-mono">
          {body.headers.map(([k, v], i) => (
            <span key={`${k}-${i}`}>
              <span className="text-foreground"><VisibleText text={k} /></span>: <VisibleText text={v} />
            </span>
          ))}
        </div>
      </Fold>
      {body.events !== null ? (
        <span className="text-xs text-muted-foreground">{t('Assembled from {n} stream events', { n: body.events })}</span>
      ) : null}
      {lines.length === 0 ? <span className="text-xs text-muted-foreground">{t('No body.')}</span> : (
        <div className="flex flex-col rounded-md border border-border/60 bg-field p-3 font-mono text-xs whitespace-pre-wrap [overflow-wrap:anywhere] select-text">
          {lines.slice(0, shown).map((line, i) => <Line key={i} text={line} />)}
        </div>
      )}
      {lines.length > shown ? (
        <InlineButton tone="quiet" className="self-start" onClick={() => setShown(shown + LINES)}>
          {t('Show more')}
        </InlineButton>
      ) : null}
      {body.cut ? <span className="text-xs text-muted-foreground">{t('Cut: the journal keeps the first megabyte of a body.')}</span> : null}
    </div>
  )
}

function Line({ text }: { text: string }) {
  const [whole, setWhole] = useState(false)
  if (whole || text.length <= LONG_LINE) return <span>{text ? <VisibleText text={text} /> : ' '}</span>
  return (
    <span>
      <VisibleText text={text.slice(0, LONG_LINE)} />…{' '}
      <InlineButton tone="quiet" onClick={() => setWhole(true)}>{t('{n} characters more', { n: text.length - LONG_LINE })}</InlineButton>
    </span>
  )
}
