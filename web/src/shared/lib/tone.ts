/* State shade → a T3 label and banner variant.

   The console's data speaks in «shades» (`riskTone`: good,
   attention, bad, accent), while T3's labels and banners have their own
   variants. The mapping is here, one for the whole console. The accent
   is our orange: in T3 it is the `info` variant, and our `--info` is
   orange. */
export type Tone = 'neutral' | 'ok' | 'warn' | 'bad' | 'accent'

export type BadgeVariant = 'outline' | 'success' | 'warning' | 'error' | 'info'
export type AlertVariant = 'default' | 'success' | 'warning' | 'error' | 'info'

export function badgeVariant(tone: Tone): BadgeVariant {
  return tone === 'ok' ? 'success' : tone === 'warn' ? 'warning'
    : tone === 'bad' ? 'error' : tone === 'accent' ? 'info' : 'outline'
}

export function alertVariant(tone: Tone): AlertVariant {
  return tone === 'ok' ? 'success' : tone === 'warn' ? 'warning'
    : tone === 'bad' ? 'error' : tone === 'accent' ? 'info' : 'default'
}


/** Dot colour by tone. Neutral — no dot, as in T3: the dot appears only
 *  when there's something to say with colour. */
export function dotClass(tone: Tone): string | null {
  return tone === 'ok' ? 'bg-success' : tone === 'warn' ? 'bg-warning'
    : tone === 'bad' ? 'bg-destructive' : tone === 'accent' ? 'bg-info' : null
}
