import assert from 'node:assert/strict';
import { test } from 'node:test';
import { clean, join, short } from '../src/clipboard.ts';
import { acted, BUILT_IN, failed, HERE, pauseAfter, since, trying, until, WAITING, within, type Silent } from '../src/waiting.ts';

test('what is here stays when a later try fails', () => {
  assert.equal(failed(HERE, 1, true), HERE);
  assert.equal(trying(HERE), HERE);
  assert.equal(trying(WAITING), WAITING);
});
test('each pause is twice as long, up to five minutes', () => {
  assert.deepEqual([1, 2, 3, 4, 5, 9].map(pauseAfter), [20_000, 40_000, 80_000, 160_000, 300_000, 300_000]);
  const first = failed(WAITING, 1_000, true) as Silent;
  assert.deepEqual(first, { is: 'silent', works: true, last: 1_000, next: 21_000, tries: 1, trying: false });
  const second = failed(trying(first), 30_000, false) as Silent;
  assert.deepEqual([second.tries, second.next, second.works, second.trying], [2, 70_000, false, false]);
});
test('the times are said in words', () => {
  assert.deepEqual([0, 59_999, 60_000, 150_000].map((t) => since(0, t)), ['just now', 'just now', '1 minute ago', '2 minutes ago']);
  const now = failed(WAITING, 0, true) as Silent;
  assert.deepEqual([0, 19_000, 19_500, 20_000, 99_000].map((t) => until(now, t)), ['By itself in 20 seconds', 'By itself in 1 second', 'By itself in 1 second', 'Right now', 'Right now']);
  assert.equal(until(trying(now) as Silent, 0), 'Right now');
  assert.equal(until({ ...now, next: 60_000 }, 0), 'By itself in 1 minute');
  assert.equal(until({ ...now, next: 300_000 }, 100_000), 'By itself in 4 minutes');
});
test('waiting has an end', async () => {
  assert.equal(await within(Promise.resolve(7), 50), 7);
  await assert.rejects(within(Promise.reject(new Error('gone')), 50), /gone/);
  await assert.rejects(within(new Promise(() => undefined), 5), /Too slow/);
});
test('only a known word in the address changes where the plans come from', async () => {
  for (const name of [null, '', 'yes', 'constructor', '__proto__']) assert.equal(acted(name), BUILT_IN);
  await assert.rejects(acted('gone').load());
  const back = acted('back');
  await assert.rejects(back.load());
  await back.load();
  assert.equal(await acted('unsure').reach(), false);
});
test('pasted text is one line, without control characters, and fits', () => {
  assert.equal(clean('a\r\nb\tc', 99), 'a b c');
  assert.equal(clean('\u202Eabc\u0000\u0007\u2066d\u200F', 99), 'abcd');
  assert.equal(clean('<script>1</script>', 99), '<script>1</script>', 'it is text and stays text');
  assert.equal(clean('abcdef', 3), 'abc');
  assert.equal(clean('ab👍', 3), 'ab', 'no half characters');
  assert.equal(clean('abc', 0), '');
  assert.equal(clean('abc', -4), '');
});
test('a message repeats only the beginning', () => {
  assert.equal(short(' blue\n bag '), '“blue bag”');
  assert.equal(short('a'.repeat(24)), `“${'a'.repeat(24)}”`);
  assert.equal(short('a'.repeat(25)), `“${'a'.repeat(24)}…”`);
});
test('a copied line has one comma between its parts', () => {
  assert.equal(join(['2:00 PM', ' Haircut ', '', 'Leave at 1:40']), '2:00 PM, Haircut, Leave at 1:40');
  assert.equal(join(['Labs', ', something new']), 'Labs, something new');
  assert.equal(join([', ', 'a', ',']), 'a');
});
