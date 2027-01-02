// SPDX-License-Identifier: AGPL-3.0-or-later
// Takes out what a demo must not have, then looks through every file: node scripts/demo.mjs dist-demo
import { readdir, readFile, rm } from 'node:fs/promises';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

/** A demo is not installed and leaves nothing behind. */
const NOT_HERE = ['manifest.webmanifest', 'icons/icon-512.png', 'worker.js'];
/** Names of formats and the help pages of React, which nothing opens. */
const KNOWN = [/^http:\/\/www\.w3\.org\//, /^https:\/\/react\.dev\/errors\//];
const NEVER = [[/serviceWorker/, 'a service worker'], [/Sign in with/, 'a way to sign in'], [/type:\s*["'`]password|type="password"/, 'a password field'], [/\b(local|session)Storage\b|indexedDB|document\.cookie/, 'storage'],
  [/\bfetch\(|XMLHttpRequest|WebSocket|EventSource|sendBeacon/, 'a way to a server'], [/[?&]plans=|["'`]plans["'`]/, 'a special address']];
export async function problems(folder) {
  const found = [];
  for (const e of await readdir(folder, { recursive: true, withFileTypes: true })) {
    if (!e.isFile()) continue;
    const path = join(e.parentPath, e.name);
    if (NOT_HERE.some((n) => path.endsWith(join('/', n)))) found.push(`${e.name} does not belong here`);
    if (!/\.(html|js|css|svg|txt|json)$/.test(e.name)) continue;
    const text = await readFile(path, 'utf8');
    if (e.name !== 'OFL.txt') for (const [address] of text.matchAll(/\b(?:https?|wss?):\/\/[^\s"'`<>)\\]+/g)) if (!KNOWN.some((k) => k.test(address))) found.push(`${e.name}: ${address}`);
    for (const [what, name] of NEVER) if (what.test(text)) found.push(`${e.name}: ${name}`);
  }
  return found;
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const folder = process.argv[2];
  if (!folder) throw new Error('Which folder?');
  for (const name of NOT_HERE) await rm(join(folder, name), { force: true });
  const found = await problems(folder);
  // Whoever gets the files also gets the licenses of the outside parts in them.
  const licenses = await readFile(join(folder, 'licenses.md'), 'utf8').catch(() => '');
  for (const part of ['react', 'react-dom', 'scheduler']) if (!licenses.includes(`## ${part} - `)) found.push(`The license of ${part} is missing`);
  await readFile(join(folder, 'fonts', 'OFL.txt')).catch(() => found.push('The license of the typeface is missing'));
  if (found.length) { console.error(`This demo is not isolated:\n${found.join('\n')}`); process.exit(1); }
  console.log('Demo: no address, sign-in, storage or worker in any file');
}
