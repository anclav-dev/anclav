import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { describe, it } from 'node:test';

const require = createRequire(import.meta.url);

const {
  EXT_PROTOCOL_VERSION,
  MAX_CHAIN_DOMAINS,
  MAX_NATIVE_BYTES,
  normalizeDomain,
  isIpOrLocalhost,
  isPublicSuffix,
  registrableDomain,
  cookieMatchesDomain,
  serializedUtf8Bytes,
  fitRequestToBudget,
  pruneMap,
  selectPreferredProfile,
  translateMessage,
  callWebExtApi,
  detectOsHint,
  formatHintItems,
  formatHintsSummary,
  isProtocolMismatch,
  isStaleWorkerError,
  sumSelectedCookies,
} = require('../helpers.js');

describe('normalizeDomain', () => {
  it('trims, lowercases, strips ports and leading/trailing dots', () => {
    assert.equal(normalizeDomain('  GitHub.COM.  '), 'github.com');
    assert.equal(normalizeDomain('.example.org..'), 'example.org');
    assert.equal(normalizeDomain('sub.example.co.uk:8443'), 'sub.example.co.uk');
    assert.equal(normalizeDomain('sub.example.co.uk.:443'), 'sub.example.co.uk');
    assert.equal(normalizeDomain('localhost:3000'), 'localhost');
    assert.equal(normalizeDomain('127.0.0.1:8080'), '127.0.0.1');
    assert.equal(normalizeDomain('[::1]:8443'), '::1');
    assert.equal(normalizeDomain('[2001:db8::1]'), '2001:db8::1');
    assert.equal(normalizeDomain('2001:db8::1'), '2001:db8::1');
  });

  it('returns empty string for invalid or blank inputs', () => {
    for (const bad of ['', '   ', '...', null, undefined, 42]) {
      assert.equal(normalizeDomain(bad), '');
    }
  });
});

describe('registrableDomain & isPublicSuffix', () => {
  it('handles standard TLDs, subdomains, ports, and trailing dots', () => {
    assert.equal(registrableDomain('github.com'), 'github.com');
    assert.equal(registrableDomain('api.gist.github.com'), 'github.com');
    assert.equal(registrableDomain('GitHub.COM.:443'), 'github.com');
    assert.equal(registrableDomain('sub.example.org.'), 'example.org');
    assert.equal(isPublicSuffix('github.com'), false);
    assert.equal(isPublicSuffix('api.github.com'), false);
  });

  it('handles 2-level ccTLDs such as co.at, co.uk, co.jp, com.au', () => {
    assert.equal(registrableDomain('shop.example.co.at'), 'example.co.at');
    assert.equal(registrableDomain('news.bbc.co.uk'), 'bbc.co.uk');
    assert.equal(registrableDomain('example.co.uk.:8080'), 'example.co.uk');
    assert.equal(registrableDomain('mail.yahoo.co.jp'), 'yahoo.co.jp');
    assert.equal(registrableDomain('portal.nsw.gov.au'), 'nsw.gov.au');
    assert.equal(isPublicSuffix('example.co.at'), false);
    assert.equal(isPublicSuffix('bbc.co.uk'), false);
  });

  it('isolates multi-tenant hosting suffixes per tenant subdomain', () => {
    assert.equal(registrableDomain('app.github.io'), 'app.github.io');
    assert.equal(registrableDomain('docs.app.github.io'), 'app.github.io');
    assert.equal(registrableDomain('foo.vercel.app'), 'foo.vercel.app');
    assert.equal(registrableDomain('preview.foo.vercel.app:443'), 'foo.vercel.app');
    assert.equal(registrableDomain('site.netlify.app.'), 'site.netlify.app');
    assert.equal(isPublicSuffix('app.github.io'), false);
    assert.equal(isPublicSuffix('foo.vercel.app'), false);
  });

  it('rejects bare suffixes, multi-tenant roots, and malformed hosts', () => {
    for (const bare of [
      '', 'com', 'uk', 'co.at', 'co.uk', 'com.au', 'github.io', 'vercel.app',
      'pages.dev', 'a..b.com', 'example.com:notaport', 'a:b', ':', '::',
    ]) {
      assert.equal(isPublicSuffix(bare), true, `expected ${bare} to be public suffix`);
      assert.equal(registrableDomain(bare), null, `expected ${bare} to return null`);
    }
  });

  it('accepts IP literals and localhost with or without ports', () => {
    assert.equal(registrableDomain('localhost'), 'localhost');
    assert.equal(registrableDomain('localhost:5173'), 'localhost');
    assert.equal(registrableDomain('127.0.0.1'), '127.0.0.1');
    assert.equal(registrableDomain('192.168.1.10:8080'), '192.168.1.10');
    assert.equal(registrableDomain('[::1]:8443'), '::1');
    assert.equal(registrableDomain('2001:db8::1'), '2001:db8::1');
    for (const host of ['localhost', '127.0.0.1', '::1', '2001:db8::1']) {
      assert.equal(isIpOrLocalhost(host), true);
      assert.equal(isPublicSuffix(host), false);
    }
    for (const badIp of ['999.999.999.999', 'a:b', ':', '::']) {
      assert.equal(isIpOrLocalhost(badIp), false, `expected ${badIp} not to be IP`);
    }
  });
});

describe('cookieMatchesDomain', () => {
  it('matches exact and subdomain cookies while blocking cross-site leakage', () => {
    assert.equal(cookieMatchesDomain('github.com', 'github.com'), true);
    assert.equal(cookieMatchesDomain('.github.com', 'github.com'), true);
    assert.equal(cookieMatchesDomain('api.github.com', 'github.com'), true);
    assert.equal(cookieMatchesDomain('.api.github.com', 'github.com'), true);
    assert.equal(cookieMatchesDomain('.notgithub.com', 'github.com'), false);
    assert.equal(cookieMatchesDomain('.github.io', 'app.github.io'), false);
    assert.equal(cookieMatchesDomain('other.github.io', 'app.github.io'), false);
    assert.equal(cookieMatchesDomain('app.github.io', 'app.github.io'), true);
    assert.equal(cookieMatchesDomain('127.0.0.1', '127.0.0.1'), true);
    assert.equal(cookieMatchesDomain('sub.127.0.0.1', '127.0.0.1'), false);
  });
});

describe('fitRequestToBudget', () => {
  function makeCookie(idx, valueSize) {
    return {
      domain: '.example.com', hostOnly: false, path: '/', name: `c_${idx}`,
      value: 'a'.repeat(valueSize), expirationDate: null, session: true,
      secure: true, httpOnly: true, sameSite: 'lax',
    };
  }

  it('leaves requests under 960 KiB completely intact', () => {
    const request = {
      op: 'transfer', profileId: 'p1', url: 'https://example.com',
      cookies: [makeCookie(1, 512), makeCookie(2, 512)], hints: null, alignFingerprint: true,
    };
    assert.deepEqual(fitRequestToBudget(request), { fits: true, trimmed: 0 });
    assert.equal(request.cookies.length, 2);
    assert.ok(serializedUtf8Bytes(request) <= MAX_NATIVE_BYTES);
  });

  it('trims trailing cookies accurately under 960 KiB when over budget', () => {
    const cookies = Array.from({ length: 120 }, (_, i) => makeCookie(i, 10_000));
    const request = {
      op: 'transfer', profileId: 'p1', url: 'https://example.com',
      cookies, hints: null, alignFingerprint: true,
    };
    assert.ok(serializedUtf8Bytes(request) > MAX_NATIVE_BYTES);
    const result = fitRequestToBudget(request);
    assert.equal(result.fits, true);
    assert.ok(result.trimmed > 0);
    assert.equal(request.cookies.length + result.trimmed, 120);
    assert.equal(request.cookies[0].name, 'c_0');
    assert.ok(serializedUtf8Bytes(request) <= MAX_NATIVE_BYTES);
  });

  it('returns fits: false for a single cookie or non-cookie payload exceeding budget', () => {
    const req1 = {
      op: 'transfer', profileId: 'p1', url: 'https://example.com',
      cookies: [makeCookie(0, MAX_NATIVE_BYTES + 4096)], hints: null, alignFingerprint: false,
    };
    assert.deepEqual(fitRequestToBudget(req1), { fits: false, trimmed: 1 });
    assert.equal(req1.cookies.length, 0);

    const req2 = {
      op: 'transfer', profileId: 'p1', url: `https://example.com/${'x'.repeat(MAX_NATIVE_BYTES)}`,
      cookies: [], hints: null, alignFingerprint: false,
    };
    assert.deepEqual(fitRequestToBudget(req2), { fits: false, trimmed: 0 });
  });
});

describe('pruneMap', () => {
  it('expires entries older than cutoff and filters invalid or bare-suffix entries', () => {
    const raw = {
      '1': [
        { domain: 'old.com', ts: 500 },
        { domain: 'github.com', ts: 1000 },
        { domain: 'co.uk', ts: 1500 },
        { domain: 'github.io', ts: 1500 },
        { domain: 'Example.ORG.', ts: 1600 },
        { domain: 'bad-ts.com', ts: Number.NaN },
      ],
      '2': [{ domain: 'expired.com', ts: 999 }],
      '-1': [{ domain: 'negative-tab.com', ts: 2000 }],
      abc: [{ domain: 'non-numeric-tab.com', ts: 2000 }],
    };
    const pruned = pruneMap(raw, 1000);
    assert.equal(pruned.size, 1);
    assert.deepEqual(pruned.get(1), [
      { domain: 'github.com', ts: 1000 },
      { domain: 'example.org', ts: 1600 },
    ]);
  });

  it('enforces per-tab domain cap and total tab cap keeping most recent entries', () => {
    const manyDomains = Array.from({ length: MAX_CHAIN_DOMAINS + 5 }, (_, i) => ({
      domain: `site${i}.example.com`, ts: 1000 + i,
    }));
    const raw = {
      '1': manyDomains,
      '2': [{ domain: 'older.example.com', ts: 1000 }],
      '3': [{ domain: 'newest.example.com', ts: 5000 }],
      '4': [{ domain: 'middle.example.com', ts: 3000 }],
    };
    const pruned = pruneMap(raw, 1000, MAX_CHAIN_DOMAINS, 3);
    assert.equal(pruned.size, 3);
    assert.equal(pruned.has(2), false);
    assert.equal(pruned.get(1).length, MAX_CHAIN_DOMAINS);
    assert.equal(pruned.get(1)[0].domain, 'site5.example.com');
    assert.equal(pruned.get(1)[MAX_CHAIN_DOMAINS - 1].domain, `site${MAX_CHAIN_DOMAINS + 4}.example.com`);
  });
});

describe('selectPreferredProfile & translateMessage', () => {
  const profiles = [
    { id: 'stopped', name: 'Stopped', hasBrowser: true, running: false },
    { id: 'ready-a', name: 'Work', hasBrowser: true, running: true },
    { id: 'ready-b', name: 'Personal', hasBrowser: true, running: true },
    { id: 'no-browser', name: 'Bare', hasBrowser: false, running: true },
  ];

  it('prefers saved profile if eligible, else falls back to first eligible', () => {
    assert.equal(selectPreferredProfile(profiles, 'ready-b'), 'ready-b');
    assert.equal(selectPreferredProfile(profiles, 'stopped'), 'ready-a');
    assert.equal(selectPreferredProfile(profiles, 'no-browser'), 'ready-a');
    assert.equal(selectPreferredProfile(profiles, 'deleted-id'), 'ready-a');
    assert.equal(selectPreferredProfile(profiles, null), 'ready-a');
  });

  it('falls back gracefully when no profile is running', () => {
    const allStopped = [
      { id: 'p1', name: 'One', hasBrowser: true, running: false },
      { id: 'p2', name: 'Two', hasBrowser: true, running: false },
    ];
    assert.equal(selectPreferredProfile(allStopped, 'p2'), 'p2');
    assert.equal(selectPreferredProfile(allStopped, 'missing'), 'p1');
    assert.equal(selectPreferredProfile([], 'p1'), null);
  });

  it('translates via i18n API and falls back with placeholder replacement', () => {
    const fakeI18n = { getMessage: (key, subs) => (key === 'k' ? `Hit ${subs?.[0] ?? ''}` : '') };
    assert.equal(translateMessage(fakeI18n, 'k', 'Fallback $1', [7]), 'Hit 7');
    assert.equal(translateMessage(fakeI18n, 'missing', 'Fallback $1', [9]), 'Fallback 9');
    assert.equal(translateMessage(null, 'k', 'Plain text'), 'Plain text');
  });
});

describe('callWebExtApi', () => {
  it('resolves Promise-based browser APIs and rejects sync throws', async () => {
    const ok = await callWebExtApi({}, true, (a, b) => Promise.resolve(a + b), 2, 3);
    assert.equal(ok, 5);
    await assert.rejects(
      () => callWebExtApi({}, true, () => { throw new Error('boom-browser'); }),
      /boom-browser/
    );
  });

  it('handles Chrome callback APIs, runtime.lastError, and sync throws', async () => {
    const chromeApi = { runtime: { lastError: null } };
    const val = await callWebExtApi(chromeApi, false, (arg, cb) => cb(`ok:${arg}`), 'ping');
    assert.equal(val, 'ok:ping');

    const errApi = { runtime: { lastError: { message: 'native host exited' } } };
    await assert.rejects(
      () => callWebExtApi(errApi, false, (cb) => cb(undefined)),
      /native host exited/
    );

    await assert.rejects(
      () => callWebExtApi(chromeApi, false, () => { throw new Error('boom-chrome'); }),
      /boom-chrome/
    );
  });
});

describe('protocol self-healing, hints, and cookie totals', () => {
  it('detects stale MV3 background worker via protocolVersion mismatch', () => {
    assert.equal(EXT_PROTOCOL_VERSION, 2);
    assert.equal(isProtocolMismatch({ protocolVersion: EXT_PROTOCOL_VERSION }), false);
    assert.equal(isProtocolMismatch({ tabUrl: 'https://example.com' }), true);
    assert.equal(isProtocolMismatch({ protocolVersion: 1 }), true);
    assert.equal(isProtocolMismatch(null), true);
  });

  it('detects Unknown action errors across all 6 locales', () => {
    for (const err of [
      'Unknown action.',
      { ok: false, error: 'Unknown action.' },
      { ok: false, error: 'Неизвестное действие.' },
      { ok: false, error: 'Acción desconocida.' },
      { ok: false, error: '未知操作。' },
      { ok: false, error: '不明な操作です。' },
      { ok: false, error: '알 수 없는 작업입니다.' },
    ]) {
      assert.equal(isStaleWorkerError(err), true, `expected stale worker match for ${JSON.stringify(err)}`);
    }
    assert.equal(isStaleWorkerError({ ok: false, error: 'Profile is stopped.' }), false);
    assert.equal(isStaleWorkerError(null), false);
  });

  it('detects OS hints and formats structured hint items and summary labels', () => {
    assert.equal(detectOsHint({ userAgentData: { platform: 'macOS' } }), 'macos');
    assert.equal(detectOsHint({ platform: 'Win32' }), 'windows');
    assert.equal(detectOsHint({ userAgent: 'Mozilla/5.0 (X11; Linux x86_64)' }), 'linux');
    assert.equal(detectOsHint({}), null);

    const sample = {
      os: 'macos',
      screen: { width: 1920, height: 1080 },
      language: 'en-US',
      timezone: 'Europe/Berlin',
    };
    assert.deepEqual(formatHintItems(sample), [
      { kind: 'os', label: 'macOS' },
      { kind: 'screen', label: '1920×1080' },
      { kind: 'language', label: 'en-US' },
      { kind: 'timezone', label: 'Europe/Berlin' },
    ]);
    assert.deepEqual(formatHintsSummary(sample), ['macOS', '1920×1080', 'en-US', 'Europe/Berlin']);
    assert.deepEqual(formatHintItems(null), []);
  });

  it('sums cookies across selected domains and flags unknown counts', () => {
    const items = [
      { domain: 'github.com', count: 9 },
      { domain: 'accounts.google.com', count: 5 },
      { domain: 'unknown.example', count: null },
    ];
    assert.deepEqual(sumSelectedCookies(items, ['github.com', 'accounts.google.com']), { total: 14, known: true });
    assert.deepEqual(sumSelectedCookies(items, ['github.com']), { total: 9, known: true });
    assert.deepEqual(sumSelectedCookies(items, ['github.com', 'unknown.example']), { total: 9, known: false });
    assert.deepEqual(sumSelectedCookies(items, []), { total: 0, known: true });
  });
});
