import assert from 'node:assert/strict';
import { mkdtemp, mkdir, readFile, writeFile, rm } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import vm from 'node:vm';
import { writeWorker } from '../scripts/worker.mjs';

async function build(change = '') {
  const folder = await mkdtemp(join(tmpdir(), 'family-worker-'));
  await mkdir(join(folder, 'assets'));
  await writeFile(join(folder, 'index.html'), 'page');
  await writeFile(join(folder, 'assets', 'app.js'), `app${change}`);
  return folder;
}
function run(code, { broken, stores = new Map() } = {}) {
  const on = {};
  const fetched = [];
  const cache = (name) => ({
    put: async (key, value) => void stores.get(name).set(key, value),
    match: async (key) => stores.get(name)?.get(key),
  });
  const state = { gone: false };
  const self = {
    location: { origin: 'https://family.test' },
    registration: { scope: 'https://family.test/app/', unregister: async () => { state.gone = true; } },
    addEventListener: (name, f) => { on[name] = f; }, skipWaiting: () => undefined,
  };
  const caches = {
    open: async (name) => { if (!stores.has(name)) stores.set(name, new Map()); return cache(name); },
    keys: async () => [...stores.keys()], delete: async (name) => stores.delete(name),
  };
  const fetch = async (r) => { fetched.push(r.url); return { ok: r.url !== broken, redirected: false, from: 'network', url: r.url }; };
  class Request { constructor(url, o) { Object.assign(this, o, { url }); } }
  vm.runInNewContext(code, { self, caches, fetch, Request, URL, Set, Promise, Error });
  const wait = async (name) => { let p; on[name]({ waitUntil: (x) => { p = x; } }); await p; };
  const ask = async (request) => { let p; on.fetch({ request: { method: 'GET', mode: 'cors', ...request }, respondWith: (x) => { p = x; } }); return p; };
  return { wait, ask, stores, fetched, state };
}
const BASE = 'https://family.test/app/';

test('a version is kept whole, by its own name', async () => {
  const folder = await build();
  const { version, files } = await writeWorker(folder);
  assert.equal(files, 2);
  const code = await readFile(join(folder, 'worker.js'), 'utf8');
  assert.ok(!code.includes('__'));
  const w = run(code);
  await w.wait('install');
  assert.deepEqual([...w.stores.keys()], [`family-app-${version}`]);
  assert.equal(w.stores.get(`family-app-${version}`).size, 2);
  assert.deepEqual(await writeWorker(folder), { version, files }, 'the same files give the same version');
  const other = await build('!');
  assert.notEqual((await writeWorker(other)).version, version);
  await rm(folder, { recursive: true }); await rm(other, { recursive: true });
});
test('one missing file stops the whole version', async () => {
  const folder = await build();
  await writeWorker(folder);
  const w = run(await readFile(join(folder, 'worker.js'), 'utf8'), { broken: `${BASE}assets/app.js` });
  await assert.rejects(w.wait('install'), /Incomplete/);
  assert.equal(w.stores.size, 0);
  await rm(folder, { recursive: true });
});
test('only the files of the app are answered, everything else is left alone', async () => {
  const folder = await build();
  await writeWorker(folder);
  const w = run(await readFile(join(folder, 'worker.js'), 'utf8'), { stores: new Map([['family-app-old', new Map()], ['someone-else', new Map()]]) });
  await w.wait('install'); await w.wait('activate');
  assert.ok(!w.stores.has('family-app-old')); assert.ok(w.stores.has('someone-else'));
  assert.equal((await w.ask({ url: `${BASE}?family=one#/today`, mode: 'navigate' })).url, `${BASE}index.html`);
  assert.equal((await w.ask({ url: `${BASE}assets/app.js` })).url, `${BASE}assets/app.js`);
  for (const r of [{ url: `${BASE}api/days` }, { url: `${BASE}assets/app.js`, method: 'POST' }, { url: 'https://other.test/app/assets/app.js' }, { url: `${BASE}auth/callback?code=x`, mode: 'navigate' }]) assert.equal(await w.ask(r), undefined);
  assert.equal([...w.stores.values()].reduce((n, s) => n + s.size, 0), 2, 'nothing was added');
  await rm(folder, { recursive: true });
});
test('a faulty version can be taken back', async () => {
  const folder = await build();
  assert.equal(await writeWorker(folder, true), null);
  const w = run(await readFile(join(folder, 'worker.js'), 'utf8'), { stores: new Map([['family-app-bad', new Map()], ['someone-else', new Map()]]) });
  await w.wait('activate');
  assert.deepEqual([...w.stores.keys()], ['someone-else']); assert.ok(w.state.gone);
  await rm(folder, { recursive: true });
});
