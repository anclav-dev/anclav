/* Live responsive viewport sizing for the profile browser (ADR 0009, 0013):
   fills 100% of its stage edge-to-edge at crisp 1:1 native pixels whenever
   `MIN_BROWSER <= stage <= avail`, clamps `Xvnc <= avail` when `stage > avail`,
   and scales down a minimum-width aspect-preserving virtual desktop when the
   stage is narrower than Firefox's toolbar chrome so nothing clips on the right. */

/** Minimum virtual desktop width so Firefox reports a plausible desktop viewport (never mobile-sized). */
export const MIN_BROWSER_WIDTH = 1024
/** Minimum virtual desktop height for plausible desktop chrome + content area. */
export const MIN_BROWSER_HEIGHT = 640

export type ViewportSize = { width: number; height: number }

export type ViewportPlan = {
  /** Target Xvnc framebuffer size (always strictly `<= avail` when `avail` is known). */
  target: ViewportSize
  /** Whether the stage exceeds `avail` on at least one axis. */
  exceedsAvail: boolean
  /** Whether `target` differs from `stage` (either `stage > avail` or narrow `stage < MIN_BROWSER`). */
  needsScaling: boolean
  /** Whether the live framebuffer already matches `target` and should scale to fill the stage. */
  scaleToStage: boolean
  /** CSS size for the noVNC host container (`<div ref={screen}>`). */
  hostStyle: { width: number; height: number } | { width: '100%'; height: '100%' }
  /** Whether noVNC should send `SetDesktopSize` to Xvnc. */
  resizeSession: boolean
  /** Whether noVNC should scale the framebuffer to fit the stage. */
  scaleViewport: boolean
}

/** Exact integer dimensions for the noVNC host container inside `stage`:
 *  - `MIN_BROWSER <= stage <= avail`: crisp 1:1 edge-to-edge native pixels.
 *  - `stage > avail` on either axis: uniformly scales `[sw, sh]` down to fit
 *    inside `avail` while preserving the exact aspect ratio of `stage` so
 *    `scaleViewport` fills 100% edge-to-edge with zero letterboxing bars.
 *  - Narrow/short `stage < MIN_BROWSER`: scales up with matching aspect ratio
 *    (capped `<= avail`) so Firefox keeps a plausible desktop viewport. */
export function clampViewport(
  stage: [number, number] | null,
  avail: [number, number] | null,
): ViewportSize | null {
  if (!stage) return null
  const sw = Math.floor(stage[0])
  const sh = Math.floor(stage[1])
  if (sw <= 0 || sh <= 0) return null
  const rawAw = avail ? Math.floor(avail[0]) : 0
  const rawAh = avail ? Math.floor(avail[1]) : 0
  const aw = rawAw > 0 && rawAh > 0 ? rawAw : Number.POSITIVE_INFINITY
  const ah = rawAw > 0 && rawAh > 0 ? rawAh : Number.POSITIVE_INFINITY
  if (sw > aw || sh > ah) {
    const k = Math.min(aw / sw, ah / sh)
    return {
      width: Math.min(aw, Math.max(1, Math.round(sw * k))),
      height: Math.min(ah, Math.max(1, Math.round(sh * k))),
    }
  }
  const minW = Math.min(MIN_BROWSER_WIDTH, aw)
  const minH = Math.min(MIN_BROWSER_HEIGHT, ah)
  if (sw < minW || sh < minH) {
    const k = Math.max(minW / sw, minH / sh)
    return {
      width: Math.min(aw, Math.round(sw * k)),
      height: Math.min(ah, Math.round(sh * k)),
    }
  }
  return { width: sw, height: sh }
}

/** Computes the exact container sizing and noVNC resize/scale mode for the
 *  current stage, persona `avail`, and live framebuffer size `fb`:
 *  - `MIN_BROWSER <= stage <= avail`: crisp 1:1 native pixels (`scaleViewport = false`, `resizeSession = true`).
 *  - `needsScaling` (`stage > avail` or narrow `stage < MIN_BROWSER`) while `fb !== target`:
 *    size container to `target` (`<= avail`) with `resizeSession = true` so `Xvnc` resizes cleanly first.
 *  - `needsScaling` once `fb` reaches `target` (±8 px for Xvnc alignment): freeze `resizeSession = false`,
 *    expand container to `100% × 100%`, and enable `scaleViewport = true` for edge-to-edge fill. */
export function planViewport(
  stage: [number, number] | null,
  avail: [number, number] | null,
  fb: [number, number] | null,
): ViewportPlan | null {
  const target = clampViewport(stage, avail)
  if (!stage || !target) return null
  const sw = Math.floor(stage[0])
  const sh = Math.floor(stage[1])
  const exceedsAvail = target.width < sw || target.height < sh
  const needsScaling = target.width !== sw || target.height !== sh
  const fbMatchesTarget = fb !== null
    && Math.abs(fb[0] - target.width) <= 8
    && Math.abs(fb[1] - target.height) <= 8
  const scaleToStage = needsScaling && fbMatchesTarget
  if (scaleToStage) {
    return {
      target,
      exceedsAvail,
      needsScaling,
      scaleToStage,
      hostStyle: { width: '100%', height: '100%' },
      resizeSession: false,
      scaleViewport: true,
    }
  }
  return {
    target,
    exceedsAvail,
    needsScaling,
    scaleToStage,
    hostStyle: { width: target.width, height: target.height },
    resizeSession: true,
    scaleViewport: false,
  }
}

/** Applies the resize/scale flags to an `RFB` view in safe order so `Xvnc`
 *  never receives a `SetDesktopSize` larger than `avail`. */
export function applyViewportMode(
  view: { resizeSession: boolean; scaleViewport: boolean },
  scaleToStage: boolean,
): void {
  if (scaleToStage) {
    view.resizeSession = false
    view.scaleViewport = true
  } else {
    view.scaleViewport = false
    view.resizeSession = true
  }
}
