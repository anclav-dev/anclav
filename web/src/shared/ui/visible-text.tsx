/* Text from a machine with every hidden character shown (`lib/hidden-chars`):
   a control, bidi or zero-width character appears as its code in a small
   mark, so a diff or a path cannot look like something it is not. */
import { textParts } from '~/shared/lib/hidden-chars'

export function VisibleText({ text }: { text: string }) {
  const parts = textParts(text)
  if (parts.length === 0) return null
  if (parts.length === 1 && !parts[0].hidden) return parts[0].text
  return (
    <>
      {parts.map((part, i) => part.hidden ? (
        <span key={i} data-slot="hidden-char" className="rounded-xs bg-muted px-0.5 text-warning-foreground">
          {part.code}
        </span>
      ) : part.text)}
    </>
  )
}
