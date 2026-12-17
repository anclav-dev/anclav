import assert from 'node:assert/strict';
import { createRequire } from 'node:module';
import { describe, it } from 'node:test';

const require = createRequire(import.meta.url);

const { MAX_CHAIN_DOMAINS, registrableDomain } = require('../helpers.js');
const { navigationKind, chainStarted, chainCommitted, chainDomains, pruneMap } = require('../chain.js');

describe('pruneMap', () => {
  const rec = (flow, entries, pending = null) => ({ flow, pending, entries });
  it('expires entries older than cutoff and filters invalid or bare-suffix entries', () => {
    const raw = {
      '1': rec(2, [
        { domain: 'old.com', ts: 500, flow: 1 },
        { domain: 'github.com', ts: 1000, flow: 2, sent: 'yes' },
        { domain: 'co.uk', ts: 1500, flow: 2 },
        { domain: 'github.io', ts: 1500, flow: 2 },
        { domain: 'myshopify.com', ts: 1500, flow: 2 },
        { domain: 'Example.ORG.', ts: 1600, flow: 2 },
        { domain: 'bad-ts.com', ts: Number.NaN, flow: 2 },
        { domain: 'no-flow.com', ts: 1600 },
      ]),
      '2': rec(1, [{ domain: 'expired.com', ts: 999, flow: 1 }]),
      '3': [{ domain: 'old-format.com', ts: 2000 }],
      '-1': rec(1, [{ domain: 'negative-tab.com', ts: 2000, flow: 1 }]),
      abc: rec(1, [{ domain: 'non-numeric-tab.com', ts: 2000, flow: 1 }]),
    };
    const pruned = pruneMap(raw, 1000);
    assert.equal(pruned.size, 1);
    assert.deepEqual(pruned.get(1), rec(2, [
      { domain: 'github.com', ts: 1000, flow: 2, sent: false },
      { domain: 'example.org', ts: 1600, flow: 2, sent: false },
    ]));
  });

  it('keeps a pending start and enforces per-tab and total tab caps', () => {
    const manyDomains = Array.from({ length: MAX_CHAIN_DOMAINS + 5 }, (_, i) => ({
      domain: `site${i}.example.com`, ts: 1000 + i, flow: 1,
    }));
    const raw = {
      '1': rec(1, manyDomains),
      '2': rec(1, [{ domain: 'older.example.com', ts: 1000, flow: 1 }]),
      '3': rec(1, [], { domain: 'newest.example.com', ts: 5000 }),
      '4': rec(1, [{ domain: 'middle.example.com', ts: 3000, flow: 1 }]),
    };
    const pruned = pruneMap(raw, 1000, MAX_CHAIN_DOMAINS, 3);
    assert.equal(pruned.size, 3);
    assert.equal(pruned.has(2), false);
    assert.deepEqual(pruned.get(3), rec(1, [], { domain: 'newest.example.com', ts: 5000 }));
    assert.equal(pruned.get(1).entries.length, MAX_CHAIN_DOMAINS);
    assert.equal(pruned.get(1).entries[0].domain, 'site5.example.com');
    assert.equal(pruned.get(1).entries[MAX_CHAIN_DOMAINS - 1].domain, `site${MAX_CHAIN_DOMAINS + 4}.example.com`);
  });
});

describe('the tab\'s sign-in chain', () => {
  // Replays top-level navigations as the background records them.
  const replay = (steps) => {
    let chain = null;
    let ts = 1000;
    for (const [url, details] of steps) {
      const domain = registrableDomain(new URL(url).hostname);
      if (details.start) chain = chainStarted(chain, registrableDomain(new URL(details.start).hostname), ts);
      chain = chainCommitted(chain, domain, navigationKind(details), ts);
      ts += 1;
    }
    return chain;
  };
  const ticked = (chain, current) => chainDomains(chain, current).filter((d) => d.chain).map((d) => d.domain);
  const listed = (chain, current) => chainDomains(chain, current).map((d) => d.domain);

  it('ticks only the current site after a typed navigation from another one', () => {
    const chain = replay([
      ['https://mail.google.com/', { transitionType: 'typed', transitionQualifiers: ['from_address_bar'] }],
      ['https://shop.example/', { transitionType: 'typed', transitionQualifiers: ['from_address_bar'] }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example'), ['shop.example']);
    assert.deepEqual(listed(chain, 'shop.example'), ['shop.example', 'google.com'], 'the other site stays listed, unticked');
  });

  it('does not tick personal browsing before signing in on a site (the reviewed case)', () => {
    const chain = replay([
      ['https://mail.google.com/mail/u/0/', { transitionType: 'typed', transitionQualifiers: [] }],
      ['https://shop.example/', { transitionType: 'link', transitionQualifiers: [] }],
      ['https://shop.example/login', { transitionType: 'link', transitionQualifiers: [] }],
      ['https://shop.example/account', { transitionType: 'form_submit', transitionQualifiers: ['server_redirect'], start: 'https://shop.example/login' }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example'), ['shop.example']);
  });

  it('ticks the identity provider a login redirected through', () => {
    const chain = replay([
      ['https://shop.example/', { transitionType: 'typed', transitionQualifiers: ['from_address_bar'] }],
      ['https://accounts.google.com/o/oauth2/auth', { transitionType: 'link', transitionQualifiers: ['server_redirect'], start: 'https://shop.example/auth/google' }],
      ['https://accounts.google.com/signin/challenge', { transitionType: 'link', transitionQualifiers: [] }],
      ['https://shop.example/dashboard', { transitionType: 'form_submit', transitionQualifiers: ['server_redirect'], start: 'https://accounts.google.com/signin/approve' }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example').sort(), ['google.com', 'shop.example']);
  });

  it('keeps tenants of shared hosting apart', () => {
    const chain = replay([
      ['https://store-b.myshopify.com/', { transitionType: 'typed', transitionQualifiers: [] }],
      ['https://store-a.myshopify.com/', { transitionType: 'link', transitionQualifiers: [] }],
    ]);
    assert.deepEqual(ticked(chain, 'store-a.myshopify.com'), ['store-a.myshopify.com']);
  });
  it('ticks the identity provider only where a sign-in form was sent', () => {
    const chain = replay([
      ['https://shop.example/', { transitionType: 'typed', transitionQualifiers: ['from_address_bar'] }],
      ['https://accounts.google.com/o/oauth2/auth', { transitionType: 'link', transitionQualifiers: [] }],
      ['https://accounts.google.com/signin/challenge', { transitionType: 'form_submit', transitionQualifiers: [] }],
      ['https://shop.example/callback', { transitionType: 'link', transitionQualifiers: ['client_redirect'] }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example').sort(), ['google.com', 'shop.example']);
  });

  it('lists a server-redirect link wrapper (google.com/url) unticked', () => {
    const chain = replay([
      ['https://shop.example/magic-login', { transitionType: 'link', transitionQualifiers: ['server_redirect'], start: 'https://www.google.com/url?q=https://shop.example/magic-login' }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example'), ['shop.example']);
    assert.deepEqual(chainDomains(chain, 'shop.example'), [
      { domain: 'shop.example', chain: true },
      { domain: 'google.com', chain: false },
    ]);
  });

  it('lists a client-redirect link wrapper (l.facebook.com) unticked', () => {
    const chain = replay([
      ['https://l.facebook.com/l.php?u=https://shop.example/', { transitionType: 'link', transitionQualifiers: [] }],
      ['https://shop.example/', { transitionType: 'link', transitionQualifiers: ['client_redirect'] }],
    ]);
    assert.deepEqual(chainDomains(chain, 'shop.example'), [
      { domain: 'shop.example', chain: true },
      { domain: 'facebook.com', chain: false },
    ]);
  });

  it('lists Outlook Safe Links unticked', () => {
    const chain = replay([
      ['https://shop.example/verify', { transitionType: 'link', transitionQualifiers: ['server_redirect'], start: 'https://eur01.safelinks.protection.outlook.com/?url=https%3A%2F%2Fshop.example' }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example'), ['shop.example']);
    assert.ok(listed(chain, 'shop.example').includes('outlook.com'));
  });

  it('forgets a form sent in an earlier flow', () => {
    const chain = replay([
      ['https://accounts.google.com/', { transitionType: 'typed', transitionQualifiers: [] }],
      ['https://myaccount.google.com/', { transitionType: 'form_submit', transitionQualifiers: [] }],
      ['https://shop.example/', { transitionType: 'typed', transitionQualifiers: ['from_address_bar'] }],
    ]);
    assert.deepEqual(ticked(chain, 'shop.example'), ['shop.example']);
  });
});
