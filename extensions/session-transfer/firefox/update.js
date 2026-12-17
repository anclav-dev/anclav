'use strict';

// The extension follows the app's updates by itself. The app keeps the folder
// the person loaded this extension from (its copy in the app's data folder) at
// its own version and the native host names that version in its replies; when
// it differs from the version running here, the extension reloads itself from
// the folder: once per version, never during a transfer. It asks when the
// browser starts, every hour, and whenever the popup opens. Loaded by the
// background (importScripts in Chromium, background.scripts in Firefox) and by
// Node tests.

(function initAnclavUpdate(root) {
  const UPDATE_ALARM = 'anclav-self-update';
  const UPDATE_TRIED_KEY = 'selfUpdateTried';
  const UPDATE_PERIOD_MINUTES = 60;

  /**
   * The self-update of the extension running with `api`: `contact` is what
   * it names to the native host (its browser and version), `sendNative` and
   * `callApi` the background's own, `selfUpdateTarget` the pure rule
   * (helpers.js).
   */
  function createSelfUpdate({ api, callApi, sendNative, contact, selfUpdateTarget, schedule = setTimeout }) {
    let transfersRunning = 0;
    // A reload came due while a transfer ran: it waits for the last one to end.
    let reloadWaiting = false;
    let reloadDelayMs = 0;

    /** Reloads now unless a transfer runs (one may have started since the reload was set). */
    function reloadWhenIdle() {
      if (transfersRunning > 0) {
        reloadWaiting = true;
        return;
      }
      reloadWaiting = false;
      api.runtime.reload();
    }

    /** Reloads after `delayMs` into the version `resp` names when it is due; `true` when a reload is coming. */
    async function updateFrom(resp, delayMs) {
      if (transfersRunning > 0 || typeof api?.runtime?.reload !== 'function' || !api?.storage?.local) return false;
      const local = api.storage.local;
      const stored = await callApi(local.get.bind(local), UPDATE_TRIED_KEY).catch(() => ({}));
      const target = selfUpdateTarget(contact.extVersion, resp?.extensionVersion, stored?.[UPDATE_TRIED_KEY]);
      if (!target) return false;
      await callApi(local.set.bind(local), { [UPDATE_TRIED_KEY]: target });
      reloadDelayMs = delayMs;
      schedule(reloadWhenIdle, delayMs);
      return true;
    }

    async function checkForUpdate() {
      try {
        return await updateFrom(await sendNative({ op: 'ping', ...contact }), 0);
      } catch {
        return false; // The app's helper is not set up (yet): nothing to update from.
      }
    }

    /**
     * Runs a transfer; no reload starts while one runs. A reload that came due
     * meanwhile follows the last one, after the same delay, so its answer
     * reaches the popup first.
     */
    async function transferring(run) {
      transfersRunning += 1;
      try {
        return await run();
      } finally {
        transfersRunning -= 1;
        if (transfersRunning === 0 && reloadWaiting) {
          reloadWaiting = false;
          schedule(reloadWhenIdle, reloadDelayMs);
        }
      }
    }

    /**
     * Checks when the extension is added or reloaded (which also tells the
     * app it is in), when the browser starts, and every hour after.
     */
    function watch() {
      if (!api?.alarms) return;
      const keepChecking = () => {
        api.alarms.create(UPDATE_ALARM, { periodInMinutes: UPDATE_PERIOD_MINUTES });
        checkForUpdate();
      };
      api.runtime?.onInstalled?.addListener(keepChecking);
      api.runtime?.onStartup?.addListener(keepChecking);
      api.alarms.onAlarm.addListener((alarm) => { if (alarm?.name === UPDATE_ALARM) checkForUpdate(); });
    }

    return { updateFrom, checkForUpdate, transferring, watch };
  }

  const exported = { createSelfUpdate, UPDATE_ALARM, UPDATE_TRIED_KEY };
  if (root && typeof root === 'object') root.AnclavUpdate = exported;
  if (typeof module !== 'undefined' && module.exports) module.exports = exported;
})(typeof globalThis !== 'undefined' ? globalThis : self);
