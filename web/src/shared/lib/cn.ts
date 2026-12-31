/* Joining classes: `cn('px-2', cond && 'px-3')` — the last `px-*` wins, so a
   caller's layout classes override a component's own. */
import { type CxOptions, cx } from 'class-variance-authority'
import { extendTailwindMerge } from 'tailwind-merge'

// Our font sizes, layers, durations, shadows and dialog sizes
// (`styles/theme.css`, `styles/design-tokens.css`) registered so they replace
// the built-in values they compete with instead of being read as colours.
const twMerge = extendTailwindMerge<'dialog-h'>({
  extend: {
    theme: {
      text: ['md', '2xs', '3xs', 'wordmark', 'wordmark-lg'],
      shadow: ['popup', 'dialog', 'control'],
      container: ['dialog-sm', 'dialog-md', 'dialog-lg', 'dialog-xl'],
      ease: ['drawer'],
    },
    classGroups: {
      z: [{ z: ['raised', 'sticky', 'sidebar', 'sheet', 'dialog', 'toast', 'popup', 'tooltip', 'gate'] }],
      duration: [{ duration: ['press', 'hover', 'popup', 'surface'] }],
      'dialog-h': [{ 'dialog-h': ['xs', 'sm', 'md', 'lg', 'xl'] }],
      // The 0.5 px ring is a box-shadow: it competes with the shadow scale.
      shadow: ['hairline', 'hairline-strong'],
    },
  },
})

export function cn(...inputs: CxOptions) {
  return twMerge(cx(inputs))
}
