'use strict';

// DOM builders, Tab-only focus ring, and i18n hydration for popup.js.
// All nodes are constructed strictly via DOM APIs and createElementNS.

(function initAnclavPopupUI(root) {
  const HINT_ICONS = { os: 'monitor', screen: 'maximize', language: 'languages', timezone: 'clock' };

  function installTabFocus() {
    const docEl = document.documentElement;
    const off = () => { delete docEl.dataset.tabFocus; };
    window.addEventListener('keydown', (e) => {
      if (!e.isComposing && e.key === 'Tab' && !e.metaKey && !e.ctrlKey && !e.altKey) {
        docEl.dataset.tabFocus = 'on';
      }
    }, true);
    window.addEventListener('pointerdown', off, true);
    window.addEventListener('blur', off);
    document.addEventListener('visibilitychange', () => { if (document.hidden) off(); });
  }

  function hydrateStaticI18n(t, uiLang) {
    if (uiLang) document.documentElement.lang = uiLang;
    for (const node of document.querySelectorAll('[data-i18n]')) {
      const key = node.getAttribute('data-i18n');
      if (key) node.textContent = t(key, node.textContent.trim());
    }
    for (const [selector, attr, dataAttr] of [
      ['[data-i18n-title]', 'title', 'data-i18n-title'],
      ['[data-i18n-aria-label]', 'aria-label', 'data-i18n-aria-label'],
    ]) {
      for (const node of document.querySelectorAll(selector)) {
        const key = node.getAttribute(dataAttr);
        if (key) node.setAttribute(attr, t(key, node.getAttribute(attr) || ''));
      }
    }
  }

  function collectDeviceHints(detectOsHint) {
    let timezone = null;
    try {
      timezone = Intl.DateTimeFormat().resolvedOptions().timeZone || null;
    } catch {
      timezone = null;
    }
    const width = Number.isFinite(globalThis.screen?.width) ? globalThis.screen.width : 0;
    const height = Number.isFinite(globalThis.screen?.height) ? globalThis.screen.height : 0;
    const cores = Number.isInteger(navigator.hardwareConcurrency) && navigator.hardwareConcurrency > 0
      ? navigator.hardwareConcurrency : null;
    return {
      os: detectOsHint(navigator),
      language: navigator.language || null,
      timezone,
      screen: width > 0 && height > 0 ? { width, height } : null,
      cores,
      userAgent: typeof navigator.userAgent === 'string' && navigator.userAgent ? navigator.userAgent : null,
    };
  }

  function renderHints(container, hints, formatHintItems, createIcon) {
    const chips = formatHintItems(hints).map(({ kind, label }) => {
      const chip = document.createElement('span');
      chip.className = 'hint-chip';
      const text = document.createElement('span');
      text.textContent = label;
      chip.append(createIcon(HINT_ICONS[kind] || 'globe', 12), text);
      return chip;
    });
    container.replaceChildren(...chips);
  }

  // Only the tab's current site and its sign-in flow start ticked; other
  // sites visited in the tab are listed for the person to add.
  function buildDomainRow(domain, count, checked, t, createIcon, onToggle) {
    const label = document.createElement('label');
    label.className = checked ? 'domain-row' : 'domain-row is-unchecked';
    const input = document.createElement('input');
    input.className = 'sr-only';
    input.type = 'checkbox';
    input.value = domain;
    input.checked = checked;
    input.addEventListener('change', () => {
      label.classList.toggle('is-unchecked', !input.checked);
      onToggle();
    });

    const box = document.createElement('span');
    box.className = 'check-box';
    box.setAttribute('aria-hidden', 'true');
    box.appendChild(createIcon('check', 12, '', '3'));

    const text = document.createElement('span');
    text.className = 'domain-name';
    text.textContent = domain;
    label.append(input, box, text);

    if (count !== null) {
      const badge = document.createElement('span');
      badge.className = 'cookie-pill';
      const aria = count === 1
        ? t('cookieCountOneAria', '1 cookie')
        : t('cookieCountAria', '$1 cookies', [count]);
      badge.setAttribute('aria-label', aria);
      const num = document.createElement('span');
      num.textContent = String(count);
      badge.append(createIcon('cookie', 12), num);
      label.append(badge);
    }
    return label;
  }

  function renderDomainRows(container, emptyEl, rawItems, t, createIcon, onToggle) {
    const items = [];
    for (const entry of Array.isArray(rawItems) ? rawItems : []) {
      const domain = typeof entry === 'string' ? entry : entry?.domain;
      if (typeof domain !== 'string' || !domain) continue;
      const count = typeof entry === 'object' && entry !== null && typeof entry.count === 'number'
        ? entry.count : null;
      const checked = typeof entry === 'object' && entry !== null && entry.chain === true;
      items.push({ domain, count, checked });
    }
    if (items.length === 0) {
      container.replaceChildren();
      emptyEl.classList.remove('hidden');
      return items;
    }
    emptyEl.classList.add('hidden');
    container.replaceChildren(...items.map(({ domain, count, checked }) => (
      buildDomainRow(domain, count, checked, t, createIcon, onToggle)
    )));
    return items;
  }

  function renderProfileRows(container, metaEl, profiles, selectedId, nativeAvailable, t, createIcon, onSelect) {
    if (!nativeAvailable) {
      metaEl.textContent = '';
      const empty = document.createElement('div');
      empty.className = 'profile-empty';
      empty.textContent = t('nativeHostUnavailableOption', 'anclav native host unavailable');
      container.replaceChildren(empty);
      return;
    }
    if (profiles.length === 0) {
      metaEl.textContent = '';
      const empty = document.createElement('div');
      empty.className = 'profile-empty';
      empty.textContent = t('noProfilesFound', 'No profiles found');
      container.replaceChildren(empty);
      return;
    }

    const readyCount = profiles.filter((p) => p.hasBrowser && p.running).length;
    metaEl.textContent = t('profilesReadyCount', '$1 ready', [readyCount]);

    const rows = profiles.map((p) => {
      const isSelected = p.id === selectedId;
      const isReady = Boolean(p.hasBrowser && p.running);
      const btn = document.createElement('button');
      btn.type = 'button';
      btn.setAttribute('role', 'radio');
      btn.className = `profile-row${isSelected ? ' is-selected' : ''}${isReady ? ' is-running' : ''}`;
      btn.setAttribute('aria-checked', isSelected ? 'true' : 'false');

      const dot = document.createElement('span');
      dot.className = `status-dot ${!p.hasBrowser ? 'is-nobrowser' : p.running ? 'is-running' : 'is-stopped'}`;
      dot.setAttribute('aria-hidden', 'true');

      const name = document.createElement('span');
      name.className = 'profile-name';
      name.textContent = p.name;

      const state = document.createElement('span');
      state.className = 'profile-state';
      state.textContent = !p.hasBrowser
        ? t('profileStateNoBrowser', 'No browser')
        : p.running ? t('profileStateRunning', 'Running') : t('profileStateStopped', 'Stopped');

      const checkSlot = document.createElement('span');
      checkSlot.className = 'profile-check';
      checkSlot.setAttribute('aria-hidden', 'true');
      if (isSelected) checkSlot.appendChild(createIcon('checkSm', 14));

      btn.append(dot, name, state, checkSlot);
      btn.addEventListener('click', () => onSelect(p.id));
      return btn;
    });
    container.replaceChildren(...rows);
  }

  function renderStatusBox(container, kind, title, details, createIcon) {
    container.className = `status-box ${kind}`;
    const icon = createIcon(kind === 'ok' ? 'checkCircle' : 'alertCircle', 16, 'status-icon');
    const body = document.createElement('div');
    body.className = 'status-body';
    const main = document.createElement('div');
    main.className = 'status-title';
    main.textContent = title;
    body.appendChild(main);
    for (const line of Array.isArray(details) ? details : []) {
      if (typeof line !== 'string' || !line) continue;
      const sub = document.createElement('div');
      sub.className = 'status-sub';
      sub.textContent = line;
      body.appendChild(sub);
    }
    container.replaceChildren(icon, body);
  }

  const exported = {
    installTabFocus, hydrateStaticI18n, collectDeviceHints, renderHints,
    renderDomainRows, renderProfileRows, renderStatusBox,
  };
  if (root && typeof root === 'object') root.AnclavPopupUI = exported;
  if (typeof module !== 'undefined' && module.exports) module.exports = exported;
})(typeof globalThis !== 'undefined' ? globalThis : self);
