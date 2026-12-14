/* Which of the installed fonts the terminal offers: those whose letters all
   take the same width. The system lists a family as fixed-pitch when any one of
   its faces says so, which lets proportional families in (a CJK font with a
   monospaced weight), so each family is measured: a narrow «i», a wide «W»
   and an «m» must advance the same. */
const SAMPLE_SIZE = 32
const LETTERS = ['i', 'W', 'm', '.']
const TOLERANCE = 0.01

let canvas: CanvasRenderingContext2D | null | undefined

function advances(family: string): number[] | null {
  canvas ??= document.createElement('canvas').getContext('2d')
  if (!canvas) return null
  canvas.font = `${SAMPLE_SIZE}px "${family.replaceAll('"', '')}", sans-serif`
  return LETTERS.map(letter => canvas!.measureText(letter).width)
}

/** Whether the family's letters are all of one width. A family that cannot be
 *  measured (no canvas) is kept, as the system listed it. */
export function isMonospaced(family: string): boolean {
  const widths = advances(family)
  if (!widths) return true
  return Math.max(...widths) - Math.min(...widths) < SAMPLE_SIZE * TOLERANCE
}
