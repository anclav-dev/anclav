'use strict';

// Local-only bridge between browser tabs and `anclav native-host`.
// Zero network requests are ever made by this extension.

if (typeof globalThis.AnclavHelpers === 'undefined' && typeof importScripts === 'function') {
  importScripts('psl.js', 'helpers.js', 'chain.js', 'update.js');
}

const {
  EXT_PROTOCOL_VERSION, CHAIN_TTL_MS, MAX_COOKIES, normalizeDomain, isPublicSuffix, registrableDomain,
  cookieMatchesDomain, fitRequestToBudget, translateMessage, callWebExtApi, detectBrowser, selfUpdateTarget,
} = globalThis.AnclavHelpers;
const { navigationKind, chainStarted, chainCommitted, chainDomains, pruneMap } = globalThis.AnclavChain;

const isBrowserApi = typeof globalThis.browser !== 'undefined';
const api = isBrowserApi ? globalThis.browser : globalThis.chrome;
const NATIVE_HOST = 'app.anclav.transfer';
const SESSION_KEY = 'tabChains';
/** Names this browser and version to the native host (the app's Settings shows it). */
const CONTACT = {
  browser: detectBrowser(globalThis.navigator, api?.runtime),
  extVersion: api?.runtime?.getManifest?.()?.version ?? '',
};
const UPDATE_RELOAD_DELAY_MS = 1500;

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

const selfUpdate = globalThis.AnclavUpdate.createSelfUpdate({ api, callApi, sendNative, contact: CONTACT, selfUpdateTarget });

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

/** Applies `step(record, domain, now)` to the tab's record for a top-level
 *  navigation to `rawUrl`. */
function recordTopLevelNavigation(tabId, rawUrl, step) {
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
    chains.set(tabId, step(chains.get(tabId), domain, Date.now()));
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

// Track top-level navigations ONLY (frameId === 0); third-party iframes and
// subresource trackers are strictly ignored. Each committed navigation either
// continues the tab's sign-in flow (a redirect or a sent form) or starts a new
// one (`navigationKind`): the popup ticks the current site and the sites of
// its flow where a form was sent, never a site only redirected through.
if (api?.webNavigation) {
  api.webNavigation.onBeforeNavigate.addListener((details) => {
    if (details && details.frameId === 0) {
      recordTopLevelNavigation(details.tabId, details.url, chainStarted);
    }
  });
  api.webNavigation.onCommitted.addListener((details) => {
    if (details && details.frameId === 0) {
      const kind = navigationKind(details);
      recordTopLevelNavigation(details.tabId, details.url, (chain, domain, now) =>
        chainCommitted(chain, domain, kind, now)
      );
    }
  });
}

if (api?.tabs?.onRemoved) {
  api.tabs.onRemoved.addListener((tabId) => {
    removeTabChain(tabId);
  });
}

/** The tab's sites as `{ domain, chain }`: the current one first; `chain`
 *  marks what the popup ticks (`chainDomains`). */
async function domainsForTab(tab) {
  const parsed = parseHttpUrl(tab?.url);
  const current = parsed ? registrableDomain(parsed.hostname) : null;
  let chain = null;
  if (typeof tab?.id === 'number') {
    const chains = await enqueueChainOp(() => loadChains());
    chain = chains.get(tab.id) ?? null;
  }
  return chainDomains(chain, current);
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
  const tabDomains = await domainsForTab(activeTab);
  const domains = tabDomains.map((d) => d.domain);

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
          tabDomains.map(async ({ domain, chain }) => ({
            domain,
            chain,
            count: await countCookiesForDomain(domain, storeId),
          }))
        )
      : tabDomains.map(({ domain, chain }) => ({ domain, chain, count: null }));
  }

  let profiles = [];
  let nativeError = null;
  let updating = false;
  try {
    const resp = await sendNative({ op: 'list_profiles', ...CONTACT });
    updating = await selfUpdate.updateFrom(resp, UPDATE_RELOAD_DELAY_MS);
    if (resp && resp.ok && Array.isArray(resp.profiles)) {
      profiles = resp.profiles;
    } else {
      nativeError = resp?.error || t('errLoadProfiles', 'Could not load profiles from anclav.');
    }
  } catch (err) {
    nativeError = err instanceof Error ? err.message : String(err);
  }

  return { protocolVersion: EXT_PROTOCOL_VERSION, tabUrl, domains, domainCounts, profiles, nativeError, updating };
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
  const allowedDomains = new Set((await domainsForTab(activeTab)).map((d) => d.domain));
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
          ? selfUpdate.transferring(() => handleStageTransfer(message))
          : message.type === 'transfer'
            ? selfUpdate.transferring(() => handleTransfer(message))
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

selfUpdate.watch();
