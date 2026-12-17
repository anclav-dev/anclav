#!/usr/bin/env node
// Writes the session-transfer extension's Public Suffix List snapshot
// (`extensions/session-transfer/psl.js` and its `firefox/` copy) from a
// public_suffix_list.dat (https://publicsuffix.org/list/), so the extension
// can tell sites on shared hosting apart (store-a.myshopify.com is its own
// site). Rules are kept as ASCII (punycode), as browsers give host names.
//
// Usage: node scripts/extension-psl.mjs <public_suffix_list.dat> [source note]
import fs from 'node:fs';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { domainToASCII } from 'node:url';

const [, , listPath, note = path.basename(process.argv[2] ?? '')] = process.argv;
if (!listPath) {
  console.error('usage: node scripts/extension-psl.mjs <public_suffix_list.dat> [source note]');
  process.exit(2);
}

const ascii = (name) => {
  const out = domainToASCII(name);
  if (!out) throw new Error(`not a domain name: ${name}`);
  return out;
};

const rules = new Set();
for (const raw of fs.readFileSync(listPath, 'utf8').split(/\r?\n/)) {
  const line = raw.trim().split(/\s/)[0];
  if (!line || line.startsWith('//')) continue;
  if (line.startsWith('!')) rules.add(`!${ascii(line.slice(1))}`);
  else if (line.startsWith('*.')) rules.add(`*.${ascii(line.slice(2))}`);
  else rules.add(ascii(line));
}
if (rules.size < 5000) throw new Error(`only ${rules.size} rules: not a full list`);

// Grouped by their last label, as `tld:rest rest rest`: about a third smaller.
// A rule that is a top label alone says nothing the list's default rule ("*":
// any top label is public) does not, so it is left out.
const byTld = new Map();
for (const rule of [...rules].sort()) {
  const prefix = rule.startsWith('!') ? '!' : '';
  const body = prefix ? rule.slice(1) : rule;
  const dot = body.lastIndexOf('.');
  if (dot === -1) continue;
  const tld = body.slice(dot + 1);
  if (!byTld.has(tld)) byTld.set(tld, []);
  byTld.get(tld).push(`${prefix}${body.slice(0, dot)}`);
}
const lines = [...byTld.keys()].sort().map((tld) => `${tld}:${byTld.get(tld).join(' ')}`);

const text = `'use strict';

// Public Suffix List snapshot (${rules.size} rules, ${note}), grouped by top
// label as "tld:rest rest ...", where "a.b" under "tld" is the rule
// "a.b.tld", "*" or "*.x" a wildcard and "!x" an exception (bare top labels
// are left out: the list's default rule covers them). Made by
// scripts/extension-psl.mjs; read by helpers.js.
//
// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this file,
// You can obtain one at https://mozilla.org/MPL/2.0/.

(function initAnclavPublicSuffixes(root) {
  const RULES = \`${lines.join('\n')}\`;
  if (root && typeof root === 'object') root.AnclavPublicSuffixes = RULES;
  if (typeof module !== 'undefined' && module.exports) module.exports = RULES;
})(typeof globalThis !== 'undefined' ? globalThis : self);
`;
const extRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), '..', 'extensions', 'session-transfer');
for (const dir of [extRoot, path.join(extRoot, 'firefox')]) {
  fs.writeFileSync(path.join(dir, 'psl.js'), text);
}
console.log(`wrote ${rules.size} rules (${text.length} bytes) to psl.js and firefox/psl.js`);
