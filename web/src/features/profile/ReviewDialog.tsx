/* A project file held for review (ADR 0006): the machine changed a file that
   tools on this computer run by themselves. The dialog shows how the machine's
   version differs from the file here; «Accept» applies exactly that version
   (a newer one is refused), and the next sync brings it here. A version the
   dialog cannot show (not text, or too long) is never accepted here: only in
   the terminal, where `anclav project diff` shows it. */
import { useEffect, useRef, useState } from 'react'

import { api, errorMessage, type ReviewView } from '~/shared/api'
import { t } from '~/shared/i18n'
import { Button } from '~/shared/ui/button'
import { DiffView } from '~/shared/ui/diff-view'
import {
  Dialog, DialogClose, DialogDescription, DialogFooter, DialogHeader, DialogPanel, DialogPopup, DialogTitle,
} from '~/shared/ui/dialog'
import { CodeLinesSkeleton } from '~/shared/ui/surface-skeletons'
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
  const [acceptingFor, setAcceptingFor] = useState<ReviewTarget | null>(null)
  const mountedRef = useRef(true)
  const targetSeqRef = useRef(0)

  useEffect(() => {
    mountedRef.current = true
    return () => {
      mountedRef.current = false
      targetSeqRef.current += 1
    }
  }, [])

  useEffect(() => {
    targetSeqRef.current += 1
    if (!target) return
    let current = true
    api.projectReview(profileId, target.project, target.path).then(
      review => { if (current) setShown({ target, review }) },
      (e: unknown) => { if (current) setFailed({ target, text: errorMessage(e) }) },
    )
    return () => {
      current = false
      targetSeqRef.current += 1
    }
  }, [profileId, target])

  const review = shown && shown.target === target ? shown.review : null
  const error = failed && failed.target === target ? failed.text : ''
  const accepting = target !== null && acceptingFor === target
  /** Only a version the person can read here is accepted here. */
  const shownWhole = review !== null && review.diff !== null
  const accept = () => {
    if (!target || !review || !shownWhole || accepting) return
    const currentTarget = target
    const seq = targetSeqRef.current
    const isCurrent = () => mountedRef.current && targetSeqRef.current === seq
    setAcceptingFor(currentTarget)
    api.projectAccept(profileId, currentTarget.project, currentTarget.path, review.hash)
      .then(
        () => {
          if (!isCurrent()) return
          setAcceptingFor(null)
          onClose()
        },
        (e: unknown) => {
          if (isCurrent()) setFailed({ target: currentTarget, text: errorMessage(e) })
        },
      )
      .finally(() => {
        if (isCurrent()) setAcceptingFor(curr => (curr === currentTarget ? null : curr))
      })
  }

  return (
    <Dialog open={target !== null} onOpenChange={open => { if (!open && !accepting) onClose() }}>
      <DialogPopup fixedHeight className="max-w-dialog-xl dialog-h-xl">
        <DialogHeader>
          <DialogTitle className="font-mono [overflow-wrap:anywhere]">{target ? <VisibleText text={target.path} /> : null}</DialogTitle>
          <DialogDescription>
            {t('The machine changed this file, and tools on this computer run it by themselves. It reaches this computer only if you accept this version.')}
          </DialogDescription>
        </DialogHeader>
        <DialogPanel className="flex min-h-0 flex-col">
          {error ? <span className="text-xs text-destructive-foreground">{error}</span>
            : review && target ? <Diff review={review} path={target.path} />
              : <CodeLinesSkeleton withHeader lines={SKELETON_LINES} label={t('Loading the machine’s version')} />}
        </DialogPanel>
        <DialogFooter>
          <DialogClose disabled={accepting} render={<Button variant="ghost" />}>{t('Cancel')}</DialogClose>
          <Button disabled={!shownWhole || accepting} onClick={accept}>
            {accepting ? <Spinner /> : null}
            {t('Accept')}
          </Button>
        </DialogFooter>
      </DialogPopup>
    </Dialog>
  )
}

/** The unified / side-by-side diff in Veil style: syntax-highlighted with
 *  word-level accents, 3px change bars, dual line numbers, and `<VisibleText />`
 *  so hidden characters show as their codes and nothing sits out of sight. */
function Diff({ review, path }: { review: ReviewView; path: string }) {
  if (review.diff === null) {
    return <span className="text-xs text-muted-foreground">{t('Not text, or too long to show here: review it with anclav project diff.')}</span>
  }
  if (review.diff === '') {
    return <span className="text-xs text-muted-foreground">{t('The same as the file on this computer.')}</span>
  }
  return (
    <DiffView
      patch={review.diff}
      path={path}
      fromSideLabel={t('This computer')}
      toSideLabel={t('The machine')}
      defaultWrap
      className="min-h-0 flex-1"
    />
  )
}
