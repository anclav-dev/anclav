import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import crypto from 'node:crypto';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { describe, it } from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const extRoot = path.resolve(__dirname, '..');
const repoRoot = path.resolve(extRoot, '..', '..');
const scriptPath = path.join(repoRoot, 'scripts/package-extension.sh');

function sha256File(filePath) {
  return crypto.createHash('sha256').update(fs.readFileSync(filePath)).digest('hex');
}

function zipEntries(zipPath) {
  return execFileSync('unzip', ['-Z1', zipPath], { encoding: 'utf8' })
    .trim()
    .split('\n')
    .filter(Boolean);
}

function readZipEntry(zipPath, entry) {
  return execFileSync('unzip', ['-p', zipPath, entry], { encoding: 'utf8' });
}

describe('scripts/package-extension.sh', () => {
  it('builds deterministic, store-ready Chrome and Firefox ZIPs with sorted entries and zero forbidden files', () => {
    const tmpBase = fs.mkdtempSync(path.join(os.tmpdir(), 'anclav-ext-test-'));
    const out1 = path.join(tmpBase, 'out1');
    const out2 = path.join(tmpBase, 'out2');
    try {
      const version = JSON.parse(fs.readFileSync(path.join(extRoot, 'manifest.json'), 'utf8')).version;
      execFileSync(scriptPath, ['--out', out1], { encoding: 'utf8' });
      execFileSync(scriptPath, ['--out', out2], { encoding: 'utf8' });

      const chromeZip1 = path.join(out1, `anclav-session-transfer-chrome-${version}.zip`);
      const chromeZip2 = path.join(out2, `anclav-session-transfer-chrome-${version}.zip`);
      const firefoxZip1 = path.join(out1, `anclav-session-transfer-firefox-${version}.zip`);
      const firefoxZip2 = path.join(out2, `anclav-session-transfer-firefox-${version}.zip`);

      assert.equal(fs.existsSync(chromeZip1), true);
      assert.equal(fs.existsSync(firefoxZip1), true);

      // Byte-for-byte reproducibility across runs.
      assert.equal(sha256File(chromeZip1), sha256File(chromeZip2), 'chrome zip must be reproducible');
      assert.equal(sha256File(firefoxZip1), sha256File(firefoxZip2), 'firefox zip must be reproducible');

      for (const [label, zipPath] of [['chrome', chromeZip1], ['firefox', firefoxZip1]]) {
        const entries = zipEntries(zipPath);
        const sorted = [...entries].sort();
        assert.deepEqual(entries, sorted, `${label} zip entries must be deterministically sorted`);
        assert.equal(entries.includes('manifest.json'), true, `${label} zip missing manifest.json`);
        assert.equal(entries.includes('manifest.firefox.json'), false, `${label} zip must not include manifest.firefox.json`);
        assert.equal(entries.some(e => e.startsWith('test/') || e.includes('.DS_Store') || e === 'README.md'), false);
        for (const size of ['16', '32', '48', '128']) {
          assert.equal(entries.includes(`icons/icon-${size}.png`), true, `${label} zip missing icon-${size}.png`);
        }
        for (const loc of ['en', 'es', 'ja', 'ko', 'ru', 'zh_CN']) {
          assert.equal(entries.includes(`_locales/${loc}/messages.json`), true, `${label} zip missing locale ${loc}`);
        }
      }

      const chromeManifest = JSON.parse(readZipEntry(chromeZip1, 'manifest.json'));
      assert.equal(chromeManifest.background?.service_worker, 'background.js');
      assert.equal(chromeManifest.browser_specific_settings, undefined);

      const firefoxManifest = JSON.parse(readZipEntry(firefoxZip1, 'manifest.json'));
      assert.deepEqual(firefoxManifest.background?.scripts, ['psl.js', 'helpers.js', 'chain.js', 'update.js', 'background.js']);
      for (const [label, zipPath] of [['chrome', chromeZip1], ['firefox', firefoxZip1]]) {
        for (const file of ['psl.js', 'chain.js', 'update.js']) {
          assert.equal(zipEntries(zipPath).includes(file), true, `${label} zip missing ${file}`);
        }
      }
      assert.equal(firefoxManifest.browser_specific_settings?.gecko?.id, 'transfer@anclav.dev');
    } finally {
      fs.rmSync(tmpBase, { recursive: true, force: true });
    }
  });

  it('rejects uppercase Anclav branding or missing icons before packaging', () => {
    const tmpBase = fs.mkdtempSync(path.join(os.tmpdir(), 'anclav-ext-neg-'));
    const copyDir = path.join(tmpBase, 'ext');
    const outDir = path.join(tmpBase, 'out');
    try {
      fs.cpSync(extRoot, copyDir, { recursive: true });
      const enPath = path.join(copyDir, '_locales/en/messages.json');
      const enData = JSON.parse(fs.readFileSync(enPath, 'utf8'));
      enData.extName.message = 'Anclav Session Transfer';
      fs.writeFileSync(enPath, JSON.stringify(enData, null, 2));

      assert.throws(
        () => execFileSync(scriptPath, ['--source', copyDir, '--out', outDir], { stdio: 'pipe' }),
        /strictly lowercase 'anclav'/,
      );

      // Restore branding, then remove required icon.
      fs.copyFileSync(path.join(extRoot, '_locales/en/messages.json'), enPath);
      fs.rmSync(path.join(copyDir, 'icons/icon-128.png'));
      assert.throws(
        () => execFileSync(scriptPath, ['--source', copyDir, '--out', outDir], { stdio: 'pipe' }),
        /missing required icon/,
      );
    } finally {
      fs.rmSync(tmpBase, { recursive: true, force: true });
    }
  });
});
