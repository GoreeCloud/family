// SPDX-License-Identifier: AGPL-3.0-or-later
// Uses the finished build in a real Chrome: node tests/browser.mjs dist
// Set CHROME to the browser. Nothing leaves this computer.
import assert from 'node:assert/strict';
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { chromium } from 'playwright-core';
import { writeWorker } from '../scripts/worker.mjs';

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.webmanifest': 'application/manifest+json', '.txt': 'text/plain' };
const folder = await mkdtemp(join(tmpdir(), 'family-browser-'));
await cp(process.argv[2] ?? 'dist', folder, { recursive: true });
let open = true;
const server = createServer(async (q, r) => {
  // Below a folder, because the app must not depend on the top of a site.
  const path = normalize(new URL(q.url, 'http://x').pathname).replace(/^\/family\//, '') || 'index.html';
  if (!open) { r.destroy(); return; }
  try {
    const body = await readFile(join(folder, path));
    r.writeHead(200, { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream', 'cache-control': 'no-cache', 'x-content-type-options': 'nosniff' }).end(body);
  } catch { r.writeHead(404).end(); }
});
await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
const BASE = `http://127.0.0.1:${server.address().port}/family/`;
const browser = await chromium.launch({ executablePath: process.env.CHROME ?? '/usr/bin/google-chrome' });
let checks = 0;
const ok = (value, text) => { checks += 1; assert.ok(value, text); };
const same = (a, b, text) => { checks += 1; assert.deepEqual(a, b, text); };

async function window_(options = {}) {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, serviceWorkers: 'block', ...options });
  const page = await context.newPage();
  const problems = [];
  page.on('console', (m) => { if (['error', 'warning'].includes(m.type()) && !m.text().includes('blocked by Playwright')) problems.push(m.text()); });
  page.on('pageerror', (e) => problems.push(String(e)));
  page.on('request', (q) => { if (!q.url().startsWith(BASE)) problems.push(`outside: ${q.url()}`); });
  const visit = async (place) => { await page.goto('about:blank'); await page.goto(BASE + place); await page.waitForSelector('h1'); await page.evaluate(() => document.fonts.ready); };
  // The text size that a person sets in the browser, not a zoom.
  const textSize = async (standard) => { await (await context.newCDPSession(page)).send('Page.setFontSizes', { fontSizes: { standard } }); };
  return { context, page, problems, visit, textSize };
}
const PLACES = ['#/sign-in', '#/today', '#/calendar', '#/calendar/2027-05-01', '#/calendar/2026-12-29', '#/request', '#/lost', '#/child', '#/to-do', '?family=one#/today', '?family=one#/calendar', '?family=one#/child', '?family=one#/to-do'];
const measure = () => {
  const visible = (e) => { const b = e.getBoundingClientRect(); const c = getComputedStyle(e); return b.width > 0 && b.height > 0 && c.visibility !== 'hidden'; };
  const controls = [...document.querySelectorAll('a[href], button')].filter((e) => visible(e) && !e.classList.contains('skip'));
  return {
    wide: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    small: controls.filter((e) => { const b = e.getBoundingClientRect(); return b.width < 24 || b.height < 24 || (!e.classList.contains('night') && b.height < 43.5); }).map((e) => e.textContent || e.ariaLabel),
    nameless: controls.filter((e) => !(e.ariaLabel || e.textContent.trim())).length,
    cut: [...document.querySelectorAll('h1, h2, h3, p, strong, small, .button, .night')].filter((e) => visible(e) && !e.closest('.sr') && e.clientWidth && (e.scrollWidth > e.clientWidth + 1)).map((e) => e.textContent),
    heads: document.querySelectorAll('h1').length, mains: document.querySelectorAll('main').length,
    font: document.fonts.check('700 16px Figtree'),
    pictures: [...document.querySelectorAll('svg[role=img]')].every((e) => e.getAttribute('aria-label')),
    ids: (() => { const all = [...document.querySelectorAll('[id]')].map((e) => e.id); return all.length - new Set(all).size; })(),
  };
};
async function until(page, question, text) {
  for (let i = 0; i < 100; i += 1) { if (await page.evaluate(question)) { checks += 1; return; } await new Promise((next) => setTimeout(next, 50)); }
  assert.fail(`Waited too long: ${text}`);
}
const title = (w, name) => w.page.waitForFunction((t) => document.title === t, `${name} – Family`);
try {
  // Every place, every size, both themes, and with twice the text size.
  for (const [width, height] of [[320, 640], [390, 844], [430, 932], [600, 960], [820, 1180], [1099, 800], [1100, 800], [1280, 800], [1920, 1080]]) {
    for (const colorScheme of ['light', 'dark']) {
      const w = await window_({ viewport: { width, height }, colorScheme });
      for (const large of width === 390 || width === 1280 ? [false, true] : [false]) for (const place of PLACES) {
        await w.textSize(large ? 32 : 16);
        await w.visit(place);
        const m = await w.page.evaluate(measure);
        const where = `${place} at ${width} ${colorScheme}${large ? ' with large text' : ''}`;
        ok(m.wide <= 0, `${where}: ${m.wide}px too wide`);
        same(m.cut, [], `${where}: cut off`); same(m.small, [], `${where}: too small to touch`);
        same([m.heads, m.mains, m.nameless, m.ids], [1, 1, 0, 0], `${where}: structure`);
        ok(m.font && m.pictures, `${where}: typeface and pictures`);
      }
      same(w.problems, [], `${width} ${colorScheme}`);
      await w.context.close();
    }
  }
  // Nothing at the end of a page may hide behind the floating bar.
  { const w = await window_({ viewport: { width: 320, height: 480 } });
    for (const place of ['#/today', '#/calendar', '#/child', '#/to-do']) {
      await w.visit(place);
      const gap = await w.page.evaluate(() => { scrollTo(0, 1e6); const last = [...document.querySelectorAll('main li')].at(-1).getBoundingClientRect(); return document.querySelector('.dock').getBoundingClientRect().top - last.bottom; });
      ok(gap >= 0, `${place}: the bar covers ${-gap}px`);
    }
    await w.context.close(); }

  const text = (w, s) => w.page.locator(s).first().innerText();
  // Yes.
  { const w = await window_();
    await w.visit('#/sign-in'); await w.page.click('text=Sign in with GoreeCloud'); await title(w, 'Today');
    same(await text(w, 'h1'), 'Mia is at Sam’s'); same(await w.page.title(), 'Today – Family');
    ok((await text(w, '.over')).includes('She goes to Jo on Monday'));
    same(await w.page.evaluate(() => document.activeElement.tagName), 'H1', 'a new page takes the focus');
    await w.page.click('nav >> text=Calendar'); await title(w, 'Calendar'); await w.page.click('text=Jo asks to have Mia that night'); await title(w, 'Request');
    same(await text(w, 'h1'), 'Jo asks to have Mia on Sunday night');
    ok((await text(w, '.text')).includes('She would go one night earlier.'));
    await w.page.click('text=Yes, that works');
    await w.page.waitForSelector('.message.shown');
    same(await text(w, '.message'), 'Agreed. Mia is at Jo’s on Sunday night');
    ok((await text(w, '.keys')).includes('13 nights') && (await text(w, '.keys')).includes('18 nights'));
    ok(await w.page.locator('[aria-label^="Sunday, December 27, at Jo’s"]').count() === 1);
    same(await w.page.locator('text=Jo asks').count(), 0, 'the request is gone');
    await w.page.click('nav >> text=Today'); await title(w, 'Today'); ok((await text(w, '.over')).includes('She goes to Jo on Sunday'));
    await w.visit('#/today'); ok((await text(w, '.over')).includes('Monday'), 'nothing was saved');
    same(await w.page.evaluate(() => [localStorage.length, sessionStorage.length, document.cookie]), [0, 0, '']);
    same(w.problems, []); await w.context.close(); }
  // No.
  { const w = await window_(); await w.visit('#/request'); await w.page.click('.choices >> text=No'); await w.page.waitForSelector('.message.shown');
    same(await text(w, '.message'), 'Nothing changes. Jo can see your answer'); ok((await text(w, '.keys')).includes('14 nights'));
    await w.visit('#/today'); await w.context.close(); }
  // A lost answer.
  { const w = await window_(); await w.visit('?answer=lost#/request'); await w.page.click('text=Yes, that works'); await w.page.waitForSelector('text=Look again');
    same(await text(w, 'h1'), 'Did your yes arrive?'); await w.page.click('text=Look again'); await w.page.waitForSelector('.message.shown');
    same(await text(w, '.message'), 'Agreed. Mia is at Jo’s on Sunday night'); ok((await text(w, '.keys')).includes('13 nights'));
    same(w.problems, []); await w.context.close(); }
  // On a computer, next to the calendar, with the keyboard only.
  { const w = await window_({ viewport: { width: 1280, height: 800 } }); await w.visit('#/calendar');
    const focus = () => w.page.evaluate(() => document.activeElement.getAttribute('aria-label'));
    await w.page.focus('.night.ringed'); same(await focus(), 'Sunday, December 27, at Sam’s, 2 events');
    await w.page.keyboard.press('ArrowUp'); await w.page.waitForFunction(() => document.activeElement.getAttribute('aria-label')?.includes('December 20'));
    await w.page.keyboard.press('ArrowRight'); await w.page.waitForFunction(() => document.activeElement.getAttribute('aria-label')?.includes('December 21'));
    same(await w.page.locator('.month [tabindex="0"]').count(), 1); same(await text(w, 'aside h2'), 'Monday 21'); ok((await text(w, 'aside')).includes('Nothing planned'));
    for (let i = 0; i < 2; i += 1) await w.page.keyboard.press('ArrowDown');
    await w.page.waitForFunction(() => document.querySelector('h1').textContent.startsWith('January')); same(await text(w, 'aside h2'), 'Monday 4');
    await w.page.click('nav >> text=Requests'); await w.page.waitForSelector('aside >> text=Yes, that works'); await w.page.focus('aside >> text=Yes, that works'); await w.page.keyboard.press('Enter');
    await w.page.waitForSelector('.message.shown'); same(await w.page.locator('nav >> text=Requests').count(), 0);
    await w.visit('#/today'); await w.page.keyboard.press('Tab'); ok(await w.page.evaluate(() => document.activeElement.classList.contains('skip')));
    for (let i = 0; i < 30; i += 1) { const m = await w.page.locator('[aria-label="Later month"]'); if (await m.count() && await m.isEnabled()) await m.click(); }
    same(w.problems, []); await w.context.close(); }
  // The plan has an end in both directions.
  { const w = await window_(); await w.visit('#/calendar');
    for (const [name, end] of [['Later month', 'November 2027'], ['Earlier month', 'February']]) { const b = w.page.getByLabel(name); for (let i = 0; i < 40 && await b.isEnabled(); i += 1) await b.click(); ok((await text(w, 'h1')).startsWith(end), `${name} ends at ${await text(w, 'h1')}`); }
    same(w.problems, []); await w.context.close(); }
  // To do, one home, and what is not drawn yet says so.
  { const w = await window_(); await w.visit('#/to-do'); same(await text(w, '.lead'), 'One thing left for you today');
    await w.page.click('text=Pay for the school trip'); same(await text(w, '.lead'), 'Nothing left for you today'); same(await w.page.locator('[aria-checked="true"]').count(), 2);
    await w.page.click('[aria-label="Add something"]'); same(await text(w, '.message'), 'Adding things comes next');
    await w.visit('?family=one#/today'); same(await text(w, 'h1'), 'Only Jo is out');
    await w.visit('?family=one#/calendar'); same(await w.page.locator('.night.second').count(), 0);
    for (const odd of ['#/nowhere', '#/calendar/2026-02-31', '#/calendar/1999-01-01', '#/calendar/%3Cimg%3E']) { await w.visit(odd); ok(await w.page.locator('h1').count() === 1, odd); }
    same(w.problems, []); await w.context.close(); }

  // It can be installed, opens without a connection, and updates as a whole.
  { const context = await browser.newContext({ viewport: { width: 390, height: 844 } }); const page = await context.newPage();
    await page.goto(BASE); await page.evaluate(() => navigator.serviceWorker.ready);
    const cdp = await context.newCDPSession(page);
    // Chrome never installs from a private window, which is what a test runs in.
    same((await cdp.send('Page.getInstallabilityErrors')).installabilityErrors.map((e) => e.errorId).filter((e) => e !== 'in-incognito'), []);
    const manifest = JSON.parse((await cdp.send('Page.getAppManifest')).data); same([manifest.name, manifest.short_name], ['Family', 'Family']);
    const names = () => page.evaluate(() => caches.keys());
    const [first] = await names(); await page.reload(); await page.waitForSelector('h1');
    open = false;
    for (const place of ['#/today', '?family=one#/today', '#/calendar']) { await page.goto('about:blank'); await page.goto(BASE + place); await page.waitForSelector('h1'); ok(await page.evaluate(() => document.fonts.load('700 16px Figtree').then((f) => f.length > 0)), `${place} without a connection`); }
    open = true;
    await writeFile(join(folder, 'version.txt'), 'two'); const second = await writeWorker(folder);
    await page.evaluate(async () => { await (await navigator.serviceWorker.getRegistration()).update(); });
    await until(page, async () => (await navigator.serviceWorker.getRegistration()).waiting !== null, 'the new version waits');
    ok((await names()).includes(first), 'the open version stays whole');
    await page.close(); const again = await context.newPage(); await again.goto(`${BASE}#/today`); await again.waitForSelector('h1');
    await until(again, async () => (await caches.keys()).length === 1, 'the old version goes');
    same(await again.evaluate(() => caches.keys()), [`family-app-${second.version}`]);
    await writeWorker(folder, true); await again.evaluate(async () => { await (await navigator.serviceWorker.getRegistration()).update(); });
    await until(again, async () => (await caches.keys()).length === 0 && !(await navigator.serviceWorker.getRegistration()), 'the withdrawal');
    await again.reload(); await again.waitForSelector('h1'); checks += 1; await context.close(); }
  console.log(`${checks} browser checks passed in Chrome ${browser.version()}`);
} finally { await browser.close(); server.close(); server.closeAllConnections(); await rm(folder, { recursive: true, force: true }); }
