'use strict';

// Pure DOM SVG icon factory (Lucide-style, stroke-width 1.75) for popup.js.
// Every element is constructed strictly via createElementNS (no raw HTML injection).

(function initAnclavIcons(root) {
  const SVG_NS = 'http://www.w3.org/2000/svg';

  const ICON_SPECS = {
    globe: [
      ['circle', { cx: '12', cy: '12', r: '10' }],
      ['path', { d: 'M12 2a14.5 14.5 0 0 0 0 20 14.5 14.5 0 0 0 0-20' }],
      ['path', { d: 'M2 12h20' }],
    ],
    cookie: [
      ['path', { d: 'M12 2a10 10 0 1 0 10 10 4 4 0 0 1-5-5 4 4 0 0 1-5-5' }],
      ['path', { d: 'M8.5 8.5v.01' }],
      ['path', { d: 'M16 15.5v.01' }],
      ['path', { d: 'M12 12v.01' }],
      ['path', { d: 'M11 17v.01' }],
      ['path', { d: 'M7 14v.01' }],
    ],
    check: [
      ['path', { d: 'M5.25 12.7 10.2 18.63 18.75 5.37' }],
    ],
    checkSm: [
      ['path', { d: 'M20 6 9 17l-5-5' }],
    ],
    monitor: [
      ['rect', { x: '2', y: '3', width: '20', height: '14', rx: '2' }],
      ['line', { x1: '8', y1: '21', x2: '16', y2: '21' }],
      ['line', { x1: '12', y1: '17', x2: '12', y2: '21' }],
    ],
    maximize: [
      ['polyline', { points: '15 3 21 3 21 9' }],
      ['polyline', { points: '9 21 3 21 3 15' }],
      ['line', { x1: '21', y1: '3', x2: '14', y2: '10' }],
      ['line', { x1: '3', y1: '21', x2: '10', y2: '14' }],
    ],
    languages: [
      ['path', { d: 'm5 8 6 6' }],
      ['path', { d: 'm4 14 6-6 2-3' }],
      ['path', { d: 'M2 5h12' }],
      ['path', { d: 'M7 2h1' }],
      ['path', { d: 'm22 22-5-10-5 10' }],
      ['path', { d: 'M14 18h6' }],
    ],
    clock: [
      ['circle', { cx: '12', cy: '12', r: '10' }],
      ['polyline', { points: '12 6 12 12 16 14' }],
    ],
    arrowUpRight: [
      ['path', { d: 'M7 7h10v10' }],
      ['path', { d: 'M7 17 17 7' }],
    ],
    sliders: [
      ['line', { x1: '21', y1: '4', x2: '14', y2: '4' }],
      ['line', { x1: '10', y1: '4', x2: '3', y2: '4' }],
      ['line', { x1: '21', y1: '12', x2: '12', y2: '12' }],
      ['line', { x1: '8', y1: '12', x2: '3', y2: '12' }],
      ['line', { x1: '21', y1: '20', x2: '16', y2: '20' }],
      ['line', { x1: '12', y1: '20', x2: '3', y2: '20' }],
      ['line', { x1: '14', y1: '2', x2: '14', y2: '6' }],
      ['line', { x1: '8', y1: '10', x2: '8', y2: '14' }],
      ['line', { x1: '16', y1: '18', x2: '16', y2: '22' }],
    ],
    zap: [
      ['path', { d: 'M4 14a1 1 0 0 1-.78-1.63l9.9-10.2a.5.5 0 0 1 .86.46l-1.92 6.02A1 1 0 0 0 13 10h7a1 1 0 0 1 .78 1.63l-9.9 10.2a.5.5 0 0 1-.86-.46l1.92-6.02A1 1 0 0 0 11 14z' }],
    ],
    refresh: [
      ['path', { d: 'M3 12a9 9 0 0 1 9-9 9.75 9.75 0 0 1 6.74 2.74L21 8' }],
      ['path', { d: 'M21 3v5h-5' }],
      ['path', { d: 'M21 12a9 9 0 0 1-9 9 9.75 9.75 0 0 1-6.74-2.74L3 16' }],
      ['path', { d: 'M8 16H3v5' }],
    ],
    layers: [
      ['path', { d: 'm12.83 2.18a2 2 0 0 0-1.66 0L2.6 6.08a1 1 0 0 0 0 1.83l8.58 3.91a2 2 0 0 0 1.66 0l8.58-3.9a1 1 0 0 0 0-1.83Z' }],
      ['path', { d: 'm22 17.65-9.17 4.16a2 2 0 0 1-1.66 0L2 17.65' }],
      ['path', { d: 'm22 12.65-9.17 4.16a2 2 0 0 1-1.66 0L2 12.65' }],
    ],
    checkCircle: [
      ['circle', { cx: '12', cy: '12', r: '10' }],
      ['path', { d: 'm9 12 2 2 4-4' }],
    ],
    alertCircle: [
      ['circle', { cx: '12', cy: '12', r: '10' }],
      ['line', { x1: '12', y1: '8', x2: '12', y2: '12' }],
      ['line', { x1: '12', y1: '16', x2: '12.01', y2: '16' }],
    ],
    alertTriangle: [
      ['path', { d: 'm21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3' }],
      ['line', { x1: '12', y1: '9', x2: '12', y2: '13' }],
      ['line', { x1: '12', y1: '17', x2: '12.01', y2: '17' }],
    ],
    info: [
      ['circle', { cx: '12', cy: '12', r: '10' }],
      ['path', { d: 'M12 16v-4' }],
      ['path', { d: 'M12 8h.01' }],
    ],
  };

  function createIcon(name, size = 14, className = '', strokeWidth = '1.75') {
    const svg = document.createElementNS(SVG_NS, 'svg');
    svg.setAttribute('width', String(size));
    svg.setAttribute('height', String(size));
    svg.setAttribute('viewBox', '0 0 24 24');
    svg.setAttribute('fill', 'none');
    svg.setAttribute('stroke', 'currentColor');
    svg.setAttribute('stroke-width', String(strokeWidth));
    svg.setAttribute('stroke-linecap', 'round');
    svg.setAttribute('stroke-linejoin', 'round');
    svg.setAttribute('aria-hidden', 'true');
    if (className) svg.setAttribute('class', className);
    const shapes = ICON_SPECS[name] || [];
    for (const [tag, attrs] of shapes) {
      const node = document.createElementNS(SVG_NS, tag);
      for (const [key, val] of Object.entries(attrs)) {
        node.setAttribute(key, val);
      }
      svg.appendChild(node);
    }
    return svg;
  }

  const exported = { ICON_SPECS, createIcon };
  if (root && typeof root === 'object') {
    root.AnclavIcons = exported;
  }
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = exported;
  }
})(typeof globalThis !== 'undefined' ? globalThis : self);
