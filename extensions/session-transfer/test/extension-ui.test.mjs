import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import fs from 'node:fs';
import { createRequire } from 'node:module';
import path from 'node:path';
import { describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const extRoot = path.resolve(__dirname, '..');
const repoRoot = path.resolve(extRoot, '..', '..');
const require = createRequire(import.meta.url);

const { ICON_SPECS } = require('../popup-icons.js');

const EXPECTED_LOCALES = ['en', 'ru', 'es', 'zh_CN', 'ja', 'ko'];
const ALLOWED_PERMISSIONS = ['alarms', 'cookies', 'nativeMessaging', 'storage', 'tabs', 'webNavigation'];
const EXTENSION_JS_FILES = ['psl.js', 'helpers.js', 'chain.js', 'update.js', 'background.js', 'popup-icons.js', 'popup-ui.js', 'popup.js'];
const PINNED_CHROME_EXTENSION_ID = 'cldmgddemipohbgefdbgjdemdgcoedcc';

function chromeExtensionIdFromKey(base64Der) {
  const der = Buffer.from(base64Der, 'base64');
  const digest = crypto.createHash('sha256').update(der).digest();
  let id = '';
  for (let i = 0; i < 16; i += 1) {
    id += String.fromCharCode(97 + ((digest[i] >> 4) & 0x0f));
    id += String.fromCharCode(97 + (digest[i] & 0x0f));
  }
  return id;
}

function readJson(relPath) {
  return JSON.parse(fs.readFileSync(path.join(extRoot, relPath), 'utf8'));
}

describe('locales, manifests, bundle sync, and UI invariants', () => {
  it('validates all 6 locale files for parity, lowercase anclav, zero Mac, and zero em-dashes', () => {
    const enMessages = readJson('_locales/en/messages.json');
    const enKeys = Object.keys(enMessages).sort();
    assert.ok(enKeys.length >= 45);

    for (const locale of EXPECTED_LOCALES) {
      const messages = readJson(`_locales/${locale}/messages.json`);
      assert.deepEqual(Object.keys(messages).sort(), enKeys, `locale ${locale} key mismatch`);

      for (const [key, entry] of Object.entries(messages)) {
        assert.equal(typeof entry.message, 'string', `${locale}.${key} missing message`);
        assert.ok(entry.message.trim().length > 0, `${locale}.${key} empty message`);
        assert.equal(entry.message.includes('\u2014'), false, `${locale}.${key} must not contain em-dash`);

        for (const match of entry.message.match(/anclav/gi) ?? []) {
          assert.equal(match, 'anclav', `${locale}.${key} must use lowercase "anclav"`);
        }
        assert.equal(/\bmac(os)?\b/i.test(entry.message), false, `${locale}.${key} mentions Mac`);

        const enPh = enMessages[key].placeholders ?? {};
        const locPh = entry.placeholders ?? {};
        assert.deepEqual(Object.keys(locPh).sort(), Object.keys(enPh).sort(), `${locale}.${key} placeholders`);
        for (const phName of Object.keys(enPh)) {
          assert.equal(
            locPh[phName]?.content,
            enPh[phName]?.content,
            `${locale}.${key}.placeholders.${phName}.content mismatch`
          );
        }
      }
    }
  });

  it('validates manifests keep version 0.2.0, strict permissions, icons, and valid __MSG__ keys', () => {
    const enMessages = readJson('_locales/en/messages.json');
    for (const file of ['manifest.json', 'manifest.firefox.json']) {
      const manifest = readJson(file);
      assert.equal(manifest.manifest_version, 3);
      assert.equal(manifest.version, '0.2.0', `${file} version`);
      assert.equal(manifest.default_locale, 'en');
      assert.deepEqual([...manifest.permissions].sort(), ALLOWED_PERMISSIONS);
      assert.equal(manifest.permissions.includes('scripting'), false);
      for (const size of ['16', '32', '48', '128']) {
        assert.equal(manifest.icons?.[size], `icons/icon-${size}.png`, `${file} icon ${size}`);
        assert.equal(
          fs.existsSync(path.join(extRoot, `icons/icon-${size}.png`)),
          true,
          `missing icons/icon-${size}.png`
        );
      }
      for (const size of ['16', '32', '48']) {
        assert.equal(
          manifest.action?.default_icon?.[size],
          `icons/icon-${size}.png`,
          `${file} action.default_icon ${size}`
        );
      }

      const raw = JSON.stringify(manifest);
      for (const match of raw.matchAll(/__MSG_([A-Za-z0-9_]+)__/g)) {
        assert.ok(Object.hasOwn(enMessages, match[1]), `${file} missing i18n key ${match[1]}`);
      }
    }
  });

  it('verifies every i18n key used in popup/background exists and zero unsafe APIs exist', () => {
    const enMessages = readJson('_locales/en/messages.json');
    const html = fs.readFileSync(path.join(extRoot, 'popup.html'), 'utf8');
    const usedKeys = new Set();

    for (const match of html.matchAll(/data-i18n(?:-[a-z-]+)?="([^"]+)"/g)) {
      usedKeys.add(match[1]);
      assert.ok(Object.hasOwn(enMessages, match[1]), `popup.html missing key ${match[1]}`);
    }
    for (const manifestFile of ['manifest.json', 'manifest.firefox.json']) {
      const raw = fs.readFileSync(path.join(extRoot, manifestFile), 'utf8');
      for (const match of raw.matchAll(/__MSG_([A-Za-z0-9_]+)__/g)) usedKeys.add(match[1]);
    }

    const forbidden = /\b(innerHTML|outerHTML|insertAdjacentHTML|eval|Function|fetch|XMLHttpRequest|WebSocket)\b|document\.write/;
    for (const jsFile of EXTENSION_JS_FILES) {
      const src = fs.readFileSync(path.join(extRoot, jsFile), 'utf8');
      assert.equal(forbidden.test(src), false, `${jsFile} matched forbidden API pattern`);
      for (const match of src.matchAll(/\bt\(\s*['"]([A-Za-z0-9_]+)['"]/g)) {
        usedKeys.add(match[1]);
        assert.ok(Object.hasOwn(enMessages, match[1]), `${jsFile} missing key ${match[1]}`);
      }
    }

    for (const key of Object.keys(enMessages)) {
      assert.equal(usedKeys.has(key), true, `unused locale key: ${key}`);
    }
  });

  it('enforces Geist Dark UI rules, no native select/details, and protocolVersion wiring', () => {
    const html = fs.readFileSync(path.join(extRoot, 'popup.html'), 'utf8');
    const css = fs.readFileSync(path.join(extRoot, 'popup.css'), 'utf8');
    const bg = fs.readFileSync(path.join(extRoot, 'background.js'), 'utf8');

    assert.equal(/<details\b|<select\b/i.test(html), false, 'popup.html must not use raw <details> or <select>');
    assert.equal(html.includes('\u2014'), false, 'popup.html must not contain em-dash');
    assert.ok(html.includes('id="reload-banner"'), 'missing stale worker reload banner');
    assert.ok(html.includes('id="tab-review"') && html.includes('id="tab-quick"'), 'missing segmented mode tabs');
    assert.ok(html.includes('role="switch"'), 'missing custom switch control');
    assert.ok(html.includes('role="radiogroup"'), 'missing custom profile radiogroup');

    assert.equal(/focus-visible[^}]*(#dd6300|var\(--accent\))/s.test(css), false, 'focus ring must never be orange');
    assert.ok(css.includes(':root[data-tab-focus="on"]'), 'missing Tab-only focus ring activation');
    assert.ok(css.includes('width: 368px'), 'popup width should be 368px');
    assert.ok(css.includes('--bg: #0f0f0f'), 'popup canvas must match anclav #0f0f0f');
    assert.ok(css.includes('--card: #161616'), 'popup cards must match anclav #161616');
    assert.ok(css.includes('--border: #282828'), 'popup borders must match anclav #282828');
    assert.ok(css.includes('--muted: #a1a1a1'), 'popup muted text must stay pure neutral #a1a1a1');
    assert.ok(css.includes('--subtle: #7d7d7d'), 'popup subtle text must stay pure neutral #7d7d7d');
    assert.equal(/transition\s*:\s*all\b/i.test(css), false, 'popup.css must not use transition: all');

    assert.ok(bg.includes('protocolVersion: EXT_PROTOCOL_VERSION'), 'background must return protocolVersion');

    for (const iconName of ['globe', 'cookie', 'check', 'checkSm', 'monitor', 'maximize', 'languages', 'clock', 'checkCircle', 'alertCircle']) {
      assert.ok(Array.isArray(ICON_SPECS[iconName]) && ICON_SPECS[iconName].length > 0, `missing icon ${iconName}`);
    }
  });

  it('keeps xtask/src/bundle.rs EXTENSION_FILES in sync and every source file <= 400 lines', () => {
    const bundleRs = fs.readFileSync(path.join(repoRoot, 'xtask/src/bundle.rs'), 'utf8');
    for (const file of [...EXTENSION_JS_FILES, 'popup.html', 'popup.css', 'manifest.json', 'manifest.firefox.json']) {
      assert.ok(bundleRs.includes(`"${file}"`), `xtask/src/bundle.rs EXTENSION_FILES missing ${file}`);
    }

    const tracked = [
      ...EXTENSION_JS_FILES,
      'popup.html',
      'popup.css',
      'test/helpers.test.mjs',
      'test/extension-ui.test.mjs',
    ];
    for (const rel of tracked) {
      const lines = fs.readFileSync(path.join(extRoot, rel), 'utf8').split('\n').length;
      assert.ok(lines <= 400, `${rel} has ${lines} lines (must be <= 400)`);
    }
  });

  it('pins deterministic Chromium extension ID via RSA-2048 key and keeps firefox/ ready-to-load copy in sync', () => {
    const chromeManifest = readJson('manifest.json');
    assert.equal(typeof chromeManifest.key, 'string', 'manifest.json must embed RSA-2048 public key');
    const der = Buffer.from(chromeManifest.key, 'base64');
    assert.equal(der.length, 294, 'expected 294-byte RSA-2048 SubjectPublicKeyInfo DER');
    assert.equal(chromeExtensionIdFromKey(chromeManifest.key), PINNED_CHROME_EXTENSION_ID);

    const nativeHostRs = fs.readFileSync(path.join(repoRoot, 'crates/store-fs/src/native_host.rs'), 'utf8');
    assert.ok(
      nativeHostRs.includes(`DEFAULT_CHROME_ID: &str = "${PINNED_CHROME_EXTENSION_ID}"`),
      'crates/store-fs/src/native_host.rs DEFAULT_CHROME_ID must match manifest.json key',
    );

    // firefox/ folder must match manifest.firefox.json and all runtime assets byte-for-byte.
    assert.deepEqual(
      fs.readFileSync(path.join(extRoot, 'firefox/manifest.json')),
      fs.readFileSync(path.join(extRoot, 'manifest.firefox.json')),
      'firefox/manifest.json out of sync with manifest.firefox.json',
    );
    for (const rel of [...EXTENSION_JS_FILES, 'popup.html', 'popup.css']) {
      assert.deepEqual(
        fs.readFileSync(path.join(extRoot, 'firefox', rel)),
        fs.readFileSync(path.join(extRoot, rel)),
        `firefox/${rel} out of sync with ${rel}`,
      );
    }
    for (const size of ['16', '32', '48', '128']) {
      const rel = `icons/icon-${size}.png`;
      assert.deepEqual(
        fs.readFileSync(path.join(extRoot, 'firefox', rel)),
        fs.readFileSync(path.join(extRoot, rel)),
        `firefox/${rel} out of sync`,
      );
    }
    for (const locale of EXPECTED_LOCALES) {
      const rel = `_locales/${locale}/messages.json`;
      assert.deepEqual(
        fs.readFileSync(path.join(extRoot, 'firefox', rel)),
        fs.readFileSync(path.join(extRoot, rel)),
        `firefox/${rel} out of sync`,
      );
    }
  });
});
