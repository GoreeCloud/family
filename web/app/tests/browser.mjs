// SPDX-License-Identifier: AGPL-3.0-or-later
// Uses the finished builds in a real Chrome: node tests/browser.mjs dist dist-demo
// Set CHROME to the browser. Nothing leaves this computer.
import assert from 'node:assert/strict';
import { cp, mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { tmpdir } from 'node:os';
import { extname, join, normalize } from 'node:path';
import { chromium } from 'playwright-core';
import { problems as demoProblems } from '../scripts/demo.mjs';
import { writeWorker } from '../scripts/worker.mjs';

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon', '.woff2': 'font/woff2', '.webmanifest': 'application/manifest+json', '.txt': 'text/plain' };
const folder = await mkdtemp(join(tmpdir(), 'family-browser-'));
await cp(process.argv[2] ?? 'dist', folder, { recursive: true });
const demoFolder = process.argv[3] ?? 'dist-demo';
let open = true;
const server = createServer(async (q, r) => {
  // Below a folder, because the app must not depend on the top of a site.
  const asked = normalize(new URL(q.url, 'http://x').pathname);
  const demo = asked.startsWith('/try/');
  const path = asked.replace(/^\/(family|try)\//, '') || 'index.html';
  if (!open) { r.destroy(); return; }
  try {
    const body = await readFile(join(demo ? demoFolder : folder, path));
    r.writeHead(200, { 'content-type': TYPES[extname(path)] ?? 'application/octet-stream', 'cache-control': 'no-cache', 'x-content-type-options': 'nosniff' }).end(body);
  } catch { r.writeHead(404).end(); }
});
await new Promise((ready) => server.listen(0, '127.0.0.1', ready));
const BASE = `http://127.0.0.1:${server.address().port}/family/`;
const DEMO = `http://127.0.0.1:${server.address().port}/try/`;
const browser = await chromium.launch({ executablePath: process.env.CHROME ?? '/usr/bin/google-chrome' });
let checks = 0;
const ok = (value, text) => { checks += 1; assert.ok(value, text); };
const same = (a, b, text) => { checks += 1; assert.deepEqual(a, b, text); };

async function window_({ base = BASE, clock, ...options } = {}) {
  const context = await browser.newContext({ viewport: { width: 390, height: 844 }, serviceWorkers: 'block', ...options });
  const page = await context.newPage();
  if (clock) await page.clock.install({ time: new Date('2026-12-26T09:12:00') });
  const problems = [];
  page.on('console', (m) => { if (['error', 'warning'].includes(m.type()) && !m.text().includes('blocked by Playwright')) problems.push(`${m.text()} ${m.location().url}`); });
  page.on('pageerror', (e) => problems.push(String(e)));
  page.on('request', (q) => { if (!q.url().startsWith(base)) problems.push(`outside: ${q.url()}`); });
  const visit = async (place) => { await page.goto('about:blank'); await page.goto(base + place); await page.waitForSelector('h1'); await page.evaluate(() => document.fonts.ready); };
  // The text size that a person sets in the browser, not a zoom.
  const textSize = async (standard) => { await (await context.newCDPSession(page)).send('Page.setFontSizes', { fontSizes: { standard } }); };
  return { context, page, problems, visit, textSize };
}
const PLACES = ['#/sign-in', '#/today', '#/calendar', '#/calendar/2027-05-01', '#/calendar/2026-12-29', '#/request', '#/lost', '#/child', '#/to-do', '?family=one#/today', '?family=one#/calendar', '?family=one#/child', '?family=one#/to-do',
  '#/add', '#/add/2027-01-15', '#/ask', '?asked=yes#/ask', '?asked=yes#/requests', '#/requests', '#/emergency', '#/health', '#/school', '#/sizes', '#/papers', '#/settings', '#/profile', '#/privacy', '#/ai', '#/labs', '?labs=ideas#/labs', '?labs=ideas#/settings', '#/support', '#/setup/1', '#/setup/2', '#/setup/3', '#/setup/4', '?today=free#/today', '?family=one&today=free#/today', '?family=one#/settings', '?family=one#/ask',
  '?plans=never#/today', '?plans=never#/calendar', '?plans=never#/child', '?plans=never#/add/2027-01-15', '?plans=gone#/today', '?plans=unsure#/calendar', '?family=one&plans=never#/today', '?family=one&plans=never#/calendar', '?family=one&plans=gone#/today'];
const DEMO_PLACES = ['', '#/today', '#/calendar', '#/add', '#/ask', '#/request', '#/child', '#/to-do', '#/emergency', '#/health', '#/school', '#/settings', '#/support', '#/labs', '#/setup/1', '#/setup/2', '#/setup/4'];
const measure = () => {
  const visible = (e) => { const b = e.getBoundingClientRect(); const c = getComputedStyle(e); return b.width > 0 && b.height > 0 && c.visibility !== 'hidden'; };
  const controls = [...document.querySelectorAll('a[href], button, input')].filter((e) => visible(e) && !e.classList.contains('skip'));
  return {
    wide: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    small: controls.filter((e) => { const b = e.getBoundingClientRect(); return b.width < 24 || b.height < 24 || (!e.classList.contains('night') && !e.matches('input') && b.height < 43.5); }).map((e) => e.textContent || e.ariaLabel),
    nameless: controls.filter((e) => !(e.ariaLabel || e.textContent.trim() || e.closest('label') || (e.id && document.querySelector(`label[for="${e.id}"]`)))).length,
    // A word that goes on in the next line was squeezed.
    split: [...document.querySelectorAll('h1, h2, h3, p, strong, small, label, dt, .button, .chip, .facts span')].filter((e) => visible(e) && !e.closest('.sr')).flatMap((e) => [...e.childNodes].filter((n) => n.nodeType === 3).flatMap((n) => [...n.data.matchAll(/[^\s-]+/g)].filter((w) => { const r = document.createRange(); r.setStart(n, w.index); r.setEnd(n, w.index + w[0].length); const tops = [...r.getClientRects()].map((x) => Math.round(x.top)); return Math.max(...tops) - Math.min(...tops) > 8; }).map((w) => w[0]))),
    cut: [...document.querySelectorAll('h1, h2, h3, p, strong, small, .button, .night, .chip, .facts span')].filter((e) => visible(e) && !e.closest('.sr') && e.clientWidth && (e.scrollWidth > e.clientWidth + 1)).map((e) => e.textContent),
    heads: document.querySelectorAll('h1').length, mains: document.querySelectorAll('main').length,
    font: document.fonts.check('700 16px Figtree'),
    pictures: [...document.querySelectorAll('svg[role=img]')].every((e) => e.getAttribute('aria-label')),
    ids: (() => { const all = [...document.querySelectorAll('[id]')].map((e) => e.id); return all.length - new Set(all).size; })(),
  };
};
async function until(page, question, text) {
  for (let i = 0; i < 200; i += 1) { if (await page.evaluate(question)) { checks += 1; return; } await new Promise((next) => setTimeout(next, 50)); }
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
        same(m.cut, [], `${where}: cut off`); same(m.split, [], `${where}: a word is split`); same(m.small, [], `${where}: too small to touch`);
        same([m.heads, m.mains, m.nameless, m.ids], [1, 1, 0, 0], `${where}: structure`);
        ok(m.font && m.pictures, `${where}: typeface and pictures`);
      }
      same(w.problems, [], `${width} ${colorScheme}`);
      await w.context.close();
      const d = await window_({ base: DEMO, viewport: { width, height }, colorScheme });
      for (const large of width === 390 || width === 1280 ? [false, true] : [false]) for (const place of DEMO_PLACES) {
        await d.textSize(large ? 32 : 16);
        await d.visit(place);
        const m = await d.page.evaluate(measure);
        const where = `demo ${place} at ${width} ${colorScheme}${large ? ' with large text' : ''}`;
        ok(m.wide <= 0, `${where}: ${m.wide}px too wide`);
        same([m.cut, m.split, m.small], [[], [], []], `${where}: cut off, split or too small`);
        same([m.heads, m.mains, m.nameless, m.ids], [1, 1, 0, 0], `${where}: structure`);
        const says = await d.page.evaluate(() => { const s = document.querySelector('.strip-top'); return [s ? s.innerText.replace(/\s+/g, ' ') : document.querySelector('main').innerText.includes('This is a demo'), document.querySelectorAll('main input').length > 0 && !document.querySelector('main').innerText.includes('Please don’t enter anything real.'), s ? s.scrollHeight > s.clientHeight + 1 : false]; });
        same(says, [place === '' ? true : 'Demo. Nobody here is real. Start over', false, false], `${where}: says that it is a demo`);
      }
      same(d.problems, [], `demo ${width} ${colorScheme}`);
      await d.context.close();
    }
  }
  // Nothing at the end of a page may hide behind the floating bar.
  { const w = await window_({ viewport: { width: 320, height: 480 } });
    for (const place of ['#/today', '#/calendar', '#/child', '#/to-do', '#/health', '#/school', '#/sizes', '#/papers']) {
      await w.visit(place);
      const gap = await w.page.evaluate(() => { scrollTo(0, 1e6); const last = [...document.querySelectorAll('main li')].at(-1).getBoundingClientRect(); return document.querySelector('.dock').getBoundingClientRect().top - last.bottom; });
      ok(gap >= 0, `${place}: the bar covers ${-gap}px`);
    }
    await w.context.close(); }

  const text = (w, s) => w.page.locator(s).first().innerText();
  // Yes.
  { const w = await window_();
    await w.visit('#/today');
    same(await text(w, 'h1'), 'Mia is at Sam’s'); same(await w.page.title(), 'Today – Family');
    ok((await text(w, '.over')).includes('She goes to Jo on Monday'));
    await w.page.click('nav >> text=Calendar'); await title(w, 'Calendar'); same(await w.page.evaluate(() => document.activeElement.tagName), 'H1', 'a new page takes the focus'); await w.page.click('text=Jo asks to have Mia that night'); await title(w, 'Request');
    same(await text(w, 'h1'), 'Jo asks to have Mia on Sunday night');
    ok((await text(w, '.text')).includes('She would go one night earlier.'));
    await w.page.click('text=Yes, that works'); await title(w, 'Agreed');
    same(await text(w, '.over p'), 'Mia is at Jo’s on Sunday night'); await w.page.click('text=Good'); await title(w, 'Calendar');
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
    same(await text(w, 'h1'), 'Did your yes arrive?'); await w.page.click('text=Look again'); await title(w, 'Agreed'); await w.page.click('text=Good'); await title(w, 'Calendar'); ok((await text(w, '.keys')).includes('13 nights'));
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
    await w.page.click('nav >> text=Requests'); await title(w, 'Requests'); await w.page.click('text=Jo asks for Sunday night'); await w.page.waitForSelector('aside >> text=Yes, that works'); await w.page.focus('aside >> text=Yes, that works'); await w.page.keyboard.press('Enter');
    await title(w, 'Agreed'); await w.page.click('text=Good'); await title(w, 'Calendar'); same(await w.page.locator('nav >> text=Requests').count(), 0);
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
    await w.page.click('[aria-label="Add something"]'); await title(w, 'Add an event'); await w.page.click('text=To do'); same(await text(w, '.message'), 'Adding to dos comes next');
    await w.visit('?family=one#/today'); same(await text(w, 'h1'), 'Only Jo is out');
    await w.visit('?family=one#/calendar'); same(await w.page.locator('.night.second').count(), 0);
    for (const odd of ['#/nowhere', '#/calendar/2026-02-31', '#/calendar/1999-01-01', '#/calendar/%3Cimg%3E']) { await w.visit(odd); ok(await w.page.locator('h1').count() === 1, odd); }
    same(w.problems, []); await w.context.close(); }

  // An event: what is missing is asked for, and what was written is text and nothing else.
  { const w = await window_(); await w.visit('#/add/2027-01-15'); const press = (n) => w.page.locator('.chip').nth(n).click();
    await w.page.click('text=Add it'); same(await text(w, '.message'), 'Write what Mia has first'); await w.page.waitForFunction(() => document.activeElement.tagName === 'INPUT');
    await w.page.fill('.writing input', ' <b>chess</b>  club '); await press(2); await w.page.fill('.field', '15:30'); await press(3); same(await w.page.locator('.people [aria-pressed="true"]').innerText(), 'Sam');
    await w.page.click('.people >> text=Grandma'); await w.page.click('text=Again'); ok((await text(w, '.sentence')).includes('Grandma'));
    await press(1); await w.page.click('[aria-label^="Wednesday, January 20"]'); await w.page.click('text=Add it'); await title(w, 'Calendar');
    ok((await text(w, 'main')).includes('<b>chess</b> club') && (await text(w, 'main')).includes('With Grandma') && (await text(w, 'main')).includes('3:30'));
    same(await w.page.locator('main b').count(), 0, 'no markup from a person'); await w.page.click('[aria-label^="Wednesday, January 27"]'); ok((await text(w, 'main')).includes('chess'), 'again next week');
    await w.page.click('[aria-label^="Wednesday, January 13"]'); ok(!(await text(w, 'main')).includes('chess'), 'not before');
    await w.visit('#/add'); await press(1); await w.page.click('[aria-label^="Friday, December 25"]', { force: true }); ok((await text(w, '.sentence')).includes('today'), 'the past stays closed');
    await press(3); await w.page.click('.people >> text=Sam'); ok((await text(w, '.sentence')).endsWith('alone')); same(w.problems, []); await w.context.close(); }
  // Asking for nights: only nights at the other home, one run of them, and nothing changes by asking.
  { const w = await window_(); await w.visit('#/ask'); const ask = w.page.getByRole('button', { name: 'Ask Jo' }); const night = (d) => w.page.click(`[aria-label^="${d},"]`, { force: true });
    ok(await ask.isDisabled()); await night('Sunday, December 27'); await night('Monday, December 7'); ok(await ask.isDisabled(), 'your own and past nights stay closed');
    await night('Tuesday, December 29'); await night('Wednesday, December 30'); ok((await text(w, '.outcome')).includes('on December 29 and 30')); await night('Friday, January 1'); ok((await text(w, '.outcome')).includes('on January 1.'), 'a gap starts again');
    await night('Friday, January 1'); ok(await ask.isDisabled()); await night('Tuesday, December 29'); await night('Monday, December 28'); await ask.click(); await title(w, 'Requests');
    ok((await text(w, 'main')).includes('Waiting for Jo') && (await text(w, 'main')).includes('You asked for December 28 and 29')); await w.page.click('[aria-label="Back"]'); await title(w, 'Calendar'); ok((await text(w, '.keys')).includes('14 nights'), 'asking changes nothing');
    await w.page.click('[aria-label^="Monday, December 28"]'); await w.page.click('text=You asked to have Mia that night'); await title(w, 'Ask for nights'); await w.page.click('text=Take it back'); await title(w, 'Requests'); ok(!(await text(w, 'main')).includes('Waiting for Jo'));
    await w.page.click('text=Jo said yes'); await title(w, 'Calendar'); same(await w.page.locator('.night.ringed').getAttribute('aria-label'), 'Saturday, November 21, at Sam’s, 1 event', 'the record and the calendar agree'); same(w.problems, []); await w.context.close(); }
  // The first steps, with another name and painted nights. Then the tips.
  { const w = await window_(); await w.visit('#/sign-in'); await w.page.click('text=Sign in with GoreeCloud'); await title(w, 'Setup'); await w.page.click('text=Go on');
    const names = w.page.locator('.names input'); await names.nth(0).fill(' '); await w.page.click('text=Go on'); same(await text(w, '.message'), 'A name is missing'); await names.nth(0).fill('sam'); await w.page.click('text=Go on'); same(await text(w, '.message'), 'Two people have the same name');
    await names.nth(0).fill('Leo'); await names.nth(2).fill('Ada'); await w.page.click('text=Go on'); await w.page.click('text=Paint my own'); await w.page.click('.two-weeks button >> nth=6'); ok((await text(w, '.keys')).includes('6 nights') && (await text(w, '.keys')).includes('8 nights'));
    await w.page.click('text=Go on'); await w.page.waitForSelector('text=Send it to Ada'); same(await text(w, 'h1'), 'Now Ada says yes'); await w.page.click('text=Send it to Ada'); await title(w, 'Today'); same(await text(w, 'h1'), 'Leo is at Sam’s'); ok((await text(w, '.over')).includes('Leo goes to Ada on Sunday'), 'nobody is called she by guessing');
    for (let i = 1; i < 5; i += 1) { ok((await text(w, '.tip')).includes(`${i} of 4`));
      const place = await w.page.evaluate(() => { const b = document.querySelector('.tip').getBoundingClientRect(); return [b.left >= 0, b.right <= innerWidth, b.top >= 0, b.bottom <= innerHeight]; }); same(place, [true, true, true, true], `tip ${i} is in view`);
      await w.page.click('.tip .next'); if (i < 4) await title(w, ['Calendar', 'Leo', 'To do'][i - 1]); }
    same(await w.page.locator('.tip').count(), 0); ok((await text(w, 'main')).includes('Ada, by Wednesday'));
    for (const [link, page] of [['Today', 'Today'], ['Calendar', 'Calendar'], ['Leo', 'Leo']]) { await w.page.click(`nav >> text=${link}`); await title(w, page); ok(!/\b(Mia|Jo)\b/.test(await text(w, 'body')), `${page} uses the names from the setup`); }
    await w.page.click('text=Emergency card'); await title(w, 'Emergency card'); ok((await text(w, 'main')).includes('Leo’s EpiPen')); same(w.problems, []); await w.context.close(); }
  // One home needs two steps. Settings opens single pages again, and tips can be ended at once.
  { const w = await window_(); await w.visit('#/setup/1'); await w.page.click('text=In one home'); same(await w.page.locator('.steps').getAttribute('aria-label'), 'Step 1 of 2'); await w.page.click('text=Go on'); await w.page.click('text=Start'); await title(w, 'Today'); same(await text(w, 'h1'), 'Only Jo is out');
    await w.page.click('text=No more tips'); same(await w.page.locator('.tip').count(), 0); await w.page.click('[aria-label="Settings and profile"]'); await title(w, 'Settings'); same(await w.page.locator('text=How the nights go').count(), 0);
    await w.page.click('text=Support'); await title(w, 'Support'); await w.page.click('text=Show the tips again'); await title(w, 'Today'); same(await w.page.locator('.tip').count(), 1);
    await w.visit('#/settings'); await w.page.fill('input', 'dark'); same(await w.page.locator('.facts li').count(), 1); await w.page.fill('input', 'zzz'); same(await text(w, '.none'), 'Nothing found'); await w.page.fill('input', '');
    await w.page.click('text=People and homes'); await title(w, 'Setup'); await w.page.fill('.names input >> nth=0', 'Nobody'); await w.page.click('text=Back'); await title(w, 'Settings'); await w.page.click('text=People and homes'); await title(w, 'Setup'); same(await w.page.locator('.names input').first().inputValue(), 'Mia', 'what was not saved is gone'); await w.page.click('text=Back'); await title(w, 'Settings');
    await w.page.click('text=How the nights go'); await title(w, 'Setup'); same(await w.page.locator('.steps').count(), 0, 'a page from Settings has no steps'); await w.page.click('text=Every other weekend'); await w.page.click('text=Go on'); await w.page.click('text=Send it to Jo'); await title(w, 'Settings'); ok((await text(w, 'main')).includes('Every other weekend')); same(w.problems, []); await w.context.close(); }
  // What a browser or this version cannot do is never shown as if it worked.
  { const w = await window_(); await w.visit('#/privacy'); ok((await text(w, 'main')).includes('A browser can’t block screenshots')); await w.page.click('text=Blocked', { force: true }); same(await w.page.locator('[role=radio][aria-checked="true"]').innerText().then((t) => t.split('\n')[0]), 'Always allowed');
    await w.visit('#/ai'); await w.page.click('[role=switch]'); same(await w.page.locator('[role=switch]').getAttribute('aria-checked'), 'false'); same(await w.page.locator('main input').count(), 0, 'no place for a secret yet');
    await w.visit('#/emergency'); same(await w.page.locator('a[href^="tel:"]').count(), 0); await w.page.click('text=Call 911'); same(await text(w, '.message'), 'This family is made up, so nobody is called'); same(w.problems, []); await w.context.close(); }
  // GoreeCloud Labs: nothing to try today. With examples, each has its own switch, and a dot says that there is something new.
  for (const viewport of [{ width: 390, height: 844 }, { width: 1280, height: 800 }]) { const w = await window_({ viewport }); await w.visit('#/settings'); same(await w.page.locator('.new').count(), 0, 'no dot without anything new');
    await w.page.click('text=GoreeCloud Labs'); await title(w, 'GoreeCloud Labs'); ok((await text(w, 'main')).includes('Nothing to try right now')); const tell = w.page.getByRole('switch'); same([await tell.count(), await tell.getAttribute('aria-checked')], [1, 'true']); await tell.click(); same(await tell.getAttribute('aria-checked'), 'false');
    await w.visit('?labs=ideas#/today'); same(await w.page.getByRole('link', { name: 'Settings and profile, something new' }).count(), 1); await w.visit('?labs=ideas#/settings'); same(await w.page.getByRole('link', { name: /^GoreeCloud Labs\s*, something new$/ }).count(), 1);
    await w.page.click('text=GoreeCloud Labs'); await title(w, 'GoreeCloud Labs'); const on = () => w.page.locator('[role=switch][aria-checked="true"]').count(); const off = w.page.getByRole('button', { name: 'Turn all of them off' }); same(await on(), 0, 'every idea starts off'); ok(await off.isDisabled());
    await w.page.getByRole('switch', { name: 'Times for the change' }).click(); same(await on(), 1, 'each one by itself'); ok((await text(w, '.message')).includes('only an example')); await w.page.getByRole('switch', { name: 'A page for the fridge' }).click(); same(await on(), 2); await off.click(); same(await on(), 0, 'all of them in one step');
    await w.page.getByRole('link', { name: 'Tell us about Times for the change' }).click(); await title(w, 'Support'); if (viewport.width < 1100) { await w.page.click('[aria-label="Back"]'); await title(w, 'Settings'); } same(await w.page.locator('.new').count(), 0, 'seen once, the dot goes');
    same(w.problems, []); await w.context.close(); }
  // Each parent may have a request open. A yes ends the other one only when it is for the same night, and says so.
  { const w = await window_(); await w.visit('?asked=yes#/request'); await w.page.click('text=Yes, that works'); await title(w, 'Agreed'); ok(!(await text(w, 'body')).includes('ended')); await w.page.click('text=Good'); await title(w, 'Calendar'); await w.visit('?asked=yes#/requests'); ok((await text(w, 'main')).includes('Waiting for you') && (await text(w, 'main')).includes('Waiting for Jo'));
    await w.visit('?asked=same#/request'); await w.page.click('.choices >> text=No'); await title(w, 'Calendar'); await w.page.click('text=You asked to have Mia that night'); await title(w, 'Ask for nights');
    await w.visit('?asked=same#/requests'); await w.page.click('text=Jo asks for Sunday night'); await title(w, 'Request'); await w.page.click('text=Yes, that works'); await title(w, 'Agreed'); same(await text(w, '.message'), 'Your request for December 27 and 28 ended, because Mia’s nights changed');
    await w.page.click('text=Good'); await title(w, 'Calendar'); same(await w.page.locator('text=You asked').count(), 0); await w.page.evaluate(() => { location.hash = '#/requests'; }); await title(w, 'Requests'); ok((await text(w, 'main')).includes('Your request ended') && (await text(w, 'main')).includes('December 27 and 28, after your yes to Jo')); ok(!(await text(w, 'main')).includes('Waiting for')); same(w.problems, []); await w.context.close(); }
  // Without a connection: what is here stays, a new event waits, and nothing is agreed.
  { const w = await window_(); await w.visit('#/today'); await w.context.setOffline(true); await w.page.waitForSelector('.offline'); ok((await text(w, '.offline')).includes('No connection'));
    await w.page.click('[aria-label="Add something"]'); await w.page.locator('.chip').first().click(); await w.page.fill('.writing input', 'dentist'); await w.page.locator('.chip').nth(2).click(); await w.page.fill('.field', '15:30'); await w.page.click('text=Add it'); await title(w, 'Calendar'); ok((await text(w, 'main')).includes('You added this, not sent yet'));
    await w.page.click('[aria-label^="Sunday, December 27"]'); await w.page.click('text=Jo asks to have Mia'); await w.page.click('text=Yes, that works'); await w.page.waitForFunction(() => document.querySelector('.message').textContent === 'Answering needs a connection'); same(await w.page.title(), 'Request – Family');
    await w.context.setOffline(false); await w.page.waitForFunction(() => document.querySelector('.message').textContent.startsWith('Connected again')); await w.page.click('[aria-label="Back"]'); await w.page.click('nav >> text=Today'); await title(w, 'Today'); same(await w.page.locator('.offline').count(), 0); ok((await text(w, 'main')).includes('With Sam')); // Chrome asks for the icon of its own tab. In the app that comes from the service worker, which is off here.
    same(w.problems.filter((p) => !/ERR_INTERNET_DISCONNECTED \S+\/favicon\.(svg|ico)$/.test(p)), []); await w.context.close(); }
  // The moving pictures play once, never hold anything up, and are still for whoever asks for that.
  { const running = () => document.getAnimations().filter((a) => a.playState === 'running').map((a) => a.animationName);
    const w = await window_({ colorScheme: 'dark' }); await w.visit('#/today'); await w.page.waitForSelector('.daylight'); same(await text(w, 'h1'), 'Mia is at Sam’s'); ok((await text(w, '.rows')).includes('Dinner'), 'the list is there from the start');
    await until(w.page, () => !document.querySelector('.daylight'), 'evening has come'); same(await w.page.evaluate(running), []); await w.page.click('nav >> text=To do'); await title(w, 'To do'); await w.page.click('nav >> text=Today'); await title(w, 'Today'); same(await w.page.locator('.daylight').count(), 0, 'once for each start');
    await w.visit('#/request'); await w.page.click('text=Yes, that works'); await title(w, 'Agreed'); ok((await w.page.evaluate(running)).includes('walk')); await until(w.page, () => !document.getAnimations().some((a) => a.playState === 'running' && a.animationName), 'the walk ends');
    same(await w.page.evaluate(() => [...document.querySelectorAll('.leaves, .arrives, .walker')].map((e) => [e.getAttribute('class'), getComputedStyle(e).opacity])), [['arrives', '1'], ['arrives', '1'], ['leaves', '1'], ['walker', '0']], 'the light is where the child is'); same(w.problems, []); await w.context.close();
    const still = await window_({ colorScheme: 'dark', reducedMotion: 'reduce' }); await still.visit('#/today'); same(await still.page.evaluate(() => [document.getAnimations().length, getComputedStyle(document.querySelector('.daylight')).display]), [0, 'none']);
    await still.visit('#/request'); await still.page.click('text=Yes, that works'); await title(still, 'Agreed'); same(await still.page.evaluate(() => [document.getAnimations().length, ...['.leaves', '.arrives', '.walker'].map((q) => getComputedStyle(document.querySelector(q)).opacity)]), [0, '1', '1', '0']); await still.context.close(); }

  // Waiting: the houses are dark, a light goes between them, and what is known is real from the start. When the plans come, the light stays where the child is.
  { const w = await window_({ clock: true, reducedMotion: 'no-preference' }); await w.visit('?plans=slow#/today'); same(await w.page.title(), 'Today – Family');
    same(await w.page.locator('main').getAttribute('aria-busy'), 'true'); same(await w.page.locator('.seeker').count(), 1); ok(!/Mia is|Jo|Haircut/.test(await text(w, 'main')), 'nothing is said that is not known'); ok((await text(w, 'main')).includes('Saturday morning')); same(await w.page.locator('.dock a').count(), 5);
    ok((await w.page.evaluate(() => document.getAnimations().map((a) => a.animationName))).includes('go'), 'the light moves');
    await w.page.click('nav >> text=Calendar'); await title(w, 'Calendar'); same(await text(w, 'h1'), 'December'); same(await w.page.locator('.night.unknown').count(), 35); same(await w.page.locator('.night:is(.first, .second), .ringed').count(), 0, 'no night has a home yet'); ok(!(await text(w, '.keys')).includes('night'));
    await w.page.click('[aria-label="Later month"]'); ok((await text(w, 'h1')).startsWith('January')); await w.page.click('nav >> text=Mia'); await title(w, 'Mia'); same(await w.page.locator('.seeker').count(), 1); ok(!(await text(w, 'main')).includes('At Sam'));
    await w.page.click('[aria-label="Add something"]'); await title(w, 'Add an event'); await w.page.locator('.chip').nth(1).click(); same(await w.page.locator('.night:is(.first, .second)').count(), 0); await w.page.click('[aria-label="Close"]'); await title(w, 'Today');
    await w.page.clock.runFor(6_500); await w.page.waitForFunction(() => document.querySelector('h1').textContent === 'Mia is at Sam’s'); same(await w.page.locator('.seeker').count(), 0); same(await w.page.locator('.stage.soon .lamp').count(), 1, 'the light comes on in the right house');
    await w.page.clock.runFor(2_500); await w.page.click('nav >> text=Calendar'); await title(w, 'Calendar'); await w.page.click('nav >> text=Today'); await title(w, 'Today'); same(await w.page.locator('.stage.soon').count(), 0, 'only once');
    // What is here stays while Family looks for news.
    await w.context.setOffline(true); await w.page.waitForSelector('.offline'); await w.context.setOffline(false); await w.page.waitForSelector('.offline', { state: 'detached' }); same([await text(w, 'h1'), await w.page.locator('.seeker').count()], ['Mia is at Sam’s', 0]); same(w.problems.filter((p) => !/ERR_INTERNET_DISCONNECTED \S+\/favicon\.(svg|ico)$/.test(p)), []); await w.context.close(); }
  { const w = await window_({ viewport: { width: 1280, height: 800 } }); await w.visit('#/today'); same(await w.page.locator('.side .dot').count(), 1); await w.visit('?plans=never#/today'); same([await w.page.locator('nav >> text=Requests').count(), await w.page.locator('.side .dot').count()], [1, 0], 'nobody knows yet whether something is new'); await w.context.close(); }
  // In the evening the day is not played again after a wait, and with less movement the light stands still on the path.
  { const w = await window_({ colorScheme: 'dark', clock: true }); await w.visit('?plans=slow#/today'); await w.page.clock.runFor(6_500); await w.page.waitForSelector('.stage.soon'); same(await w.page.locator('.daylight').count(), 0); await w.context.close();
    const still = await window_({ reducedMotion: 'reduce' }); for (const place of ['?plans=never#/today', '?plans=never#/calendar']) { await still.visit(place); same(await still.page.evaluate(() => document.getAnimations().length), 0, `${place} stands still`); }
    await still.visit('?plans=never&again#/today'); same(await still.page.evaluate(() => [getComputedStyle(document.querySelector('.seeker')).opacity, ...[...document.querySelectorAll('.looks')].map((e) => getComputedStyle(e).opacity)]), ['1', '0', '0', '0', '0']); await still.context.close(); }
  // No answer: after a long wait the page says what was checked, asks again by itself, and has a button.
  { const w = await window_({ clock: true }); await w.visit('?plans=never#/today'); await w.page.clock.runFor(14_000); same(await w.page.locator('.seeker').count(), 1, 'still waiting'); await w.page.clock.runFor(2_000); await w.page.waitForSelector('text=No answer yet');
    ok((await text(w, 'main')).includes('Your connection works. The server that holds your family’s plans does not answer.')); ok(/9:12, just now/.test(await text(w, 'main'))); ok(/By itself in (19|20) seconds/.test(await text(w, 'main'))); same(await w.page.locator('.dock').count(), 0);
    const button = w.page.getByRole('button', { name: 'Try now' }); await button.click(); ok(await button.isDisabled(), 'one try at a time'); ok((await text(w, 'main')).includes('Right now')); await w.page.clock.runFor(16_000); await w.page.waitForFunction(() => /By itself in (39|40) seconds/.test(document.querySelector('main').innerText)); ok(await button.isEnabled());
    await w.page.click('[aria-label="Settings and profile"]'); await title(w, 'Settings'); await w.page.click('[aria-label="Back"]'); await title(w, 'Today'); same(await text(w, 'h1'), 'No answer yet');
    await w.visit('?plans=gone#/emergency'); same(await text(w, 'h1'), 'Peanut allergy', 'the emergency card never waits'); await w.visit('?plans=never#/emergency'); same(await text(w, 'h1'), 'Peanut allergy');
    await w.visit('?plans=unsure#/today'); await w.page.waitForSelector('text=No answer yet'); ok(!(await text(w, 'main')).includes('connection works'), 'only said when it was checked');
    await w.visit('?plans=back#/calendar'); await w.page.waitForSelector('text=No answer yet'); await w.page.clock.runFor(20_500); await w.page.waitForSelector('.night.first'); same(await text(w, 'h1'), 'December', 'it came back by itself');
    await w.visit('?plans=gone&off#/today'); await w.page.waitForSelector('text=No answer yet'); await w.context.setOffline(true); await w.page.waitForSelector('.offline'); ok((await text(w, '.offline')).includes('No connection'), 'a lost connection is another page'); await w.context.close(); }

  // Selected words and their menu.
  const select = (w, q, words) => w.page.evaluate(([where, t]) => { for (const e of document.querySelectorAll(where)) { const walk = document.createTreeWalker(e, 4); while (walk.nextNode()) { const i = walk.currentNode.data.indexOf(t); if (i < 0) continue; const r = document.createRange(); r.setStart(walk.currentNode, i); r.setEnd(walk.currentNode, i + t.length); getSelection().removeAllRanges(); getSelection().addRange(r); const b = r.getBoundingClientRect(); return [b.left + b.width / 2, b.top + b.height / 2]; } } throw new Error(`No ${t}`); }, [q, words]);
  const board = (w) => w.page.evaluate(() => navigator.clipboard.readText());
  const inView = (w) => w.page.evaluate(() => { const b = document.querySelector('.selection').getBoundingClientRect(); return b.left >= 0 && b.right <= innerWidth && b.top >= 0 && b.bottom <= innerHeight; });
  const MAY = ['clipboard-read', 'clipboard-write'];
  // With a finger.
  { const w = await window_({ hasTouch: true, permissions: MAY }); const bar = w.page.getByRole('toolbar', { name: 'Selected words' }); await w.visit('#/health'); await w.page.touchscreen.tap(300, 60); await select(w, '.notice', 'blue bag'); await bar.waitFor(); same(await bar.getByRole('button').allInnerTexts(), ['Copy', 'Copy line', 'Select all'], 'nothing that does not work here'); ok(await inView(w));
    same(await w.page.evaluate(() => getSelection().toString()), 'blue bag', 'the words stay selected'); await bar.getByRole('button', { name: 'Copy', exact: true }).tap(); await w.page.waitForSelector('.message.done'); same([await board(w), await text(w, '.message'), await bar.count()], ['blue bag', 'Copied “blue bag”', 0]);
    await select(w, '.notice', 'blue bag'); await bar.waitFor(); await bar.getByRole('button', { name: 'Copy line' }).tap(); await w.page.waitForFunction(() => document.querySelector('.message').textContent.includes('EpiPen')); same([await board(w), await text(w, '.message')], ['EpiPen in the blue bag, good until June', 'Copied “EpiPen in the blue bag…”']);
    await select(w, '.rows', 'Fever'); await bar.waitFor(); await bar.getByRole('button', { name: 'Copy line' }).tap(); await w.page.waitForFunction(() => document.querySelector('.message').textContent.includes('Nov 3')); same(await board(w), 'Nov 3, Fever, At home for two days, at Jo’s');
    await select(w, '.rows', 'Fever'); await bar.waitFor(); await bar.getByRole('button', { name: 'Select all' }).tap(); await bar.getByRole('button', { name: 'Copy lines' }).waitFor(); await bar.getByRole('button', { name: 'Copy lines' }).tap(); await w.page.waitForFunction(() => document.querySelector('.message').textContent.includes('Health')); const all = (await board(w)).split('\n'); same([all[0], all.at(-1), new Set(all).size], ['Health', 'Aug 14, Broken wrist, Healed on September 20', all.length], 'each line once');
    await select(w, '.rows', 'Fever'); await bar.waitFor(); await w.page.evaluate(() => scrollTo(0, 60)); ok(await inView(w)); await w.page.touchscreen.tap(200, 120); await bar.waitFor({ state: 'detached' });
    // Words that can be changed.
    await w.visit('#/add'); await w.page.locator('.chip').first().tap(); await w.page.keyboard.type('chess club'); const input = w.page.locator('.writing input'); await input.evaluate((e) => e.setSelectionRange(0, 5)); await bar.waitFor(); same(await bar.getByRole('button').allInnerTexts(), ['Copy', 'Cut', 'Paste', 'Select all']); ok(await inView(w));
    await bar.getByRole('button', { name: 'Cut' }).tap(); await w.page.waitForFunction(() => document.querySelector('.message').textContent === 'Cut “chess”'); same([await input.inputValue(), await board(w)], [' club', 'chess']); await w.page.keyboard.press('Control+z'); same(await input.inputValue(), 'chess club', 'undo brings it back');
    await w.page.evaluate(() => navigator.clipboard.writeText('<b>book</b>\n\u202Eclub\u0007 ' + 'x'.repeat(200))); await input.evaluate((e) => e.setSelectionRange(0, 10)); await bar.waitFor(); await bar.getByRole('button', { name: 'Paste' }).tap(); await w.page.waitForFunction(() => document.querySelector('.writing input').value.startsWith('<b>book</b> club x')); same((await input.inputValue()).length, 60, 'never longer than the field allows');
    await w.page.keyboard.press('Control+z'); same(await input.inputValue(), 'chess club'); await input.evaluate((e) => e.setSelectionRange(0, 5)); await bar.waitFor(); await bar.getByRole('button', { name: 'Select all' }).tap(); same(await input.evaluate((e) => [e.selectionStart, e.selectionEnd]), [0, 10]);
    await w.page.touchscreen.tap(200, 500); await w.page.click('text=Add it'); await title(w, 'Calendar'); ok((await text(w, 'main')).includes('Chess club'), 'what the menu did counts'); same(w.problems, []); await w.context.close(); }
  // With a mouse and a keyboard.
  { const w = await window_({ viewport: { width: 1280, height: 800 }, permissions: MAY }); const menu = w.page.getByRole('menu', { name: 'Selected words' }); const taken = () => w.page.evaluate(() => window.taken); await w.visit('#/today'); await w.page.evaluate(() => addEventListener('contextmenu', (e) => { window.taken = e.defaultPrevented; }));
    const at = await select(w, '.rows small', 'Leave at 1:40'); await new Promise((next) => setTimeout(next, 400)); same(await menu.count() + await w.page.getByRole('toolbar').count(), 0, 'selecting alone opens nothing with a mouse'); await w.page.mouse.click(...at, { button: 'right' }); await menu.waitFor(); same(await taken(), true); ok(await inView(w));
    same((await menu.getByRole('menuitem').allInnerTexts()).map((t) => t.replace(/\s+/g, ' ')), ['Copy Ctrl C', 'Copy line', 'Select all Ctrl A']); const on = () => w.page.evaluate(() => document.activeElement.textContent); ok((await on()).startsWith('Copy')); await w.page.keyboard.press('ArrowDown'); same(await on(), 'Copy line'); await w.page.keyboard.press('ArrowUp'); await w.page.keyboard.press('ArrowUp'); ok((await on()).startsWith('Select all')); await w.page.keyboard.press('Home'); await w.page.keyboard.press('ArrowDown'); await w.page.keyboard.press('Enter');
    await w.page.waitForSelector('.message.done'); same(await board(w), '2:00 PM, Haircut, Leave at 1:40', 'the spoken time, once');
    await w.page.mouse.click(...await select(w, '.rows small', 'Leave at 1:40'), { button: 'right' }); await menu.waitFor(); await w.page.keyboard.press('Escape'); same(await menu.count(), 0); same(await w.page.evaluate(() => getSelection().toString()), 'Leave at 1:40');
    await w.page.keyboard.press('Control+c'); same(await board(w), 'Leave at 1:40', 'the keys of the device work'); await w.page.keyboard.down('Shift'); await w.page.mouse.click(...at, { button: 'right' }); await w.page.keyboard.up('Shift'); same([await taken(), await menu.count()], [false, 0], 'Shift opens the menu of the browser');
    await w.page.evaluate(() => getSelection().removeAllRanges()); await w.page.mouse.click(700, 700, { button: 'right' }); same([await taken(), await menu.count()], [false, 0], 'without selected words, the browser has its own');
    await w.visit('#/settings'); await w.page.evaluate(() => navigator.clipboard.writeText('labs')); const box = w.page.locator('input').first(); await box.click({ button: 'right' }); await menu.waitFor(); same(await menu.getByRole('menuitem').count(), 1, 'an empty field only takes'); await w.page.keyboard.press('Enter'); await w.page.waitForFunction(() => document.querySelector('input').value === 'labs'); same(await w.page.evaluate(() => document.activeElement.tagName), 'INPUT'); same(await w.page.locator('.menu li').count(), 1);
    await box.press('Control+a'); await box.press('ContextMenu'); await menu.waitFor(); same(await menu.getByRole('menuitem').count(), 4); await w.page.keyboard.press('Control+x'); await w.page.waitForFunction(() => document.querySelector('input').value === ''); same(await board(w), 'labs');
    await w.visit('#/add'); await w.page.locator('.chip').nth(2).click(); await w.page.locator('.field').click({ button: 'right' }); same(await menu.count(), 0, 'a time keeps the menu of the device'); same(w.problems, []); await w.context.close(); }
  // When the browser refuses, Family says so and changes nothing. The clipboard is read only for “Paste”.
  { const w = await window_({ hasTouch: true }); await w.context.addInitScript(() => { window.reads = 0; Object.defineProperty(navigator, 'clipboard', { value: { readText: () => { window.reads += 1; return Promise.reject(new Error('no')); }, writeText: () => Promise.reject(new Error('no')) } }); document.execCommand = ((real) => (name, ...rest) => name !== 'copy' && real.call(document, name, ...rest))(document.execCommand); });
    await w.visit('#/add'); await w.page.locator('.chip').first().tap(); await w.page.keyboard.type('chess'); const bar = w.page.getByRole('toolbar'); const input = w.page.locator('.writing input'); const pick = async () => { await input.evaluate((e) => e.setSelectionRange(0, 0)); await bar.waitFor({ state: 'detached' }); await input.evaluate((e) => e.select()); await bar.waitFor(); }; await pick();
    await bar.getByRole('button', { name: 'Cut' }).tap(); await w.page.waitForFunction(() => document.querySelector('.message').textContent.includes('does not let Family copy')); same(await input.inputValue(), 'chess', 'nothing is lost'); same(await w.page.evaluate(() => window.reads), 0); await pick(); await bar.getByRole('button', { name: 'Paste' }).tap(); await w.page.waitForFunction(() => document.querySelector('.message').textContent.includes('pastes only with')); same([await input.inputValue(), await w.page.evaluate(() => window.reads)], ['chess', 1]); await w.context.close(); }

  // The public demo: a build of its own, with nothing that leads anywhere, and nothing left behind.
  { same(await demoProblems(demoFolder), []); ok((await demoProblems(folder)).length > 2, 'the check finds what the app has and a demo must not have');
    const w = await window_({ base: DEMO, serviceWorkers: 'allow' }); await w.visit(''); same([await w.page.title(), await text(w, 'h1'), await w.page.locator('.strip-top').count()], ['Try Family', 'Try Family', 0]); await w.page.click('text=Look around'); await w.page.waitForFunction(() => document.title === 'Today – Family demo');
    await w.page.click('[aria-label="Add something"]'); await w.page.locator('.chip').first().click(); await w.page.fill('.writing input', 'chess'); await w.page.click('text=Add it'); await w.page.waitForFunction(() => document.querySelector('main').innerText.includes('Chess')); await w.page.click('[aria-label^="Sunday, December 27"]'); await w.page.click('text=Jo asks to have Mia'); await w.page.click('text=Yes, that works'); await w.page.click('text=Good'); await w.page.waitForFunction(() => document.querySelector('.keys')?.innerText.includes('13 nights'));
    await w.page.click('text=Start over'); await w.page.waitForFunction(() => document.querySelector('h1').textContent === 'Try Family'); await w.page.click('text=Look around'); await w.page.click('nav >> text=Calendar'); await w.page.waitForFunction(() => document.querySelector('.keys')?.innerText.includes('14 nights')); ok(!(await text(w, 'main')).includes('Chess'), 'everything is as it was');
    await w.visit('?family=one&today=free&plans=gone#/today'); same(await text(w, 'h1'), 'Mia is at Sam’s', 'special addresses do nothing here'); await w.visit('#/sign-in'); ok(!/sign in|password/i.test(await text(w, 'body')));
    same(await w.page.evaluate(async () => [localStorage.length, sessionStorage.length, document.cookie, (await caches.keys()).length, (await navigator.serviceWorker.getRegistrations()).length, (await indexedDB.databases()).length, document.querySelectorAll('input[type=password], link[rel=manifest], iframe, form[action]').length, [...document.querySelectorAll('a')].filter((a) => a.origin !== location.origin).length]), [0, 0, '', 0, 0, 0, 0, 0]);
    same(await w.page.evaluate(() => fetch('./index.html').then(() => 'open', () => 'closed')), 'closed', 'the page itself forbids every request'); same(w.problems.filter((p) => !/Content Security Policy|Failed to fetch/.test(p)), []);
    // Another visitor never sees what the first one did.
    const other = await window_({ base: DEMO }); await other.visit('#/calendar'); ok(!(await text(other, 'main')).includes('Chess')); await other.context.close(); await w.context.close(); }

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
