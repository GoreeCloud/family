import assert from 'node:assert/strict';
import { test } from 'node:test';
import { called, DemoAnswers, DRAFT, entriesOn, familyFrom, her, ONE_HOME, PLAN, planFrom, she, REQUEST, TODAY, TWO_HOMES } from '../src/demo.ts';
import { allOff, EXAMPLES, hasNew, IDEAS, look, startLabs, turn } from '../src/ideas.ts';
import { answer, canAsk, cycleOf, day, effect, endsWith, homeOn, iso, monthCells, monthOf, nextMove, nights, PATTERNS, pick, shiftMonth, weekday, withException } from '../src/plan.ts';
import { clock, leftToday, list, nearDay, nightsText } from '../src/words.ts';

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
  assert.equal(answer({ ...now, plan: { ...PLAN, revision: 3 } }, 'accept', 'A', TODAY), null, 'the plan has changed since');
  const yes = answer(now, 'accept', 'A', TODAY)!;
  assert.equal(homeOn(yes.plan, REQUEST.first), 'B');
  assert.equal(homeOn(yes.plan, REQUEST.first - 1), 'A');
  assert.equal(yes.plan.revision, 3);
  assert.equal(answer(yes, 'accept', 'A', TODAY), null, 'an answer counts once');
  const no = answer(now, 'decline', 'A', TODAY)!;
  assert.equal(no.plan, PLAN);
  assert.equal(no.request.state, 'declined');
  assert.equal(PLAN.exceptions.length, 1, 'the plan itself is never changed in place');
});
test('agreed exceptions never overlap', () => {
  const plan = { ...withException(PLAN, REQUEST), revision: 2 };
  assert.equal(answer({ plan, request: REQUEST }, 'accept', 'A', TODAY), null);
});
test('a yes ends another request only when both are for the same night', () => {
  const agreed = { first: 10, last: 12, slot: 'B' } as const;
  for (const [first, last, ends] of [[7, 9, false], [7, 10, true], [11, 11, true], [5, 20, true], [12, 14, true], [13, 14, false]] as const) assert.equal(endsWith({ first, last, slot: 'A' }, agreed), ends, `${first} to ${last}`);
});
test('an idea in Labs is off until it is turned on, by itself', () => {
  assert.deepEqual(IDEAS, [], 'nothing to try in this version');
  assert.equal(hasNew(startLabs(IDEAS)), false);
  const start = startLabs(EXAMPLES);
  assert.equal(start.on.size, 0);
  const one = turn(start, 'times');
  assert.deepEqual([...one.on], ['times']);
  assert.equal(start.on.size, 0, 'never changed in place');
  assert.equal(turn(start, 'unknown'), start);
  assert.equal(turn(one, 'times').on.size, 0);
  assert.equal(allOff(turn(one, 'fridge')).on.size, 0);
  assert.deepEqual([hasNew(start), hasNew(look(start)), hasNew({ ...start, tell: false })], [true, false, false]);
  for (const i of EXAMPLES) assert.ok(i.name && i.does && i.risk && i.sends, 'each says what it does, what may go wrong and what it sends');
});
test('the effect is said in plain words', () => {
  assert.equal(effect(PLAN, REQUEST), 'She would go one night earlier.');
  assert.equal(effect(PLAN, { first: day('2027-01-04'), last: day('2027-01-05'), slot: 'B' }), 'She would stay 2 nights longer.');
  assert.equal(effect(PLAN, { first: day('2026-12-23'), last: day('2026-12-23'), slot: 'B' }), 'She would be there for one night.');
});
test('a lost answer counts once and is never sent again', async () => {
  const answers = new DemoAnswers('A', true);
  assert.equal(await answers.answer('accept'), 'unsure');
  assert.equal(answers.current().plan.revision, 3, 'it did count');
  assert.equal(await answers.look(), 'done');
  assert.equal(answers.current().plan.revision, 3, 'looking changes nothing');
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
test('nights are picked as one run', () => {
  let run = pick(null, 10);
  assert.deepEqual(run, { first: 10, last: 10 });
  run = pick(run, 11); run = pick(run, 9);
  assert.deepEqual(run, { first: 9, last: 11 });
  assert.deepEqual(pick(run, 9), { first: 10, last: 11 });
  assert.deepEqual(pick(run, 11), { first: 9, last: 10 });
  assert.deepEqual(pick(run, 10), { first: 10, last: 10 }, 'a night in the middle starts again');
  assert.deepEqual(pick(run, 20), { first: 20, last: 20 });
  assert.equal(pick({ first: 5, last: 5 }, 5), null);
});
test('only coming nights at the other home can be asked for', () => {
  assert.equal(canAsk(PLAN, 'A', TODAY, TODAY), false);
  assert.equal(canAsk(PLAN, 'A', TODAY + 1, TODAY), false, 'already yours');
  assert.equal(canAsk(PLAN, 'A', TODAY + 2, TODAY), true);
  assert.equal(canAsk(PLAN, 'B', TODAY + 1, TODAY), true);
  assert.equal(canAsk(PLAN, 'B', TODAY - 1, TODAY), false, 'over');
});
test('a painted plan is two whole weeks', () => {
  for (const p of Object.values(PATTERNS)) assert.equal(cycleOf(p).length, 14);
  for (const wrong of ['', 'AB', 'A'.repeat(15), `${'A'.repeat(13)}C`]) assert.throws(() => cycleOf(wrong), RangeError);
  const plan = planFrom({ ...DRAFT, pattern: 'own', own: 'BAAAAAAAAAAAAB' });
  assert.equal(homeOn(plan, day('2027-01-04')), 'B');
  assert.equal(homeOn(plan, day('2027-01-05')), 'A');
  assert.equal(homeOn(plan, day('2027-01-17')), 'B');
});
test('a new plan keeps the made-up request only while it means something', () => {
  const answers = new DemoAnswers('A');
  answers.restart(planFrom(DRAFT));
  assert.equal(answers.current().request.state, 'pending');
  assert.equal(answers.current().request.baseRevision, answers.current().plan.revision);
  answers.restart(planFrom({ ...DRAFT, pattern: 'own', own: 'AAAAAABBBBBBBB' }));
  assert.equal(homeOn(answers.current().plan, REQUEST.first), 'B');
  assert.equal(answers.current().request.state, 'withdrawn');
});
test('names from the setup replace the made-up ones, and only whole names', () => {
  const family = familyFrom({ ...DRAFT, child: 'Leo', other: 'Ada' });
  assert.equal(called(family, 'Mia and Jo, not Jonas'), 'Leo and Ada, not Jonas');
  assert.equal(called(familyFrom({ ...DRAFT, child: 'Jo', other: 'Mia' }), 'Mia and Jo'), 'Jo and Mia', 'swapped, not doubled');
  assert.equal(called(familyFrom({ ...DRAFT, child: '$&' }), 'Mia'), '$&');
  assert.equal(she(family), 'Leo');
  assert.equal(her(TWO_HOMES), 'Her');
});
test('added events repeat only from their first day and say when they are not sent', () => {
  const e = { day: TODAY + 4, time: '15:30', title: 'Chess', along: 'Sam', weekly: true, unsent: true };
  const on = (d: number, x = e) => entriesOn(TWO_HOMES, d, [x]).filter((y) => y.title === 'Chess');
  assert.equal(on(TODAY - 3).length, 0);
  assert.equal(on(TODAY + 4)[0]?.note, 'You added this, not sent yet');
  assert.equal(on(TODAY + 11).length, 1);
  assert.equal(on(TODAY + 12).length, 0);
  assert.equal(on(TODAY + 11, { ...e, weekly: false }).length, 0);
  assert.equal(on(TODAY + 4, { ...e, unsent: false, along: '' })[0]?.note, 'Alone');
});
test('runs of nights in words', () => {
  assert.equal(nightsText(TODAY, TODAY), 'on December 26');
  assert.equal(nightsText(TODAY, TODAY + 1), 'on December 26 and 27');
  assert.equal(nightsText(TODAY + 5, TODAY + 6), 'on December 31 and January 1');
  assert.equal(nightsText(TODAY, TODAY + 2), 'from December 26 to December 28');
});
