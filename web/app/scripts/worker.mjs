// SPDX-License-Identifier: AGPL-3.0-or-later
// Writes the service worker for a finished build: node scripts/worker.mjs dist
// With --withdraw it writes the one that takes a faulty version back.
import { createHash } from 'node:crypto';
import { readdir, readFile, writeFile, rm } from 'node:fs/promises';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const source = (name) => fileURLToPath(new URL(`../worker/${name}`, import.meta.url));
async function files(folder) {
  const all = await readdir(folder, { recursive: true, withFileTypes: true });
  return all.filter((e) => e.isFile()).map((e) => relative(folder, join(e.parentPath, e.name)).split(sep).join('/')).filter((p) => p !== 'worker.js').sort();
}
export async function writeWorker(folder, withdraw = false) {
  const target = join(folder, 'worker.js');
  await rm(target, { force: true });
  if (withdraw) { await writeFile(target, await readFile(source('withdraw.js'))); return null; }
  const list = [];
  const version = createHash('sha256');
  const template = await readFile(source('worker.js'), 'utf8');
  version.update(template);
  for (const path of await files(folder)) {
    const integrity = `sha384-${createHash('sha384').update(await readFile(join(folder, path))).digest('base64')}`;
    list.push({ path, integrity });
    version.update(`${path}\n${integrity}\n`);
  }
  if (!list.some((f) => f.path === 'index.html')) throw new Error('No finished build here');
  const name = version.digest('hex').slice(0, 16);
  await writeFile(target, template.replace('__VERSION__', name).replace('__FILES__', () => JSON.stringify(list)));
  return { version: name, files: list.length };
}
if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const [folder, flag] = process.argv.slice(2);
  if (!folder) throw new Error('Which folder?');
  console.log(await writeWorker(folder, flag === '--withdraw') ?? 'Withdrawal written');
}
