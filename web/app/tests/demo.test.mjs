import assert from 'node:assert/strict';
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';
import { problems } from '../scripts/demo.mjs';

test('a demo with a way out is found', async () => {
  const folder = await mkdtemp(join(tmpdir(), 'family-demo-'));
  const look = async (name, text) => { await writeFile(join(folder, name), text); const found = await problems(folder); await rm(join(folder, name)); return found.length; };
  try {
    await mkdir(join(folder, 'assets'));
    assert.equal(await look('assets/a.js', 'x="http://www.w3.org/2000/svg";y="https://react.dev/errors/"+n'), 0);
    for (const bad of ['"https://family.example/api"', '"wss://x.example"', 'fetch("./x")', 'new XMLHttpRequest', 'localStorage.a=1', 'document.cookie', 'navigator.serviceWorker', 'indexedDB.open("a")', 'get("plans")', '{type:"password"}', '"Sign in with GoreeCloud"']) assert.equal(await look('assets/a.js', bad), 1, bad);
    assert.equal(await look('manifest.webmanifest', '{}'), 1);
    assert.equal(await look('worker.js', ''), 1);
  } finally { await rm(folder, { recursive: true, force: true }); }
});
