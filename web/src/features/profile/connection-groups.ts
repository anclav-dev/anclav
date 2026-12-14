/* Connections in a row that are the same (host, port, verdict and reason) show
   as one line with their count («×6»): a program retrying a refused host fills
   no screen. The newest time is kept, the bytes add up. Pure rules, no React. */
import type { ConnectionRow } from '~/shared/api'

export type ConnectionGroup = { row: ConnectionRow; count: number }

function same(a: ConnectionRow, b: ConnectionRow): boolean {
  return a.host === b.host && a.port === b.port && a.verdict === b.verdict && a.why === b.why
    && a.preset === b.preset
}

/** `rows` newest first, as the core sends them. */
export function grouped(rows: ConnectionRow[]): ConnectionGroup[] {
  const out: ConnectionGroup[] = []
  for (const row of rows) {
    const last = out.at(-1)
    if (last && same(last.row, row)) {
      last.count += 1
      last.row = { ...last.row, bytes: last.row.bytes + row.bytes }
    } else out.push({ row, count: 1 })
  }
  return out
}
