'use strict';

// Local-only bridge between browser tabs and `anclav native-host`.
// Zero network requests are ever made by this extension.

if (typeof globalThis.AnclavHelpers === 'undefined' && typeof importScripts === 'function') {
  importScripts('helpers.js');
}

const {
  EXT_PROTOCOL_VERSION, CHAIN_TTL_MS, MAX_CHAIN_DOMAINS, MAX_COOKIES, normalizeDomain, isPublicSuffix,
  registrableDomain, cookieMatchesDomain, fitRequestToBudget, pruneMap, translateMessage, callWebExtApi,
} = globalThis.AnclavHelpers;

const isBrowserApi = typeof globalThis.browser !== 'undefined';
const api = isBrowserApi ? globalThis.browser : globalThis.chrome;
const NATIVE_HOST = 'app.anclav.transfer';
const SESSION_KEY = 'tabChains';

/** In-memory fallback when `storage.session` is unavailable. */
const memoryChains = new Map();
/** Serializes read-modify-write updates to session storage. */
let chainQueue = Promise.resolve();

function t(key, fallback, subs) {
  return translateMessage(api?.i18n, key, fallback, subs);
}

function callApi(fn, ...args) {
  return callWebExtApi(api, isBrowserApi, fn, ...args);
}

function sendNative(message) {
  return callApi(api.runtime.sendNativeMessage.bind(api.runtime), NATIVE_HOST, message);
}

function queryActiveTab() {
  return callApi(api.tabs.query.bind(api.tabs), { active: true, currentWindow: true });
}

function getCookiesForDomain(domain, storeId) {
  return callApi(api.cookies.getAll.bind(api.cookies), storeId ? { domain, storeId } : { domain });
}

async function resolveStoreId(tab) {
  if (typeof tab?.cookieStoreId === 'string' && tab.cookieStoreId.length > 0) {
    return tab.cookieStoreId;
  }
  if (typeof tab?.id === 'number' && api?.cookies?.getAllCookieStores) {
    const stores = await callApi(api.cookies.getAllCookieStores.bind(api.cookies));
    if (Array.isArray(stores)) {
      const match = stores.find((s) => Array.isArray(s.tabIds) && s.tabIds.includes(tab.id));
      if (match && typeof match.id === 'string' && match.id.length > 0) {
        return match.id;
      }
    }
  }
  return null;
}

function parseHttpUrl(rawUrl) {
  if (typeof rawUrl !== 'string') {
    return null;
  }
  try {
    const parsed = new URL(rawUrl);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:' ? parsed : null;
  } catch {
    return null;
  }
}

function hasSessionStorage() {
  return Boolean(api?.storage?.session?.get && api?.storage?.session?.set);
}

async function loadChains() {
  const cutoff = Date.now() - CHAIN_TTL_MS;
  if (hasSessionStorage()) {
    try {
      const data = await callApi(api.storage.session.get.bind(api.storage.session), SESSION_KEY);
      return pruneMap(data?.[SESSION_KEY], cutoff);
    } catch {
      // Fall back to in-memory map if session storage is unavailable.
    }
  }
  return pruneMap(Object.fromEntries(memoryChains.entries()), cutoff);
}

async function saveChains(chains) {
  memoryChains.clear();
  for (const [k, v] of chains.entries()) {
    memoryChains.set(k, v);
  }
  if (!hasSessionStorage()) {
    return;
  }
  try {
    const serialized = {};
    for (const [k, v] of chains.entries()) {
      serialized[String(k)] = v;
    }
    await callApi(api.storage.session.set.bind(api.storage.session), { [SESSION_KEY]: serialized });
  } catch {
    // In-memory map remains authoritative fallback.
  }
}

function enqueueChainOp(task) {
  chainQueue = chainQueue.then(task, task);
  return chainQueue;
}

function recordTopLevelNavigation(tabId, rawUrl) {
  if (typeof tabId !== 'number' || tabId < 0) {
    return Promise.resolve();
  }
  const parsed = parseHttpUrl(rawUrl);
  const domain = parsed ? registrableDomain(parsed.hostname) : null;
  if (!domain) {
    return Promise.resolve();
  }
  return enqueueChainOp(async () => {
    const chains = await loadChains();
    const existing = (chains.get(tabId) ?? []).filter((entry) => entry.domain !== domain);
    existing.push({ domain, ts: Date.now() });
    chains.set(tabId, existing.slice(-MAX_CHAIN_DOMAINS));
    await saveChains(chains);
  });
}

function removeTabChain(tabId) {
  if (typeof tabId !== 'number' || tabId < 0) {
    return Promise.resolve();
  }
  return enqueueChainOp(async () => {
    const chains = await loadChains();
    if (chains.delete(tabId)) {
      await saveChains(chains);
    }
  });
}

// Track top-level navigation and login redirect chains ONLY (frameId === 0).
// Third-party iframes and subresource trackers are strictly ignored.
if (api?.webNavigation) {
  const onTopLevelNav = (details) => {
    if (details && details.frameId === 0) {
      recordTopLevelNavigation(details.tabId, details.url);
    }
  };
  api.webNavigation.onBeforeNavigate.addListener(onTopLevelNav);
  api.webNavigation.onCommitted.addListener(onTopLevelNav);
}

if (api?.tabs?.onRemoved) {
  api.tabs.onRemoved.addListener((tabId) => {
    removeTabChain(tabId);
  });
}

async function domainsForTab(tab) {
  const seen = new Set();
  const ordered = [];
  const parsed = parseHttpUrl(tab?.url);
  if (parsed) {
    const current = registrableDomain(parsed.hostname);
    if (current) {
      seen.add(current);
      ordered.push(current);
    }
  }
  if (typeof tab?.id === 'number') {
    const chains = await enqueueChainOp(() => loadChains());
    const chain = chains.get(tab.id) ?? [];
    for (let i = chain.length - 1; i >= 0; i -= 1) {
      const d = chain[i].domain;
      if (!seen.has(d) && !isPublicSuffix(d)) {
        seen.add(d);
        ordered.push(d);
      }
    }
  }
  return ordered.slice(0, MAX_CHAIN_DOMAINS);
}

function cookieDedupKey(cookie) {
  return `${cookie.domain}\0${cookie.path || '/'}\0${cookie.name}`;
}

async function countCookiesForDomain(domain, storeId) {
  try {
    const list = await getCookiesForDomain(domain, storeId);
    if (!Array.isArray(list)) {
      return 0;
    }
    const seen = new Set();
    for (const c of list) {
      if (c && cookieMatchesDomain(c.domain, domain)) {
        seen.add(cookieDedupKey(c));
      }
    }
    return seen.size;
  } catch {
    return null;
  }
}

async function handleGetState() {
  const tabs = await queryActiveTab();
  const activeTab = Array.isArray(tabs) ? tabs[0] : null;
  const parsed = parseHttpUrl(activeTab?.url);
  const tabUrl = parsed ? parsed.href : null;
  const domains = await domainsForTab(activeTab);

  let domainCounts;
  if (domains.length === 0) {
    domainCounts = [];
  } else {
    let storeId = null;
    let storeOk = true;
    try {
      storeId = await resolveStoreId(activeTab);
    } catch {
      storeOk = false;
    }
    domainCounts = storeOk
      ? await Promise.all(
          domains.map(async (domain) => ({
            domain,
            count: await countCookiesForDomain(domain, storeId),
          }))
        )
      : domains.map((domain) => ({ domain, count: null }));
  }

  let profiles = [];
  let nativeError = null;
  try {
    const resp = await sendNative({ op: 'list_profiles' });
    if (resp && resp.ok && Array.isArray(resp.profiles)) {
      profiles = resp.profiles;
    } else {
      nativeError = resp?.error || t('errLoadProfiles', 'Could not load profiles from anclav.');
    }
  } catch (err) {
    nativeError = err instanceof Error ? err.message : String(err);
  }

  return { protocolVersion: EXT_PROTOCOL_VERSION, tabUrl, domains, domainCounts, profiles, nativeError };
}

function serializeCookie(c) {
  return {
    domain: c.domain,
    hostOnly: Boolean(c.hostOnly),
    path: c.path || '/',
    name: c.name,
    value: c.value,
    expirationDate: typeof c.expirationDate === 'number' ? c.expirationDate : null,
    session: Boolean(c.session),
    secure: Boolean(c.secure),
    httpOnly: Boolean(c.httpOnly),
    sameSite: typeof c.sameSite === 'string' ? c.sameSite : 'unspecified',
  };
}

async function collectCookiesForRequest(domains) {
  const checkedDomains = Array.isArray(domains)
    ? domains.filter((d) => typeof d === 'string').map(normalizeDomain).filter(Boolean)
    : [];
  if (checkedDomains.length === 0) {
    return { ok: false, error: t('errSelectDomain', 'Select at least one domain to transfer.') };
  }

  const tabs = await queryActiveTab();
  const activeTab = Array.isArray(tabs) ? tabs[0] : null;
  const allowedDomains = new Set(await domainsForTab(activeTab));
  for (const domain of checkedDomains) {
    if (isPublicSuffix(domain) || !allowedDomains.has(domain)) {
      return {
        ok: false,
        error: t(
          'errDomainNotInChain',
          "Requested domain is not part of the active tab's sign-in chain."
        ),
      };
    }
  }

  const storeId = await resolveStoreId(activeTab);
  const dedup = new Map();
  for (const domain of checkedDomains) {
    const list = await getCookiesForDomain(domain, storeId);
    if (!Array.isArray(list)) {
      continue;
    }
    for (const c of list) {
      if (dedup.size >= MAX_COOKIES) {
        break;
      }
      if (!c || !cookieMatchesDomain(c.domain, domain)) {
        continue;
      }
      const key = cookieDedupKey(c);
      if (!dedup.has(key)) {
        dedup.set(key, serializeCookie(c));
      }
    }
  }

  return { ok: true, cookies: Array.from(dedup.values()) };
}

async function sendBudgetedNative(request) {
  const { fits, trimmed } = fitRequestToBudget(request);
  if (!fits) {
    return {
      ok: false,
      error: t('errPayloadTooLarge', 'Transfer payload exceeds the 1 MiB local messaging limit.'),
    };
  }
  try {
    const resp = await sendNative(request);
    if (trimmed > 0 && resp && resp.ok) {
      const existingWarnings = Array.isArray(resp.warnings) ? resp.warnings : [];
      const trimWarning =
        trimmed === 1
          ? t('warnTrimmedOneCookie', 'Trimmed 1 cookie to stay within the 1 MiB local messaging limit.')
          : t(
              'warnTrimmedManyCookies',
              'Trimmed $1 cookies to stay within the 1 MiB local messaging limit.',
              [trimmed]
            );
      resp.warnings = [trimWarning, ...existingWarnings];
    }
    return resp;
  } catch (err) {
    return { ok: false, error: err instanceof Error ? err.message : String(err) };
  }
}

async function handleTransfer(payload) {
  const collected = await collectCookiesForRequest(payload.domains);
  if (!collected.ok) return collected;
  return sendBudgetedNative({
    op: 'transfer', profileId: payload.profileId, url: payload.url || null,
    cookies: collected.cookies, hints: payload.hints || null, alignFingerprint: Boolean(payload.alignFingerprint),
  });
}

async function handleStageTransfer(payload) {
  const collected = await collectCookiesForRequest(payload.domains);
  if (!collected.ok) return collected;
  const request = { op: 'stage_transfer', url: payload.url || null, cookies: collected.cookies, hints: payload.hints || null };
  if (typeof payload.profileId === 'string' && payload.profileId.length > 0) request.profileId = payload.profileId;
  return sendBudgetedNative(request);
}

if (api?.runtime?.onMessage) {
  api.runtime.onMessage.addListener((message, _sender, sendResponse) => {
    if (!message || typeof message.type !== 'string') {
      return false;
    }
    const runner =
      message.type === 'getState'
        ? handleGetState()
        : message.type === 'stageTransfer'
          ? handleStageTransfer(message)
          : message.type === 'transfer'
            ? handleTransfer(message)
            : Promise.resolve({ ok: false, error: t('errUnknownAction', 'Unknown action.') });

    if (isBrowserApi) {
      return runner.catch((err) => ({
        ok: false,
        error: err instanceof Error ? err.message : String(err),
      }));
    }
    runner
      .then((res) => sendResponse(res))
      .catch((err) =>
        sendResponse({ ok: false, error: err instanceof Error ? err.message : String(err) })
      );
    return true;
  });
}
