/* How a secret store stands, in words (ADR 0021): its state as a status line's
   tone and headline. */
import type { StoreRow } from '~/shared/api'
import { t } from '~/shared/i18n'
import type { Tone } from '~/shared/lib/tone'

export function stateWords(row: StoreRow): { tone: Tone; headline: string } {
  switch (row.state) {
    case 'ready': return { tone: 'ok', headline: t('Ready') }
    case 'locked': return { tone: 'warn', headline: t('Locked') }
    case 'signedOut': return { tone: 'warn', headline: t('Not signed in') }
    case 'noProgram': return { tone: 'neutral', headline: t('Command line not installed') }
  }
}
