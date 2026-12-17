import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { describe, it } from 'node:test';

const require = createRequire(import.meta.url);
const { detectBrowser, selfUpdateTarget } = require('../helpers.js');
const { createSelfUpdate, UPDATE_ALARM, UPDATE_TRIED_KEY } = require('../update.js');

describe('detectBrowser', () => {
  it('names the browsers the app knows and nothing else', () => {
    const ua = (...brands) => ({ userAgentData: { brands: brands.map((brand) => ({ brand })) } });
    const chromium = { getManifest() {} };
    assert.equal(detectBrowser({}, { getBrowserInfo() {} }), 'firefox');
    assert.equal(detectBrowser({ userAgent: 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0' }, {}), 'firefox');
    assert.equal(detectBrowser({ brave: {}, ...ua('Chromium') }, chromium), 'brave');
    assert.equal(detectBrowser(ua('Brave', 'Chromium'), chromium), 'brave');
    assert.equal(detectBrowser(ua('Google Chrome', 'Chromium', 'Not=A?Brand'), chromium), 'chrome');
    assert.equal(detectBrowser(ua('Chromium', 'Not=A?Brand'), chromium), 'chromium');
    assert.equal(detectBrowser(ua('Microsoft Edge', 'Chromium'), chromium), null);
    assert.equal(detectBrowser(undefined, undefined), null);
  });
});

describe('selfUpdateTarget', () => {
  it('reloads only into another plain version, once per version', () => {
    assert.equal(selfUpdateTarget('0.2.0', '0.2.0.41733', undefined), '0.2.0.41733');
    assert.equal(selfUpdateTarget('0.2.0.41733', '0.2.0.41733', undefined), null, 'already that version');
    assert.equal(selfUpdateTarget('0.2.0', '0.2.0.41733', '0.2.0.41733'), null, 'tried once already');
    assert.equal(selfUpdateTarget('0.2.0', '0.2.0.9', '0.2.0.41733'), '0.2.0.9', 'a newer app, a new try');
    for (const bad of [undefined, null, '', '1.2.3-beta', '1.2.3.4.5', 'x', 7]) {
      assert.equal(selfUpdateTarget('0.2.0', bad, undefined), null, String(bad));
    }
  });
});

/** A browser API with storage, alarms and a reload that only counts. */
function fakeBrowser() {
  const stored = {};
  const listeners = { installed: [], startup: [], alarm: [] };
  const alarms = [];
  const state = { reloads: 0, scheduled: [] };
  const api = {
    runtime: {
      reload: () => { state.reloads += 1; },
      onInstalled: { addListener: (f) => listeners.installed.push(f) },
      onStartup: { addListener: (f) => listeners.startup.push(f) },
    },
    storage: { local: { get: async (key) => ({ [key]: stored[key] }), set: async (v) => Object.assign(stored, v) } },
    alarms: { create: (name, info) => alarms.push({ name, info }), onAlarm: { addListener: (f) => listeners.alarm.push(f) } },
  };
  const schedule = (f, delay) => { state.scheduled.push(delay); f(); };
  return { api, stored, listeners, alarms, state, schedule };
}

function selfUpdateWith(b, reply) {
  const sent = [];
  const sendNative = async (msg) => { sent.push(msg); if (reply instanceof Error) throw reply; return reply; };
  const contact = { browser: 'chrome', extVersion: '0.2.0.1' };
  const update = createSelfUpdate({
    api: b.api, callApi: (fn, ...args) => fn(...args), sendNative, contact, selfUpdateTarget, schedule: b.schedule,
  });
  return { update, sent };
}

describe('createSelfUpdate', () => {
  it('reloads into the newer copy the app names, once, and says who asked', async () => {
    const b = fakeBrowser();
    const { update, sent } = selfUpdateWith(b, { ok: true, extensionVersion: '0.2.0.2' });
    assert.equal(await update.checkForUpdate(), true);
    assert.deepEqual(sent, [{ op: 'ping', browser: 'chrome', extVersion: '0.2.0.1' }]);
    assert.equal(b.state.reloads, 1);
    assert.equal(b.stored[UPDATE_TRIED_KEY], '0.2.0.2');
    assert.equal(await update.checkForUpdate(), false, 'never twice for one version');
    assert.equal(b.state.reloads, 1);
  });

  it('waits the delay asked for, and never reloads during a transfer', async () => {
    const b = fakeBrowser();
    const { update } = selfUpdateWith(b, null);
    let during;
    await update.transferring(async () => { during = await update.updateFrom({ extensionVersion: '0.2.0.3' }, 1500); });
    assert.equal(during, false);
    assert.equal(b.state.reloads, 0);
    assert.equal(b.stored[UPDATE_TRIED_KEY], undefined, 'not counted as tried');
    assert.equal(await update.updateFrom({ extensionVersion: '0.2.0.3' }, 1500), true);
    assert.deepEqual(b.state.scheduled, [1500]);
  });

  it('puts off a reload that comes due during a transfer started after it was set, until that transfer ends', async () => {
    const b = fakeBrowser();
    const timers = [];
    b.schedule = (f, delay) => { b.state.scheduled.push(delay); timers.push(f); };
    const { update } = selfUpdateWith(b, null);
    assert.equal(await update.updateFrom({ extensionVersion: '0.2.0.4' }, 1500), true);
    let finish;
    const transfer = update.transferring(() => new Promise((resolve) => { finish = resolve; }));
    timers.shift()();
    assert.equal(b.state.reloads, 0, 'not while the transfer runs');
    finish('done');
    assert.equal(await transfer, 'done', 'the transfer answers first');
    assert.equal(b.state.reloads, 0);
    assert.deepEqual(b.state.scheduled, [1500, 1500], 'set again once it ended');
    timers.shift()();
    assert.equal(b.state.reloads, 1);
    assert.equal(timers.length, 0);
  });

  it('does nothing when the app has no helper or names the running version', async () => {
    for (const reply of [new Error('Specified native messaging host not found.'), { ok: true, extensionVersion: '0.2.0.1' }, { ok: true }]) {
      const b = fakeBrowser();
      const { update } = selfUpdateWith(b, reply);
      assert.equal(await update.checkForUpdate(), false);
      assert.equal(b.state.reloads, 0);
    }
  });

  it('checks when added, when the browser starts and every hour', async () => {
    const b = fakeBrowser();
    const { update, sent } = selfUpdateWith(b, { ok: true });
    update.watch();
    b.listeners.installed.forEach((f) => f());
    assert.deepEqual(b.alarms, [{ name: UPDATE_ALARM, info: { periodInMinutes: 60 } }]);
    b.listeners.startup.forEach((f) => f());
    b.listeners.alarm.forEach((f) => f({ name: UPDATE_ALARM }));
    b.listeners.alarm.forEach((f) => f({ name: 'other' }));
    await new Promise((r) => setTimeout(r, 0));
    assert.equal(sent.length, 3, 'added (tells the app it is in), started, an hour on');
    assert.equal(b.alarms.length, 2);
  });
});
