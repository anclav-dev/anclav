/* A project file held for review (ADR 0006): the machine changed a file that
   tools on this computer run by themselves. The dialog shows how the machine's
   version differs from the file here; «Accept» applies exactly that version
   (a newer one is refused), and the next sync brings it here. A version the
   dialog cannot show (not text, or too long) is never accepted here: only in
   the terminal, where `anclav project diff` shows it. */
import { useEffect, useState } from 'react'

import { api, errorMessage, type ReviewView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { cn } from '~/shared/lib/cn'
import { Button } from '~/shared/ui/button'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { RowsSkeleton } from '~/shared/ui/skeleton'
import { Spinner } from '~/shared/ui/spinner'
import { VisibleText } from '~/shared/ui/visible-text'

/** The file being reviewed: a project's name and the path in it. */
export type ReviewTarget = { project: string; path: string }

/** Lines the skeleton shows while the machine's version comes. */
const SKELETON_LINES = 6

export function ReviewDialog({ profileId, target, onClose }: {
  profileId: string
  /** Open while there is one. */
  target: ReviewTarget | null
  onClose: () => void
}) {
  const [shown, setShown] = useState<{ target: ReviewTarget; review: ReviewView } | null>(null)
  // A failure belongs to the file it was for: another file opens clean.
  const [failed, setFailed] = useState<{ target: ReviewTarget; text: string } | null>(null)
  const [accepting, setAccepting] = useState(false)

  useEffect(() => {
    if (!target) return
    let current = true
    api.projectReview(profileId, target.project, target.path).then(
      review => { if (current) setShown({ target, review }) },
      (e: unknown) => { if (current) setFailed({ target, text: errorMessage(e) }) },
    )
    return () => { current = false }
  }, [profileId, target])

  const review = shown && shown.target === target ? shown.review : null
  const error = failed && failed.target === target ? failed.text : ''
  /** Only a version the person can read here is accepted here. */
  const shownWhole = review !== null && review.diff !== null
  const accept = () => {
    if (!target || !review || !shownWhole || accepting) return
    setAccepting(true)
    api.projectAccept(profileId, target.project, target.path, review.hash)
      .then(onClose, (e: unknown) => setFailed({ target, text: errorMessage(e) }))
      .finally(() => setAccepting(false))
  }

  return (
    <Dialog open={target !== null} onOpenChange={open => { if (!open) onClose() }}>
      <DialogPopup fixedHeight className="max-w-dialog-lg dialog-h-lg">
        <DialogHeader>
          <DialogTitle className="font-mono [overflow-wrap:anywhere]">{target ? <VisibleText text={target.path} /> : null}</DialogTitle>
          <DialogDescription>
            {t('The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel>
          {error ? <span className="text-xs text-destructive-foreground">{error}</span>
            : review ? <Diff review={review} />
              : <RowsSkeleton rows={SKELETON_LINES} label={t('Loading the machine’s version')} />}
        </DialogPanel>
        <DialogFooter>
          <DialogClose render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={!shownWhole || accepting} onClick={accept}>
            {accepting ? <Spinner /> : null}
            {t('Accept')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

/** The unified diff, its added and removed lines marked. Long lines wrap and
 *  hidden characters show as their codes: nothing of the machine's version
 *  sits out of sight. Its two header lines name the sides in the person's
 *  language (the file's path is the dialog's). */
function Diff({ review }: { review: ReviewView }) {
  if (review.diff === null) {
    return <span className="text-xs text-muted-foreground">{t('Not text, or too long to show here: review it with anclav project diff.')}</span>
  }
  if (review.diff === '') {
    return <span className="text-xs text-muted-foreground">{t('The same as the file on this computer.')}</span>
  }
  const lines = review.diff.replace(/\n$/, '').split('\n')
  return (
    <pre className="rounded-md border border-border/60 bg-field p-3 font-mono text-xs text-foreground">
      {lines.map((line, i) => {
        const isFromHeader = i === 0 && line.startsWith('--- ')
        const isToHeader = i === 1 && line.startsWith('+++ ')
        const isHeader = isFromHeader || isToHeader
        const isHunk = line.startsWith('@@')
        const shown = isFromHeader ? `--- ${t('This computer')}`
          : isToHeader ? `+++ ${t('The machine')}`
            : line
        return (
          <div key={i} className={cn(
            '-mx-1.5 rounded-xs px-1.5 whitespace-pre-wrap [overflow-wrap:anywhere]',
            !isHeader && line.startsWith('+') && 'bg-success/16 text-success-foreground',
            !isHeader && line.startsWith('-') && 'bg-destructive/16 text-destructive-foreground',
            (isHeader || isHunk) && 'text-muted-foreground',
          )}>{shown ? <VisibleText text={shown} /> : ' '}</div>
        )
      })}
    </pre>
  )
}
