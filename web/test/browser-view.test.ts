/* The browser viewport fills 100% of its pane/window edge-to-edge at crisp 1:1
   native pixels when `stage <= avail`, and strictly clamps `Xvnc <= avail` while
   smoothly aspect-fit scaling once `fb` reaches the clamped target when `stage > avail`. */
import { strict as assert } from 'node:assert'
import { describe, it } from 'node:test'

import {
  applyViewportMode, clampViewport, MIN_BROWSER_HEIGHT, MIN_BROWSER_WIDTH, planViewport,
} from '../src/features/browser/view-crop.ts'

describe('the browser window’s live responsive viewport', () => {
  it('fills 100% edge-to-edge in desktop panes and maximized panes when MIN_BROWSER <= stage <= avail', () => {
    // Desktop pane inside a 1920x1080 persona: zero black bars, crisp 1:1.
    assert.deepEqual(clampViewport([1120, 920], [1920, 1080]), { width: 1120, height: 920 })
    // Maximized pane inside a 2560x1440 persona: exact 1:1 fill.
    assert.deepEqual(clampViewport([1728, 1040], [2560, 1440]), { width: 1728, height: 1040 })
    // Floors fractional CSS pixels to exact integers so noVNC SetDesktopSize never loops.
    assert.deepEqual(clampViewport([1134.7, 899.4], [1920, 1080]), { width: 1134, height: 899 })
  })

  it('fits stage aspect ratio inside <= avail with zero black bars when exceeding a smaller claimed monitor', () => {
    // 1366x768 Linux persona in a large 2200x1200 host window: preserves 2200:1200 aspect <= 1366x768.
    assert.deepEqual(clampViewport([2200, 1200], [1366, 768]), { width: 1366, height: 745 })
    // Tall 1280x860 MacBook stage inside 1366x768 persona: scales uniformly so scaleViewport fills 100% with zero top/bottom bars!
    assert.deepEqual(clampViewport([1280, 860], [1366, 768]), { width: 1143, height: 768 })
    // Windows 1366x768 (availHeight = 720): fits aspect ratio inside 1366x720.
    assert.deepEqual(clampViewport([1600, 680], [1366, 720]), { width: 1366, height: 581 })
    assert.deepEqual(clampViewport([1100, 900], [1366, 720]), { width: 880, height: 720 })
    // macOS 1440x900 (availHeight = 824): preserves 1800:1000 aspect <= 1440x824.
    assert.deepEqual(clampViewport([1800, 1000], [1440, 824]), { width: 1440, height: 800 })
  })

  it('handles missing or non-positive stage dimensions gracefully', () => {
    assert.equal(clampViewport(null, [1920, 1080]), null)
    assert.equal(clampViewport([0, 800], [1920, 1080]), null)
    assert.equal(clampViewport([800, 0], [1920, 1080]), null)
    assert.deepEqual(clampViewport([1100.9, 700.2], null), { width: 1100, height: 700 })
    assert.equal(planViewport(null, [1920, 1080], null), null)
  })

  it('keeps crisp 1:1 live resize when stage <= avail regardless of fb size', () => {
    const plan = planViewport([1200, 800], [1920, 1080], [1200, 800])
    assert.deepEqual(plan, {
      target: { width: 1200, height: 800 },
      exceedsAvail: false,
      needsScaling: false,
      scaleToStage: false,
      hostStyle: { width: 1200, height: 800 },
      resizeSession: true,
      scaleViewport: false,
    })

    // Exact equality stage === avail stays 1:1 crisp without CSS scaling.
    const exact = planViewport([1366, 768], [1366, 768], [1366, 768])
    assert.equal(exact?.exceedsAvail, false)
    assert.equal(exact?.needsScaling, false)
    assert.equal(exact?.scaleToStage, false)
    assert.equal(exact?.scaleViewport, false)
    assert.equal(exact?.resizeSession, true)
    assert.deepEqual(exact?.hostStyle, { width: 1366, height: 768 })
  })

  it('preserves aspect ratio above MIN_BROWSER dimensions in narrow panes and scales cleanly', () => {
    assert.equal(MIN_BROWSER_WIDTH, 1024)
    assert.equal(MIN_BROWSER_HEIGHT, 640)
    // Narrow 640x700 pane: virtual desktop scales to 1024x1080 (capped at avail 1920x1080).
    assert.deepEqual(clampViewport([640, 700], [1920, 1080]), { width: 1024, height: 1080 })
    // Narrow 800x700 pane: virtual desktop scales to 1024x896 (matching aspect ratio, <= 1920x1080).
    assert.deepEqual(clampViewport([800, 700], [1920, 1080]), { width: 1024, height: 896 })
    // Short wide pane below MIN_BROWSER_HEIGHT: scales up while staying <= avail.
    assert.deepEqual(clampViewport([900, 480], [1366, 768]), { width: 1200, height: 640 })
    // At exact minimum bounds: crisp 1:1 without scaling.
    const atMin = planViewport([1024, 640], [1920, 1080], [1024, 640])
    assert.equal(atMin?.needsScaling, false)
    assert.equal(atMin?.scaleToStage, false)
    assert.equal(atMin?.scaleViewport, false)
    assert.equal(atMin?.resizeSession, true)

    // Narrow 800x700 pane while fb is still old 1100x700: asks Xvnc to resize to 1024x896 first.
    const resizing = planViewport([800, 700], [1920, 1080], [1100, 700])
    assert.deepEqual(resizing, {
      target: { width: 1024, height: 896 },
      exceedsAvail: false,
      needsScaling: true,
      scaleToStage: false,
      hostStyle: { width: 1024, height: 896 },
      resizeSession: true,
      scaleViewport: false,
    })

    // Once Xvnc reaches 1024x896 (or within ±8px Xvnc alignment): freeze resizeSession and scale to fit!
    const fitted = planViewport([800, 700], [1920, 1080], [1024, 892])
    assert.deepEqual(fitted, {
      target: { width: 1024, height: 896 },
      exceedsAvail: false,
      needsScaling: true,
      scaleToStage: true,
      hostStyle: { width: '100%', height: '100%' },
      resizeSession: false,
      scaleViewport: true,
    })
  })

  it('clamps Xvnc <= avail first, then switches to scaleViewport fill once fb matches, and cleanly reverts below avail', () => {
    const avail: [number, number] = [1366, 768]

    // 1. Start in a desktop pane (MIN_BROWSER <= stage <= avail): crisp 1:1 live resize.
    const small = planViewport([1100, 700], avail, [1100, 700])
    assert.equal(small?.scaleToStage, false)
    assert.equal(small?.scaleViewport, false)
    assert.equal(small?.resizeSession, true)
    assert.deepEqual(small?.hostStyle, { width: 1100, height: 700 })

    // 2. User maximizes window to 1728x1050 (stage > avail), while Xvnc fb is still 1100x700.
    //    Container fits aspect ratio inside 1366x768 (1264x768) with resizeSession = true so Xvnc resizes first!
    const growing = planViewport([1728, 1050], avail, [1100, 700])
    assert.deepEqual(growing, {
      target: { width: 1264, height: 768 },
      exceedsAvail: true,
      needsScaling: true,
      scaleToStage: false,
      hostStyle: { width: 1264, height: 768 },
      resizeSession: true,
      scaleViewport: false,
    })

    // 3. Xvnc finishes resizing to 1264x768 (or ±1px alignment) -> fb matches target!
    //    Freeze resizeSession = false, expand container to 100%, enable scaleViewport = true.
    const scaled = planViewport([1728, 1050], avail, [1264, 768])
    assert.deepEqual(scaled, {
      target: { width: 1264, height: 768 },
      exceedsAvail: true,
      needsScaling: true,
      scaleToStage: true,
      hostStyle: { width: '100%', height: '100%' },
      resizeSession: false,
      scaleViewport: true,
    })

    // 4. User shrinks height below avail while width still exceeds avail (1600x680):
    //    Target becomes aspect-fitted 1366x581; while fb is still 1264x768, live-resize Xvnc first.
    const partialResizing = planViewport([1600, 680], avail, [1264, 768])
    assert.equal(partialResizing?.scaleToStage, false)
    assert.equal(partialResizing?.resizeSession, true)
    assert.equal(partialResizing?.scaleViewport, false)
    assert.deepEqual(partialResizing?.hostStyle, { width: 1366, height: 581 })

    // 5. Once Xvnc reaches 1366x581 (or even-aligned 1366x580), scale to fill the 1600x680 stage.
    const partialScaled = planViewport([1600, 680], avail, [1366, 580])
    assert.equal(partialScaled?.scaleToStage, true)
    assert.equal(partialScaled?.resizeSession, false)
    assert.equal(partialScaled?.scaleViewport, true)
    assert.deepEqual(partialScaled?.hostStyle, { width: '100%', height: '100%' })

    // 6. User shrinks window back below avail (1024x640): reverts cleanly to 1:1 live resize!
    const reverted = planViewport([1024, 640], avail, [1366, 580])
    assert.deepEqual(reverted, {
      target: { width: 1024, height: 640 },
      exceedsAvail: false,
      needsScaling: false,
      scaleToStage: false,
      hostStyle: { width: 1024, height: 640 },
      resizeSession: true,
      scaleViewport: false,
    })
  })

  it('applies RFB flags in safe order so Xvnc never receives SetDesktopSize > avail', () => {
    const ops: string[] = []
    let resizeSession = true
    let scaleViewport = false
    const mockRfb = {
      get resizeSession() { return resizeSession },
      set resizeSession(v: boolean) { resizeSession = v; ops.push(`resizeSession=${v}`) },
      get scaleViewport() { return scaleViewport },
      set scaleViewport(v: boolean) { scaleViewport = v; ops.push(`scaleViewport=${v}`) },
    }

    // Switching to scaled fill must disable resizeSession BEFORE enabling scaleViewport.
    applyViewportMode(mockRfb, true)
    assert.deepEqual(ops, ['resizeSession=false', 'scaleViewport=true'])

    // Reverting to 1:1 live resize must disable scaleViewport BEFORE enabling resizeSession.
    ops.length = 0
    applyViewportMode(mockRfb, false)
    assert.deepEqual(ops, ['scaleViewport=false', 'resizeSession=true'])
  })
})
