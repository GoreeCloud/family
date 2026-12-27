// SPDX-License-Identifier: AGPL-3.0-or-later
// One made-up family. No name, date or detail here belongs to a real person.
import { answer, cycleOf, day, homeOn, PATTERNS, type Agreement, type Day, type Decision, type Plan, type Slot, weekday } from './plan.ts';

export interface Entry { readonly day: Day; readonly time: string; readonly title: string; readonly note: string }
/** An event that somebody added here. It stays in memory. */
export interface Added { readonly day: Day; readonly time: string; readonly title: string; readonly along: string; readonly weekly: boolean; readonly unsent: boolean }
/** Nobody is asked for a pronoun. Only made-up Mia has one, everyone else is called by name. */
export const she = (family: Family): string => (family.child.name === 'Mia' ? 'She' : family.child.name);
export const her = (family: Family): string => (family.child.name === 'Mia' ? 'Her' : `${family.child.name}’s`);
export interface Todo { readonly id: string; readonly home: Slot; readonly title: string; readonly note: string; readonly mine: boolean; readonly today: boolean; readonly done: boolean }
export interface Person { readonly name: string; readonly backAt?: string }
export interface Family {
  readonly child: { readonly name: string; readonly age: number; readonly facts: readonly { label: string; value: string }[] };
  readonly names: Readonly<Record<Slot, string>>;
  readonly you: Slot;
  readonly homes: 1 | 2;
  readonly people: readonly Person[];
  /** Made in the setup, so it has no history. */
  readonly fresh?: boolean;
  /** A day without plans, to see that screen. */
  readonly free?: boolean;
  /** Names that a person typed in the setup, for the made-up ones. */
  readonly called?: Readonly<Record<string, string>>;
}
/** What the setup asks. */
export interface Draft { readonly homes: 1 | 2; readonly child: string; readonly you: string; readonly other: string; readonly pattern: keyof typeof PATTERNS | 'own'; readonly own: string; readonly first: boolean }
export const DRAFT: Draft = { homes: 2, child: 'Mia', you: 'Sam', other: 'Jo', pattern: 'week', own: PATTERNS.week, first: true };
export const NAME_LENGTH = 30;
const MADE_UP = /\b(Mia|Sam|Jo)\b/g;
/** The same words with the names from the setup. */
export const called = (family: Family, text: string): string => text.replace(MADE_UP, (name) => family.called?.[name] ?? name);
export const TODAY = day('2026-12-26');
export const FIRST_DAY = day('2026-01-05');
export const LAST_DAY = day('2027-12-31');
const week = (s: Slot): Slot[] => Array<Slot>(7).fill(s);
export const PLAN: Plan = { anchor: FIRST_DAY, cycle: [...week('A'), ...week('B')], exceptions: [{ first: day('2026-11-21'), last: day('2026-11-21'), slot: 'A' }], revision: 2 };
export const REQUEST = { sequence: 1, baseRevision: 2, proposer: 'B', first: day('2026-12-27'), last: day('2026-12-27'), slot: 'B', state: 'pending' } as const;
const child = {
  name: 'Mia', age: 8,
  facts: [{ label: 'Health', value: 'Peanut allergy' }, { label: 'School', value: 'Grade 3, Ms. Ortiz' }, { label: 'Sizes', value: 'Shoes 1, clothes 8' }, { label: 'Papers', value: '6' }],
};
export const TWO_HOMES: Family = { child, names: { A: 'Sam', B: 'Jo' }, you: 'A', homes: 2, people: [{ name: 'Mia' }, { name: 'Sam' }, { name: 'Jo' }] };
export const ONE_HOME: Family = { ...TWO_HOMES, homes: 1, people: [{ name: 'Mia' }, { name: 'Sam' }, { name: 'Jo', backAt: '19:00' }] };

const at = (d: string, time: string, title: string, note: string): Entry => ({ day: day(d), time, title, note });
const TWO: readonly Entry[] = [
  at('2026-12-01', '18:00', 'School play', 'Everyone goes'),
  at('2026-12-08', '19:00', 'Dinner out', 'Sam and Mia'),
  at('2026-12-15', '17:00', 'School talk', 'Sam and Jo'),
  at('2026-12-24', '17:00', 'Tree and gifts', 'Sam and Mia'),
  at('2026-12-25', '13:00', 'Lunch', 'Sam and Mia'),
  at('2026-12-26', '14:00', 'Haircut', 'Leave at 1:40'),
  at('2026-12-26', '18:00', 'Dinner', 'Sam cooks tonight'),
  at('2026-12-26', '19:00', 'Call with Jo', 'Mia and Jo'),
  at('2026-12-26', '20:30', 'Bedtime', 'Reading first'),
  at('2026-12-27', '11:00', 'Brunch at Grandma’s', 'Jo and Mia'),
  at('2026-12-27', '17:00', 'Pack the school bag', 'Your to do'),
  at('2026-12-31', '20:00', 'Fireworks', 'Jo and Mia'),
  at('2027-01-04', '08:00', 'Back to school', 'Sam drives'),
];
const ONE: readonly Entry[] = [
  at('2026-12-26', '14:00', 'Haircut', 'Leave at 1:40'),
  at('2026-12-26', '19:00', 'Jo is back', 'From work'),
  at('2026-12-26', '19:15', 'Dinner', 'Sam cooks tonight'),
  at('2026-12-26', '20:30', 'Bedtime for Mia', 'Jo reads'),
  at('2026-12-27', '11:00', 'Brunch at Grandma’s', 'Everyone goes'),
];
export function entriesOn(family: Family, d: Day, added: readonly Added[] = []): Entry[] {
  const own = added.filter((e) => e.day === d || (e.weekly && d > e.day && (d - e.day) % 7 === 0))
    .map((e): Entry => ({ day: d, time: e.time, title: e.title, note: e.unsent ? 'You added this, not sent yet' : e.along ? `With ${e.along}` : 'Alone' }));
  if (family.free && d === TODAY) return own;
  const swim: Entry[] = weekday(d) === 6 ? [{ day: d, time: '09:00', title: 'Swimming', note: 'Sam drives' }] : [];
  return [...[...swim, ...(family.homes === 2 ? TWO : ONE).filter((e) => e.day === d)].map((e) => ({ ...e, title: called(family, e.title), note: called(family, e.note) })), ...own].sort((a, b) => a.time.localeCompare(b.time));
}
export const TODOS: readonly Todo[] = [
  { id: 'swim', home: 'A', title: 'Pick up swim bag', note: 'Done at 11:20', mine: true, today: true, done: true },
  { id: 'trip', home: 'A', title: 'Pay for the school trip', note: 'Today', mine: true, today: true, done: false },
  { id: 'bag', home: 'A', title: 'Pack the school bag', note: 'Sunday at 5:00', mine: true, today: false, done: false },
  { id: 'dentist', home: 'B', title: 'Book the dentist', note: 'Jo, by Wednesday', mine: false, today: false, done: false },
  { id: 'boots', home: 'B', title: 'New winter boots, size 1', note: 'Whoever gets there first', mine: false, today: false, done: false },
];

export const ALLERGY = { name: 'Peanut allergy', what: 'EpiPen in the blue bag, good until June', urgent: 'EpiPen is in the blue bag, front pocket.' };
export const HEALTH = [{ label: 'Doctor', value: 'Dr. Lin' }, { label: 'Medicine', value: 'None now' }, { label: 'Flu shot', value: 'October 12' }, { label: 'Next checkup', value: 'March 3' }];
export const HAPPENED = [{ when: 'Nov 3', title: 'Fever', note: 'At home for two days, at Jo’s' }, { when: 'Aug 14', title: 'Broken wrist', note: 'Healed on September 20' }];
export const SCHOOL = [{ label: 'Grade 3', value: 'Ms. Ortiz' }, { label: 'Mornings', value: '8:00, bus at 7:35' }, { label: 'Pick up', value: '2:50, Fridays 1:30' }];
export const TAKE = [{ when: 'Tue', title: 'Gym shoes', note: 'In the closet at Sam’s' }, { when: 'Thu', title: 'Library book', note: 'Due on January 7' }];
export const SIZES = [{ label: 'Shoes', value: '1', note: 'New since October' }, { label: 'Shirts and trousers', value: '8' }, { label: 'Jacket', value: '10' }, { label: 'Height', value: '4 ft 2 in', note: 'Two inches more than last year' }, { label: 'Bike helmet', value: '21 in' }];
export const PAPERS = [{ label: 'Passport', value: 'May 2028' }, { label: 'Birth certificate' }, { label: 'Insurance card', value: '2027' }, { label: 'Shot record', value: 'October' }, { label: 'School report', value: 'June' }, { label: 'Our parenting plan' }];
export const EARLIER = [{ day: day('2026-11-21'), home: 'A', title: 'Jo said yes', note: 'Nov 21, now at Sam’s' }, { day: day('2026-10-31'), home: 'A', title: 'You said no', note: 'Oct 31, stayed at Sam’s' }] as const;

/** The family that the setup describes. */
export function familyFrom(draft: Draft): Family {
  const base = draft.homes === 2 ? TWO_HOMES : ONE_HOME;
  const names: Record<string, string> = { Mia: draft.child, Sam: draft.you, Jo: draft.other };
  return { ...base, child: { ...base.child, name: draft.child }, names: { A: draft.you, B: draft.other }, people: base.people.map((p) => ({ ...p, name: names[p.name] ?? p.name })), called: names };
}
export const planFrom = (draft: Draft): Plan => ({ anchor: FIRST_DAY, cycle: cycleOf(draft.pattern === 'own' ? draft.own : PATTERNS[draft.pattern]), exceptions: [], revision: 1 });

/** 'unsure' means that the change may or may not have counted. */
export type Outcome = 'done' | 'refused' | 'unsure';
/** Where answers go. A real service can take this place later. */
export interface Answers {
  current(): Agreement;
  answer(decision: Decision): Promise<Outcome>;
  /** Asks what happened. It never sends the answer again. */
  look(): Promise<Outcome>;
}
/** Keeps everything in memory. With `lose`, the first answer counts but its receipt gets lost. */
export class DemoAnswers implements Answers {
  #now: Agreement = { plan: PLAN, request: REQUEST };
  #lose: boolean;
  #actor: Slot;
  constructor(actor: Slot, lose = false) { this.#actor = actor; this.#lose = lose; }
  /** A new plan. The made-up request stays only if it still means something. */
  restart(plan: Plan): void {
    this.#now = { plan, request: homeOn(plan, REQUEST.first) === REQUEST.slot ? { ...REQUEST, baseRevision: plan.revision, state: 'withdrawn' } : { ...REQUEST, baseRevision: plan.revision } };
  }
  current(): Agreement { return this.#now; }
  async answer(decision: Decision): Promise<Outcome> {
    const next = answer(this.#now, decision, this.#actor, TODAY);
    if (!next) return 'refused';
    this.#now = next;
    if (this.#lose) { this.#lose = false; return 'unsure'; }
    return 'done';
  }
  async look(): Promise<Outcome> { return this.#now.request.state === 'pending' ? 'refused' : 'done'; }
}
