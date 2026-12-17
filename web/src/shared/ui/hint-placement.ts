/* Where a hover hint goes (docs/DESIGN.md §15): always whole inside the
   window. It flips to the other side of its control when there is no room,
   and slides along the control (instead of flipping its alignment) so a hint
   on a control at the window's edge is moved in, never cut; its width never
   exceeds the room there is (`--available-width`, `tooltip.tsx`). */

/** Base UI positioner `collisionAvoidance` for every hint. */
export const HINT_COLLISION_AVOIDANCE = { side: 'flip', align: 'shift', fallbackAxisSide: 'end' } as const
