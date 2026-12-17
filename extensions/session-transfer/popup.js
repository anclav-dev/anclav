'use strict';

const isBrowserApi = typeof globalThis.browser !== 'undefined';
const api = isBrowserApi ? globalThis.browser : globalThis.chrome;
const {
  selectPreferredProfile, translateMessage, callWebExtApi, detectOsHint,
  formatHintItems, isProtocolMismatch, isStaleWorkerError, sumSelectedCookies,
} = globalThis.AnclavHelpers;
const { createIcon } = globalThis.AnclavIcons;
const {
  installTabFocus, hydrateStaticI18n, collectDeviceHints, renderHints,
  renderDomainRows, renderProfileRows, renderStatusBox,
} = globalThis.AnclavPopupUI;

const PREF_KEYS = ['lastProfileId', 'alignFingerprint'];
const el = (id) => document.getElementById(id);

const connStatus = el('conn-status');
const connLabel = el('conn-label');
const refreshBtn = el('refresh-btn');
const reloadBanner = el('reload-banner');
const reloadExtBtn = el('reload-ext-btn');
const domainList = el('domain-list');
const domainCount = el('domain-count');
const domainEmpty = el('domain-empty');
const toggleDomainsBtn = el('toggle-domains-btn');
const hintsSummary = el('hints-summary');
const tabReview = el('tab-review');
const tabQuick = el('tab-quick');
const panelReview = el('panel-review');
const panelQuick = el('panel-quick');
const profileList = el('profile-list');
const profileReadyMeta = el('profile-ready-meta');
const alignCheckbox = el('align-fingerprint');
const quickHint = el('quick-hint');
const quickHintText = el('quick-hint-text');
const reviewBtn = el('review-btn');
const reviewBtnLabel = el('review-btn-label');
const transferBtn = el('transfer-btn');
const transferBtnLabel = el('transfer-btn-label');
const statusBox = el('status-box');

let currentTabUrl = null;
let loadedDomainItems = [];
let loadedProfiles = [];
let selectedProfileId = null;
let nativeAvailable = false;
let staleWorker = false;
let initRequestSeq = 0;
let isLoadingState = false;
let isBusy = false;
let alignCheckboxEdited = false;

const t = (key, fallback, subs) => translateMessage(api?.i18n, key, fallback, subs);
const callApi = (fn, ...args) => callWebExtApi(api, isBrowserApi, fn, ...args);
const sendRuntimeMessage = (message) => callApi(api.runtime.sendMessage.bind(api.runtime), message);

async function loadPreferences() {
  const defaults = { lastProfileId: null, alignFingerprint: true };
  if (!api?.storage?.local?.get) return defaults;
  try {
    const stored = await callApi(api.storage.local.get.bind(api.storage.local), PREF_KEYS);
    return {
      lastProfileId: typeof stored?.lastProfileId === 'string' && stored.lastProfileId ? stored.lastProfileId : null,
      alignFingerprint: typeof stored?.alignFingerprint === 'boolean' ? stored.alignFingerprint : true,
    };
  } catch {
    return defaults;
  }
}

async function savePreferences(partial) {
  if (!api?.storage?.local?.set || !partial || typeof partial !== 'object') return;
  const toWrite = {};
  if (typeof partial.lastProfileId === 'string' && partial.lastProfileId) toWrite.lastProfileId = partial.lastProfileId;
  if (typeof partial.alignFingerprint === 'boolean') toWrite.alignFingerprint = partial.alignFingerprint;
  if (Object.keys(toWrite).length === 0) return;
  try {
    await callApi(api.storage.local.set.bind(api.storage.local), toWrite);
  } catch {
    // Ignore storage write failures (e.g. restricted private contexts).
  }
}

function setConnectionStatus(kind, text) {
  connStatus.className = `conn-status is-${kind}`;
  connLabel.textContent = text;
}

function setStaleWorker(isStale) {
  staleWorker = isStale;
  reloadBanner.classList.toggle('hidden', !isStale);
  if (isStale) setConnectionStatus('warning', t('statusReloadNeeded', 'Reload needed'));
}

function setRefreshLoading(loading) {
  isLoadingState = loading;
  document.body.classList.toggle('is-loading', loading);
  refreshBtn.disabled = loading || isBusy;
  refreshBtn.classList.toggle('is-loading', loading);
  refreshBtn.setAttribute('aria-busy', loading ? 'true' : 'false');
}

function showStatus(kind, title, details = []) {
  renderStatusBox(statusBox, kind, title, details, createIcon);
}

function clearStatus() {
  statusBox.className = 'status-box hidden';
  statusBox.replaceChildren();
}

function selectedDomains() {
  return Array.from(domainList.querySelectorAll('input[type="checkbox"]:checked')).map((input) => input.value);
}

function setActiveMode(mode) {
  const isQuick = mode === 'quick';
  tabReview.classList.toggle('is-active', !isQuick);
  tabQuick.classList.toggle('is-active', isQuick);
  tabReview.setAttribute('aria-selected', isQuick ? 'false' : 'true');
  tabQuick.setAttribute('aria-selected', isQuick ? 'true' : 'false');
  panelReview.classList.toggle('hidden', isQuick);
  panelQuick.classList.toggle('hidden', !isQuick);
}

function quickImportIdleLabel(selected) {
  const { total, known } = sumSelectedCookies(loadedDomainItems, selected);
  if (known && total === 1) return t('quickImportOneCookie', 'Import 1 cookie now');
  if (known && total > 1) return t('quickImportManyCookies', 'Import $1 cookies now', [total]);
  return t('quickImportNowGeneric', 'Import cookies now');
}

function updateQuickHint(profile) {
  if (isLoadingState || staleWorker || !nativeAvailable) {
    quickHint.classList.add('hidden');
    return;
  }
  let msg = '';
  if (loadedProfiles.length === 0) {
    msg = t('noProfilesQuickHint', 'Create a profile in anclav first, or switch to Review in anclav.');
  } else if (profile && !profile.hasBrowser) {
    msg = t('enableBrowserHint', 'Enable the browser on this profile before transferring a session.');
  } else if (profile && !profile.running) {
    msg = t('startProfileHint', 'Start this profile before transferring a session.');
  }
  quickHintText.textContent = msg;
  quickHint.classList.toggle('hidden', !msg);
}

function updateActionState() {
  const profile = loadedProfiles.find((p) => p.id === selectedProfileId) || null;
  const domains = selectedDomains();
  const totalDomains = loadedDomainItems.length;
  domainCount.textContent = totalDomains > 1 && domains.length !== totalDomains
    ? `${domains.length}/${totalDomains}` : String(domains.length);

  toggleDomainsBtn.classList.toggle('hidden', totalDomains <= 1);
  if (totalDomains > 1) {
    toggleDomainsBtn.textContent = domains.length === totalDomains
      ? t('clearSelection', 'Clear') : t('selectAllDomains', 'Select all');
  }

  const canStage = !isLoadingState && !isBusy && !staleWorker && nativeAvailable && domains.length > 0;
  reviewBtn.disabled = !canStage;
  transferBtn.disabled = !(canStage && profile?.hasBrowser && profile?.running);
  if (!isBusy) {
    reviewBtnLabel.textContent = t('reviewCompareButton', 'Review & compare in anclav');
    transferBtnLabel.textContent = quickImportIdleLabel(domains);
  }
  updateQuickHint(profile);
}

function paintProfiles() {
  renderProfileRows(
    profileList, profileReadyMeta, loadedProfiles, selectedProfileId, nativeAvailable, t, createIcon,
    (id) => {
      selectedProfileId = id;
      savePreferences({ lastProfileId: id });
      paintProfiles();
      updateActionState();
    },
  );
}

function applyProfilesState(profiles, nativeError, lastProfileId) {
  loadedProfiles = Array.isArray(profiles) ? profiles : [];
  nativeAvailable = !nativeError;
  if (nativeError) {
    selectedProfileId = null;
    if (!staleWorker) setConnectionStatus('warning', t('statusHelperNeeded', 'Helper needed'));
    paintProfiles();
    showStatus('err', t('nativeHostUnreachableTitle', 'Could not reach anclav native host on this computer.'), [
      nativeError,
      t('nativeHostInstallHint', 'Run anclav native-host install or open anclav Settings to register the local helper.'),
    ]);
    return;
  }
  if (!staleWorker) setConnectionStatus('connected', t('statusConnected', 'Connected'));
  selectedProfileId = selectPreferredProfile(loadedProfiles, lastProfileId);
  paintProfiles();
}

async function runAction(labelEl, busyText, action) {
  isBusy = true;
  reviewBtn.disabled = true;
  transferBtn.disabled = true;
  refreshBtn.disabled = true;
  labelEl.textContent = busyText;
  labelEl.closest('button')?.classList.add('is-busy');
  clearStatus();
  try {
    await action();
  } catch (err) {
    const msg = err instanceof Error ? err.message : String(err);
    if (isStaleWorkerError(msg)) setStaleWorker(true);
    else showStatus('err', msg);
  } finally {
    isBusy = false;
    labelEl.closest('button')?.classList.remove('is-busy');
    refreshBtn.disabled = isLoadingState;
    updateActionState();
  }
}

toggleDomainsBtn.addEventListener('click', () => {
  const inputs = Array.from(domainList.querySelectorAll('input[type="checkbox"]'));
  const nextChecked = inputs.some((input) => !input.checked);
  for (const input of inputs) {
    input.checked = nextChecked;
    input.closest('.domain-row')?.classList.toggle('is-unchecked', !nextChecked);
  }
  updateActionState();
});

tabReview.addEventListener('click', () => setActiveMode('review'));
tabQuick.addEventListener('click', () => setActiveMode('quick'));
for (const tab of [tabReview, tabQuick]) {
  tab.addEventListener('keydown', (e) => {
    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();
    const next = tab === tabReview ? tabQuick : tabReview;
    setActiveMode(next === tabQuick ? 'quick' : 'review');
    next.focus();
  });
}

alignCheckbox.addEventListener('change', () => {
  alignCheckboxEdited = true;
  savePreferences({ alignFingerprint: alignCheckbox.checked });
});

refreshBtn.addEventListener('click', () => { if (!isBusy) init(); });

reloadExtBtn.addEventListener('click', () => {
  if (typeof api?.runtime?.reload === 'function') {
    try {
      api.runtime.reload();
      return;
    } catch {
      // Fall through to manual instructions when the extension context is already invalidated.
    }
  }
  showStatus('err', t('reloadExtensionFallback', 'Open chrome://extensions and click Reload on the anclav card.'));
});

reviewBtn.addEventListener('click', () => {
  const domains = selectedDomains();
  if (domains.length === 0 || isBusy || isLoadingState || staleWorker || !nativeAvailable) return;
  if (selectedProfileId) savePreferences({ lastProfileId: selectedProfileId });
  runAction(reviewBtnLabel, t('openingReviewButton', 'Opening anclav...'), async () => {
    const resp = await sendRuntimeMessage({
      type: 'stageTransfer', url: currentTabUrl, domains,
      hints: collectDeviceHints(detectOsHint), profileId: selectedProfileId,
    });
    if (resp?.ok) {
      const count = typeof resp.cookieCount === 'number' ? resp.cookieCount : 0;
      const title = count === 1
        ? t('stagedOneCookie', 'Opened in anclav: 1 cookie ready to review.')
        : t('stagedManyCookies', 'Opened in anclav: $1 cookies ready to review.', [count]);
      showStatus('ok', title, Array.isArray(resp.warnings) ? resp.warnings : []);
    } else if (isStaleWorkerError(resp)) {
      setStaleWorker(true);
    } else {
      showStatus('err', resp?.error || t('transferFailed', 'Transfer failed.'));
    }
  });
});

transferBtn.addEventListener('click', () => {
  const domains = selectedDomains();
  if (!selectedProfileId || domains.length === 0 || isBusy || isLoadingState || staleWorker) return;
  const alignFingerprint = alignCheckbox.checked;
  savePreferences({ lastProfileId: selectedProfileId, alignFingerprint });
  runAction(transferBtnLabel, t('transferringButton', 'Importing...'), async () => {
    const resp = await sendRuntimeMessage({
      type: 'transfer', profileId: selectedProfileId, url: currentTabUrl, domains,
      hints: alignFingerprint ? collectDeviceHints(detectOsHint) : null, alignFingerprint,
    });
    if (resp?.ok) {
      const count = typeof resp.importedCookies === 'number' ? resp.importedCookies : 0;
      const details = [];
      if (Array.isArray(resp.alignedFields) && resp.alignedFields.length > 0) {
        details.push(t('alignedFieldsPrefix', 'Aligned: $1', [resp.alignedFields.join(', ')]));
      }
      if (Array.isArray(resp.warnings)) details.push(...resp.warnings);
      const title = count === 1
        ? t('transferredOneCookie', 'Imported 1 cookie into anclav.')
        : t('transferredManyCookies', 'Imported $1 cookies into anclav.', [count]);
      showStatus('ok', title, details);
    } else if (isStaleWorkerError(resp)) {
      setStaleWorker(true);
    } else {
      showStatus('err', resp?.error || t('transferFailed', 'Transfer failed.'));
    }
  });
});

async function init() {
  const seq = ++initRequestSeq;
  setRefreshLoading(true);
  setConnectionStatus('loading', t('statusConnecting', 'Connecting...'));
  setStaleWorker(false);
  updateActionState();
  clearStatus();
  renderHints(hintsSummary, collectDeviceHints(detectOsHint), formatHintItems, createIcon);
  try {
    const prefsPromise = loadPreferences().then((prefs) => {
      if (seq === initRequestSeq && !alignCheckboxEdited) alignCheckbox.checked = prefs.alignFingerprint;
      return prefs;
    });
    const [prefs, state] = await Promise.all([prefsPromise, sendRuntimeMessage({ type: 'getState' })]);
    if (seq !== initRequestSeq) return;
    if (!state || state.ok === false) {
      if (isStaleWorkerError(state)) { setStaleWorker(true); return; }
      throw new Error(state?.error || t('errLoadProfiles', 'Could not load profiles from anclav.'));
    }
    if (isProtocolMismatch(state)) setStaleWorker(true);
    if (state.updating) {
      // The extension reloads itself into the app's newer copy in a moment.
      nativeAvailable = false;
      setConnectionStatus('loading', t('statusUpdating', 'Updating...'));
      showStatus('ok', t('updatingExtension', 'Updating to the new version. Open anclav again in a moment.'));
      return;
    }
    currentTabUrl = state.tabUrl || null;
    loadedDomainItems = renderDomainRows(
      domainList, domainEmpty, Array.isArray(state.domainCounts) ? state.domainCounts : state.domains || [],
      t, createIcon, updateActionState,
    );
    applyProfilesState(state.profiles || [], state.nativeError || null, prefs.lastProfileId);
  } catch (err) {
    if (seq === initRequestSeq) {
      nativeAvailable = false;
      const msg = err instanceof Error ? err.message : String(err);
      if (isStaleWorkerError(msg)) {
        setStaleWorker(true);
        setConnectionStatus('warning', t('statusReloadNeeded', 'Reload needed'));
      } else {
        setConnectionStatus('warning', t('statusHelperNeeded', 'Helper needed'));
      }
      showStatus('err', msg);
    }
  } finally {
    if (seq === initRequestSeq) {
      setRefreshLoading(false);
      updateActionState();
    }
  }
}

installTabFocus();
hydrateStaticI18n(t, typeof api?.i18n?.getUILanguage === 'function' ? api.i18n.getUILanguage() : '');
init();
