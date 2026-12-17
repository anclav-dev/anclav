'use strict';

// A tab's sign-in chain for background.js (and Node tests): which sites the
// tab went through, and which of them the person signed in on in the current
// flow (a form was sent there). Sites only passed through — link wrappers such
// as google.com/url, Outlook Safe Links or l.facebook.com — are never ticked.
// Loaded after helpers.js (importScripts / background.scripts / require()).

(function initAnclavChain(root) {
  const helpers =
    root && root.AnclavHelpers ? root.AnclavHelpers : typeof require === 'function' ? require('./helpers.js') : null;
  const { MAX_CHAIN_DOMAINS, MAX_TRACKED_TABS, normalizeDomain, isPublicSuffix } = helpers;

  // Navigations the person starts afresh: they begin a new sign-in flow.
  const FRESH_TRANSITIONS = new Set([
    'typed', 'auto_bookmark', 'generated', 'keyword', 'keyword_generated',
    'start_page', 'reload', 'auto_toplevel',
  ]);

  /**
   * How a committed top-level navigation relates to the page before it.
   * `continues`: the page moved on by itself (a client redirect) or a form was
   * sent, so it is the same sign-in flow; anything the person starts (typed,
   * a link, a bookmark, back or forward, a reload) begins a new one.
   * `redirected`: server redirects led to it, so the address it started at
   * belongs to its flow too (listed, not ticked). `formSent`: the page before
   * it sent a form (where the person typed into a sign-in form, say).
   */
  function navigationKind(details) {
    const type = typeof details?.transitionType === 'string' ? details.transitionType : '';
    const qualifiers = Array.isArray(details?.transitionQualifiers) ? details.transitionQualifiers : [];
    const fresh =
      FRESH_TRANSITIONS.has(type) ||
      qualifiers.includes('from_address_bar') ||
      qualifiers.includes('forward_back');
    return {
      continues: !fresh && (qualifiers.includes('client_redirect') || type === 'form_submit'),
      redirected: qualifiers.includes('server_redirect'),
      formSent: !fresh && type === 'form_submit',
    };
  }

  /** `entries` with `domain` last; a form sent there earlier in the same
   *  flow stays recorded. */
  function withChainEntry(entries, domain, flow, ts) {
    const before = entries.find((entry) => entry.domain === domain);
    const sent = Boolean(before && before.flow === flow && before.sent);
    const next = entries.filter((entry) => entry.domain !== domain);
    next.push({ domain, ts, flow, sent });
    return next.slice(-MAX_CHAIN_DOMAINS);
  }

  /** A tab's record after a top-level navigation started at `domain`. */
  function chainStarted(chain, domain, ts) {
    const base = chain ?? { flow: 0, pending: null, entries: [] };
    return { ...base, pending: { domain, ts } };
  }

  /** A tab's record after a top-level navigation committed at `domain`. */
  function chainCommitted(chain, domain, kind, ts) {
    const base = chain ?? { flow: 0, pending: null, entries: [] };
    const flow = kind.continues ? base.flow : base.flow + 1;
    let entries = base.entries;
    const left = entries[entries.length - 1];
    if (kind.formSent && left && left.flow === flow) {
      entries = [...entries.slice(0, -1), { ...left, sent: true }];
    }
    if (kind.redirected && base.pending && base.pending.domain !== domain) {
      entries = withChainEntry(entries, base.pending.domain, flow, ts);
    }
    entries = withChainEntry(entries, domain, flow, ts);
    return { flow, pending: null, entries };
  }

  /**
   * The tab's domains for the popup: the current site first, then the rest
   * newest first. `chain` marks the current site and the sites of its flow
   * where a form was sent, which the popup ticks; every other site the tab
   * went through (redirect hops, earlier browsing) is listed unticked.
   */
  function chainDomains(chain, current) {
    const out = [];
    const seen = new Set();
    if (current) {
      out.push({ domain: current, chain: true });
      seen.add(current);
    }
    const entries = Array.isArray(chain?.entries) ? chain.entries : [];
    for (let i = entries.length - 1; i >= 0; i -= 1) {
      const { domain, flow, sent } = entries[i];
      if (seen.has(domain) || isPublicSuffix(domain)) continue;
      seen.add(domain);
      out.push({ domain, chain: flow === chain.flow && sent === true });
    }
    return out.slice(0, MAX_CHAIN_DOMAINS);
  }

  function cleanChainEntry(entry, cutoff) {
    if (
      !entry ||
      typeof entry.domain !== 'string' ||
      typeof entry.ts !== 'number' ||
      !Number.isFinite(entry.ts) ||
      entry.ts < cutoff ||
      !Number.isInteger(entry.flow)
    ) {
      return null;
    }
    const domain = normalizeDomain(entry.domain);
    return domain && !isPublicSuffix(domain)
      ? { domain, ts: entry.ts, flow: entry.flow, sent: entry.sent === true }
      : null;
  }

  /**
   * Drops expired, malformed, and public-suffix entries from serialized tab
   * records (`{ flow, pending, entries }`), enforcing both per-tab and
   * total-tab caps.
   */
  function pruneMap(
    rawObj,
    cutoff,
    maxEntries = MAX_CHAIN_DOMAINS,
    maxTabs = MAX_TRACKED_TABS
  ) {
    const out = new Map();
    if (!rawObj || typeof rawObj !== 'object') {
      return out;
    }
    const domainCap =
      Number.isInteger(maxEntries) && maxEntries > 0 ? maxEntries : MAX_CHAIN_DOMAINS;
    const tabCap =
      Number.isInteger(maxTabs) && maxTabs > 0 ? maxTabs : MAX_TRACKED_TABS;

    const retained = [];
    for (const [key, record] of Object.entries(rawObj)) {
      const tabId = Number(key);
      if (
        !Number.isInteger(tabId) ||
        tabId < 0 ||
        !record ||
        !Number.isInteger(record.flow) ||
        !Array.isArray(record.entries)
      ) {
        continue;
      }
      const entries = record.entries
        .map((entry) => cleanChainEntry(entry, cutoff))
        .filter(Boolean)
        .slice(-domainCap);
      const pending = cleanChainEntry({ ...record.pending, flow: record.flow }, cutoff);
      if (entries.length === 0 && !pending) continue;
      const latestTs = [...entries, ...(pending ? [pending] : [])]
        .reduce((maxTs, e) => (e.ts > maxTs ? e.ts : maxTs), -Infinity);
      const kept = { flow: record.flow, pending: pending ? { domain: pending.domain, ts: pending.ts } : null, entries };
      retained.push({ tabId, record: kept, latestTs });
    }

    const bounded =
      retained.length > tabCap
        ? retained
            .sort((a, b) => a.latestTs - b.latestTs)
            .slice(-tabCap)
        : retained;

    for (const item of bounded) {
      out.set(item.tabId, item.record);
    }
    return out;
  }

  const exported = {
    navigationKind, chainStarted, chainCommitted, chainDomains, pruneMap,
  };

  if (root && typeof root === 'object') {
    root.AnclavChain = exported;
  }
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = exported;
  }
})(typeof globalThis !== 'undefined' ? globalThis : self);
