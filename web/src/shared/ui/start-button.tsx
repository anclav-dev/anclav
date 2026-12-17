/* The button that turns a machine on: the play mark before its words (a
   spinner in its place while it starts), sized by the button like any icon.
   Every «Start» in the app is this one button, so they all read the same. */
import type { ComponentProps } from 'react'
import { PlayIcon } from 'lucide-react'

import { t } from '~/shared/i18n'

import { Button } from './button'
import { Spinner } from './spinner'

export function StartButton({ busy = false, children, ...props }: ComponentProps<typeof Button> & {
  /** The machine is starting: a spinner stands where the play mark is. */
  busy?: boolean
}) {
  return (
    <Button {...props}>
      {busy ? <Spinner /> : <PlayIcon aria-hidden data-start-mark />}
      {children ?? t('Start')}
    </Button>
  )
}
