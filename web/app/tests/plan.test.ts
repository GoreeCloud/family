import assert from 'node:assert/strict';
import { test } from 'node:test';
import { DemoAnswers, entriesOn, ONE_HOME, PLAN, REQUEST, TODAY, TWO_HOMES } from '../src/demo.ts';
import { answer, day, effect, homeOn, iso, monthCells, monthOf, nextMove, nights, shiftMonth, weekday, withException } from '../src/plan.ts';
import { clock, leftToday, list, nearDay } from '../src/words.ts';

test('days are exact and refuse what is not a day', () => {
  for (const d of ['2026-02-28', '2028-02-29', '2026-12-31', '1970-01-01']) assert.equal(iso(day(d)), d);
  for (const d of ['2026-02-29', '2026-13-01', '2026-1-1', '', 'today', '2026-12-26T00:00']) assert.throws(() => day(d), RangeError);
  assert.equal(weekday(day('2026-12-26')), 6);
});
test('the cycle repeats from its anchor and says nothing before it', () => {
  assert.equal(homeOn(PLAN, PLAN.anchor), 'A');
  assert.equal(homeOn(PLAN, PLAN.anchor + 6), 'A');
  assert.equal(homeOn(PLAN, PLAN.anchor + 7), 'B');
  assert.equal(homeOn(PLAN, PLAN.anchor + 14), 'A');
  for (const early of [1, 7, 14, 28]) assert.throws(() => homeOn(PLAN, PLAN.anchor - early), RangeError);
  assert.throws(() => homeOn(PLAN, PLAN.anchor + 0.5), RangeError);
});
test('December is as in the approved drawing', () => {
  const cells = monthCells(PLAN, monthOf(TODAY));
  assert.equal(cells.length, 35);
  assert.equal(iso(cells[0]!.day), '2026-11-29');
  assert.equal(nights(cells, 'A'), 14);
  assert.equal(nights(cells, 'B'), 17);
  const sam = cells.filter((c) => c.inside && c.home === 'A').map((c) => c.number);
  assert.deepEqual(sam, [7, 8, 9, 10, 11, 12, 13, 21, 22, 23, 24, 25, 26, 27]);
  assert.equal(iso(nextMove(PLAN, TODAY)!), '2026-12-28');
});
test('every month is made of whole weeks', () => {
  for (let i = 1; i < 23; i += 1) {
    const m = shiftMonth({ year: 2026, month: 1 }, i);
    const cells = monthCells(PLAN, m);
    assert.equal(cells.length % 7, 0);
    assert.equal(weekday(cells[0]!.day), 0);
    assert.equal(nights(cells, 'A') + nights(cells, 'B'), cells.filter((c) => c.inside).length);
  }
});
test('a request changes nothing until the other home accepts it', () => {
  const now = { plan: PLAN, request: REQUEST };
  assert.equal(homeOn(now.plan, REQUEST.first), 'A');
  assert.equal(answer(now, 'accept', 'B', TODAY), null, 'nobody accepts their own request');
  assert.equal(answer(now, 'accept', 'A', REQUEST.first), null, 'too late on the day itself');
  assert.equal(answer({ ...now, plan: { ...PLAN, revision: 2 } }, 'accept', 'A', TODAY), null, 'the plan has changed since');
  const yes = answer(now, 'accept', 'A', TODAY)!;
  assert.equal(homeOn(yes.plan, REQUEST.first), 'B');
  assert.equal(homeOn(yes.plan, REQUEST.first - 1), 'A');
  assert.equal(yes.plan.revision, 2);
  assert.equal(answer(yes, 'accept', 'A', TODAY), null, 'an answer counts once');
  const no = answer(now, 'decline', 'A', TODAY)!;
  assert.equal(no.plan, PLAN);
  assert.equal(no.request.state, 'declined');
  assert.equal(PLAN.exceptions.length, 0, 'the plan itself is never changed in place');
});
test('agreed exceptions never overlap', () => {
  const plan = { ...withException(PLAN, REQUEST), revision: 1 };
  assert.equal(answer({ plan, request: REQUEST }, 'accept', 'A', TODAY), null);
});
test('the effect is said in plain words', () => {
  assert.equal(effect(PLAN, REQUEST), 'She would go one night earlier.');
  assert.equal(effect(PLAN, { first: day('2027-01-04'), last: day('2027-01-05'), slot: 'B' }), 'She would stay 2 nights longer.');
  assert.equal(effect(PLAN, { first: day('2026-12-23'), last: day('2026-12-23'), slot: 'B' }), 'She would be there for one night.');
});
test('a lost answer counts once and is never sent again', async () => {
  const answers = new DemoAnswers('A', true);
  assert.equal(await answers.answer('accept'), 'unsure');
  assert.equal(answers.current().plan.revision, 2, 'it did count');
  assert.equal(await answers.look(), 'done');
  assert.equal(answers.current().plan.revision, 2, 'looking changes nothing');
  assert.equal(await answers.answer('accept'), 'refused');
});
test('made-up entries are in order and swimming is on Saturdays', () => {
  assert.deepEqual(entriesOn(TWO_HOMES, TODAY).map((e) => e.time), ['09:00', '14:00', '18:00', '19:00', '20:30']);
  assert.equal(entriesOn(ONE_HOME, TODAY + 1).length, 1);
  assert.equal(entriesOn(TWO_HOMES, TODAY + 3).length, 0);
});
test('words', () => {
  assert.deepEqual(clock('00:05'), { shown: '12:05', spoken: '12:05 AM' });
  assert.deepEqual(clock('12:00'), { shown: '12:00', spoken: '12:00 PM' });
  assert.deepEqual(clock('19:15'), { shown: '7:15', spoken: '7:15 PM' });
  assert.equal(list(['Mia', 'Sam', 'Jo']), 'Mia, Sam and Jo');
  assert.equal(leftToday(1), 'One thing left for you today');
  assert.equal(leftToday(12), '12 things left for you today');
  assert.equal(nearDay(TODAY + 2, TODAY), 'Monday');
  assert.equal(nearDay(TODAY + 9, TODAY), 'Jan 4');
});
