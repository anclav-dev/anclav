/* Projects saved on this computer from the machine (`SaveToComputerDialog`)
   whose first sync still runs: their rows read «Copying to this computer…»
   until it ends. Kept while the app runs; a project is forgotten once it is
   synced or failed, so a later sync reads as usual. */

const copying = new Set<string>()

function key(profileId: string, name: string): string {
  return `${profileId}\u0000${name}`
}

export function markFirstCopy(profileId: string, name: string) {
  copying.add(key(profileId, name))
}

export function isFirstCopy(profileId: string, name: string): boolean {
  return copying.has(key(profileId, name))
}

/** Forgets the ones whose first sync ended (`synced` or `error`). */
export function settleFirstCopies(profileId: string, projects: readonly { name: string; state: string }[]) {
  for (const p of projects) {
    if (p.state === 'synced' || p.state === 'error') copying.delete(key(profileId, p.name))
  }
}
