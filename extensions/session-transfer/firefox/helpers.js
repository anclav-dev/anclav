'use strict';

// Pure, zero-dependency helpers shared by background.js, popup.js, and Node tests.
// Loaded via importScripts('helpers.js') in MV3 service workers, background.scripts
// in Firefox, <script src="helpers.js"> in popup.html, and require() in Node tests.
// Host names are grouped into sites with the Public Suffix List (psl.js, loaded
// before this file where sites are needed: the background).

(function initAnclavHelpers(root) {
  const EXT_PROTOCOL_VERSION = 3;
  const CHAIN_TTL_MS = 10 * 60 * 1000;
  const MAX_CHAIN_DOMAINS = 12;
  const MAX_TRACKED_TABS = 128;
  const MAX_COOKIES = 500;
  const MAX_NATIVE_BYTES = 960 * 1024;
  const STALE_ACTION_ERRORS = new Set([
    'unknown action.',
    'неизвестное действие.',
    'acción desconocida.',
    '未知操作。',
    '不明な操作です。',
    '알 수 없는 작업입니다.',
  ]);


  const utf8Encoder = new TextEncoder();

  /**
   * Normalizes a domain/host string: trims whitespace, lowercases, strips a
   * trailing `:port` (including bracketed IPv6 `[::1]:8080`), and strips
   * leading/trailing dots.
   */
  function normalizeDomain(raw) {
    if (typeof raw !== 'string') return '';
    let clean = raw.trim().toLowerCase();
    if (!clean) return '';

    if (clean.startsWith('[')) {
      const bracketEnd = clean.indexOf(']');
      if (bracketEnd > 1) {
        const rest = clean.slice(bracketEnd + 1);
        if (rest === '' || /^:\d+$/.test(rest)) clean = clean.slice(1, bracketEnd);
      }
    } else {
      const firstColon = clean.indexOf(':');
      const lastColon = clean.lastIndexOf(':');
      if (firstColon !== -1 && firstColon === lastColon) {
        const maybePort = clean.slice(firstColon + 1);
        if (/^\d+$/.test(maybePort)) clean = clean.slice(0, firstColon);
      }
    }
    return clean.replace(/^\.+/, '').replace(/\.+$/, '');
  }

  function isIpv4(host) {
    const parts = host.split('.');
    return parts.length === 4 && parts.every((p) => /^\d{1,3}$/.test(p) && Number(p) <= 255);
  }

  function isIpv6(host) {
    return /^[0-9a-f:.]+$/.test(host) && (host.match(/:/g)?.length ?? 0) >= 2 && /[0-9a-f]/.test(host);
  }

  function isIpOrLocalhost(host) {
    const clean = normalizeDomain(host);
    if (!clean) return false;
    return clean === 'localhost' || isIpv4(clean) || isIpv6(clean);
  }

  // The Public Suffix List (psl.js), read into sets the first time it is needed.
  let suffixRules = null;

  function loadSuffixRules() {
    if (suffixRules) return suffixRules;
    let text = root && typeof root.AnclavPublicSuffixes === 'string' ? root.AnclavPublicSuffixes : '';
    if (!text && typeof require === 'function') text = require('./psl.js');
    if (!text) throw new Error('The public suffix list (psl.js) is not loaded.');
    const exact = new Set();
    const wild = new Set();
    const except = new Set();
    for (const line of text.split('\n')) {
      const colon = line.indexOf(':');
      if (colon <= 0) continue;
      const tld = line.slice(0, colon);
      for (const rest of line.slice(colon + 1).split(' ')) {
        if (!rest) continue;
        if (rest.startsWith('!')) except.add(`${rest.slice(1)}.${tld}`);
        else if (rest === '*') wild.add(tld);
        else if (rest.startsWith('*.')) wild.add(`${rest.slice(2)}.${tld}`);
        else exact.add(`${rest}.${tld}`);
      }
    }
    suffixRules = { exact, wild, except };
    return suffixRules;
  }

  /** How many trailing labels of a host are its public suffix: the longest
   *  matching rule wins, an exception rule over all, and with no rule the
   *  top label alone (the list's default rule `*`). */
  function publicSuffixLabels(labels) {
    const { exact, wild, except } = loadSuffixRules();
    for (let i = 0; i < labels.length; i += 1) {
      const name = labels.slice(i).join('.');
      if (except.has(name)) return labels.length - i - 1;
      if (exact.has(name)) return labels.length - i;
      if (i + 1 < labels.length && wild.has(labels.slice(i + 1).join('.'))) return labels.length - i;
    }
    return 1;
  }

  function hostLabels(clean) {
    if (clean.includes(':')) return null;
    const labels = clean.split('.');
    return labels.length < 2 || labels.some((label) => label.length === 0) ? null : labels;
  }

  function isPublicSuffix(domain) {
    const clean = normalizeDomain(domain);
    if (!clean) return true;
    if (isIpOrLocalhost(clean)) return false;
    const labels = hostLabels(clean);
    return !labels || publicSuffixLabels(labels) >= labels.length;
  }

  /** The site a host belongs to (its public suffix and one label more):
   *  `store-a.myshopify.com` for `www.store-a.myshopify.com`; `null` for a
   *  public suffix itself or a malformed host. */
  function registrableDomain(hostname) {
    const clean = normalizeDomain(hostname);
    if (!clean) return null;
    if (isIpOrLocalhost(clean)) return clean;
    const labels = hostLabels(clean);
    if (!labels) return null;
    const suffix = publicSuffixLabels(labels);
    return labels.length > suffix ? labels.slice(-(suffix + 1)).join('.') : null;
  }

  function cookieMatchesDomain(cookieDomain, targetDomain) {
    const normalizedCookie = normalizeDomain(cookieDomain);
    const normalizedTarget = normalizeDomain(targetDomain);
    if (!normalizedCookie || !normalizedTarget) return false;
    if (isIpOrLocalhost(normalizedTarget)) return normalizedCookie === normalizedTarget;
    return normalizedCookie === normalizedTarget || normalizedCookie.endsWith(`.${normalizedTarget}`);
  }

  function serializedUtf8Bytes(value) {
    return utf8Encoder.encode(JSON.stringify(value)).length;
  }

  /**
   * Trims trailing cookies in-place so the JSON-serialized native-messaging
   * request stays within `maxBytes`. If cookies were provided but even a single
   * cookie cannot fit, returns `{ fits: false, trimmed }`.
   */
  function fitRequestToBudget(request, maxBytes = MAX_NATIVE_BYTES) {
    const budget =
      Number.isInteger(maxBytes) && maxBytes > 0 ? maxBytes : MAX_NATIVE_BYTES;
    if (!request || !Array.isArray(request.cookies)) {
      return { fits: serializedUtf8Bytes(request) <= budget, trimmed: 0 };
    }

    const originalCount = request.cookies.length;
    if (serializedUtf8Bytes(request) <= budget) {
      return { fits: true, trimmed: 0 };
    }
    if (originalCount === 0) {
      return { fits: false, trimmed: 0 };
    }

    let lo = 0;
    let hi = originalCount - 1;
    let bestK = 0;
    while (lo <= hi) {
      const mid = Math.floor((lo + hi) / 2);
      const candidate = { ...request, cookies: request.cookies.slice(0, mid) };
      if (serializedUtf8Bytes(candidate) <= budget) {
        bestK = mid;
        lo = mid + 1;
      } else {
        hi = mid - 1;
      }
    }

    request.cookies.length = bestK;
    const trimmed = originalCount - bestK;
    const fits = bestK > 0 && serializedUtf8Bytes(request) <= budget;
    return { fits, trimmed };
  }

  /**
   * Picks the pre-selected target profile: prefers `lastProfileId` when it still
   * exists and is eligible (browser installed + running), otherwise falls back
   * to the first eligible profile, then `lastProfileId` if present, else first.
   */
  function selectPreferredProfile(profiles, lastProfileId) {
    if (!Array.isArray(profiles) || profiles.length === 0) {
      return null;
    }
    const isEligible = (p) => Boolean(p && p.hasBrowser && p.running);
    const hasSavedId = typeof lastProfileId === 'string' && lastProfileId.length > 0;
    const saved = hasSavedId ? profiles.find((p) => p && p.id === lastProfileId) : null;
    if (isEligible(saved)) {
      return saved.id;
    }
    const firstEligible = profiles.find(isEligible);
    if (firstEligible) {
      return firstEligible.id;
    }
    if (saved) {
      return saved.id;
    }
    return profiles[0]?.id ?? null;
  }

  /**
   * Safe wrapper over WebExtension `i18n.getMessage` with English fallback and
   * positional `$1`, `$2`, ... placeholder substitution.
   */
  function translateMessage(i18nApi, key, fallback, subs) {
    const args =
      subs === undefined
        ? undefined
        : Array.isArray(subs)
          ? subs.map(String)
          : [String(subs)];
    if (i18nApi && typeof i18nApi.getMessage === 'function') {
      try {
        const localized = args ? i18nApi.getMessage(key, args) : i18nApi.getMessage(key);
        if (typeof localized === 'string' && localized.length > 0) {
          return localized;
        }
      } catch {
        // Fall back to default copy below.
      }
    }
    if (!args || args.length === 0) {
      return fallback;
    }
    return String(fallback).replace(/\$(\d+)/g, (_, idx) => {
      const value = args[Number(idx) - 1];
      return value !== undefined ? value : '';
    });
  }

  /**
   * Invokes a WebExtension API method across both Promise-based (`browser.*`)
   * and callback-based (`chrome.*`) runtimes.
   */
  function callWebExtApi(api, isBrowserApi, fn, ...args) {
    if (isBrowserApi) {
      return Promise.resolve().then(() => fn(...args));
    }
    return new Promise((resolve, reject) => {
      try {
        fn(...args, (result) => {
          const err = api?.runtime?.lastError;
          if (err) {
            reject(new Error(err.message || String(err)));
          } else {
            resolve(result);
          }
        });
      } catch (err) {
        reject(err);
      }
    });
  }

  function detectOsHint(nav) {
    const raw = String(nav?.userAgentData?.platform || nav?.platform || nav?.userAgent || '').toLowerCase();
    if (raw.includes('mac') || raw.includes('darwin')) return 'macos';
    if (raw.includes('win')) return 'windows';
    if (raw.includes('linux') || raw.includes('x11') || raw.includes('cros')) return 'linux';
    return null;
  }

  function formatHintItems(hints) {
    if (!hints || typeof hints !== 'object') return [];
    const osLabels = { macos: 'macOS', windows: 'Windows', linux: 'Linux' };
    const items = [];
    if (typeof hints.os === 'string' && osLabels[hints.os]) {
      items.push({ kind: 'os', label: osLabels[hints.os] });
    }
    if (hints.screen && Number.isFinite(hints.screen.width) && Number.isFinite(hints.screen.height)) {
      items.push({ kind: 'screen', label: `${hints.screen.width}×${hints.screen.height}` });
    }
    if (typeof hints.language === 'string' && hints.language.length > 0) {
      items.push({ kind: 'language', label: hints.language });
    }
    if (typeof hints.timezone === 'string' && hints.timezone.length > 0) {
      items.push({ kind: 'timezone', label: hints.timezone });
    }
    return items;
  }

  function formatHintsSummary(hints) {
    return formatHintItems(hints).map((item) => item.label);
  }

  function isProtocolMismatch(state) {
    return !state || typeof state !== 'object' || state.protocolVersion !== EXT_PROTOCOL_VERSION;
  }

  function isStaleWorkerError(respOrError) {
    const raw = typeof respOrError === 'string'
      ? respOrError
      : typeof respOrError?.error === 'string'
        ? respOrError.error
        : '';
    const clean = raw.trim().toLowerCase();
    return Boolean(clean && (STALE_ACTION_ERRORS.has(clean) || clean.includes('unknown action')));
  }

  function sumSelectedCookies(domainItems, selectedDomains) {
    const selected = selectedDomains instanceof Set ? selectedDomains : new Set(selectedDomains || []);
    if (selected.size === 0) return { total: 0, known: true };
    const countsByDomain = new Map();
    for (const entry of Array.isArray(domainItems) ? domainItems : []) {
      if (entry && typeof entry === 'object' && typeof entry.domain === 'string') {
        countsByDomain.set(entry.domain, typeof entry.count === 'number' ? entry.count : null);
      }
    }
    let total = 0;
    let known = true;
    for (const domain of selected) {
      const c = countsByDomain.get(domain);
      if (typeof c === 'number' && Number.isFinite(c)) {
        total += c;
      } else {
        known = false;
      }
    }
    return { total, known };
  }

  /**
   * The browser this extension runs in, as the app's Settings names it
   * (`firefox`, `brave`, `chrome`, `chromium`), or null for another one.
   * `runtime` is the extension API's: only Firefox's has `getBrowserInfo`
   * (Chromium has a `browser` namespace too, so that tells nothing).
   */
  function detectBrowser(nav, runtime) {
    if (typeof runtime?.getBrowserInfo === 'function' || /\bFirefox\//.test(String(nav?.userAgent || ''))) {
      return 'firefox';
    }
    if (nav && typeof nav.brave === 'object' && nav.brave !== null) return 'brave';
    const brands = Array.isArray(nav?.userAgentData?.brands)
      ? nav.userAgentData.brands.map((b) => String(b?.brand || ''))
      : [];
    if (brands.some((b) => /brave/i.test(b))) return 'brave';
    if (brands.includes('Google Chrome')) return 'chrome';
    // Plain Chromium names no other brand (only the GREASE «Not A Brand» one).
    if (brands.includes('Chromium') && brands.every((b) => b === 'Chromium' || /not.?a.?brand/i.test(b))) {
      return 'chromium';
    }
    return null;
  }

  /**
   * The version to reload into, or null: the app keeps the folder this
   * extension was loaded from at `appVersion`; this one runs `ownVersion`; a
   * reload already tried for a version (`tried`) is never tried again, so a
   * folder the app does not keep cannot make it reload over and over.
   */
  function selfUpdateTarget(ownVersion, appVersion, tried) {
    if (typeof appVersion !== 'string' || !/^\d{1,5}(\.\d{1,5}){0,3}$/.test(appVersion)) return null;
    if (appVersion === ownVersion || appVersion === tried) return null;
    return appVersion;
  }

  const exported = {
    EXT_PROTOCOL_VERSION, CHAIN_TTL_MS, MAX_CHAIN_DOMAINS, MAX_TRACKED_TABS, MAX_COOKIES,
    MAX_NATIVE_BYTES, normalizeDomain, isIpOrLocalhost,
    isPublicSuffix, registrableDomain, cookieMatchesDomain, serializedUtf8Bytes,
    fitRequestToBudget, selectPreferredProfile, translateMessage, callWebExtApi,
    detectOsHint, formatHintItems, formatHintsSummary, isProtocolMismatch, isStaleWorkerError,
    sumSelectedCookies, detectBrowser, selfUpdateTarget,
  };

  if (root && typeof root === 'object') {
    root.AnclavHelpers = exported;
  }
  if (typeof module !== 'undefined' && module.exports) {
    module.exports = exported;
  }
})(typeof globalThis !== 'undefined' ? globalThis : self);
