/* High-variation readable short profile name generator (`adj-noun`):
   64 crisp adjectives × 64 crisp nouns = 4,096 distinct combinations,
   avoiding case-insensitive collisions with existing profile names. */

export const NAME_ADJECTIVES = [
  'amber', 'ashen', 'azure', 'birch', 'brisk', 'bronze', 'calm', 'cedar',
  'cinder', 'clear', 'cobalt', 'copper', 'coral', 'crisp', 'cyan', 'dusk',
  'ember', 'fern', 'flint', 'frost', 'gilded', 'glade', 'granite', 'hazel',
  'indigo', 'iron', 'ivory', 'jade', 'keen', 'larch', 'linen', 'lunar',
  'maple', 'misty', 'mossy', 'noble', 'ochre', 'olive', 'onyx', 'opal',
  'pebble', 'pine', 'placid', 'quartz', 'quiet', 'rapid', 'river', 'russet',
  'sable', 'sage', 'scarlet', 'silver', 'slate', 'solar', 'spruce', 'steady',
  'stone', 'swift', 'teal', 'timber', 'topaz', 'velvet', 'verdant', 'willow',
] as const

export const NAME_NOUNS = [
  'acorn', 'alder', 'anvil', 'arch', 'badger', 'beacon', 'brook', 'cairn',
  'canyon', 'cliff', 'cloud', 'comet', 'crane', 'crest', 'crow', 'delta',
  'drift', 'dune', 'eagle', 'falcon', 'field', 'finch', 'fjord', 'flame',
  'flint', 'forge', 'fox', 'grove', 'harbor', 'hawk', 'heath', 'heron',
  'hollow', 'horizon', 'island', 'jay', 'kestrel', 'knoll', 'lago', 'lark',
  'ledge', 'lynx', 'marsh', 'meadow', 'mesa', 'moor', 'orbit', 'osprey',
  'otter', 'owl', 'peak', 'plume', 'pond', 'quail', 'rapids', 'raven',
  'ridge', 'robin', 'shoal', 'spark', 'spire', 'trail', 'vale', 'wren',
] as const

const MAX_ATTEMPTS = 96

function pickIndex(len: number, random: () => number): number {
  const n = Math.floor(random() * len)
  return Math.max(0, Math.min(len - 1, n))
}

/** Generates a readable `adj-noun` name not colliding (case-insensitively) with `existingNames`. */
export function generateProfileName(
  existingNames: Iterable<string> = [],
  random: () => number = Math.random,
): string {
  const taken = new Set<string>()
  for (const name of existingNames) {
    const trimmed = name.trim().toLowerCase()
    if (trimmed) taken.add(trimmed)
  }

  for (let i = 0; i < MAX_ATTEMPTS; i++) {
    const adj = NAME_ADJECTIVES[pickIndex(NAME_ADJECTIVES.length, random)]
    const noun = NAME_NOUNS[pickIndex(NAME_NOUNS.length, random)]
    const candidate = `${adj}-${noun}`
    if (!taken.has(candidate)) return candidate
  }

  // Deterministic scan fallback if random attempts collide in a huge set.
  for (const adj of NAME_ADJECTIVES) {
    for (const noun of NAME_NOUNS) {
      const candidate = `${adj}-${noun}`
      if (!taken.has(candidate)) return candidate
    }
  }

  const base = `${NAME_ADJECTIVES[pickIndex(NAME_ADJECTIVES.length, random)]}-${NAME_NOUNS[pickIndex(NAME_NOUNS.length, random)]}`
  for (let n = 2; ; n++) {
    const candidate = `${base}-${n}`
    if (!taken.has(candidate)) return candidate
  }
}
