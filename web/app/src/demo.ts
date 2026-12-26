// SPDX-License-Identifier: AGPL-3.0-or-later
// One made-up family. No name, date or detail here belongs to a real person.
import { answer, day, type Agreement, type Day, type Decision, type Plan, type Slot, weekday } from './plan.ts';

export interface Entry { readonly day: Day; readonly time: string; readonly title: string; readonly note: string }
export interface Todo { readonly id: string; readonly home: Slot; readonly title: string; readonly note: string; readonly mine: boolean; readonly today: boolean; readonly done: boolean }
export interface Person { readonly name: string; readonly backAt?: string }
export interface Family {
  readonly child: { readonly name: string; readonly age: number; readonly facts: readonly { label: string; value: string }[] };
  readonly names: Readonly<Record<Slot, string>>;
  readonly you: Slot;
  readonly homes: 1 | 2;
  readonly people: readonly Person[];
}
export const TODAY = day('2026-12-26');
export const FIRST_DAY = day('2026-01-05');
export const LAST_DAY = day('2027-12-31');
const week = (s: Slot): Slot[] => Array<Slot>(7).fill(s);
export const PLAN: Plan = { anchor: FIRST_DAY, cycle: [...week('A'), ...week('B')], exceptions: [], revision: 1 };
export const REQUEST = { sequence: 1, baseRevision: 1, proposer: 'B', first: day('2026-12-27'), last: day('2026-12-27'), slot: 'B', state: 'pending' } as const;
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
export function entriesOn(family: Family, d: Day): Entry[] {
  const swim: Entry[] = weekday(d) === 6 ? [{ day: d, time: '09:00', title: 'Swimming', note: 'Sam drives' }] : [];
  return [...swim, ...(family.homes === 2 ? TWO : ONE).filter((e) => e.day === d)].sort((a, b) => a.time.localeCompare(b.time));
}
export const TODOS: readonly Todo[] = [
  { id: 'swim', home: 'A', title: 'Pick up swim bag', note: 'Done at 11:20', mine: true, today: true, done: true },
  { id: 'trip', home: 'A', title: 'Pay for the school trip', note: 'Today', mine: true, today: true, done: false },
  { id: 'bag', home: 'A', title: 'Pack the school bag', note: 'Sunday at 5:00', mine: true, today: false, done: false },
  { id: 'dentist', home: 'B', title: 'Book the dentist', note: 'Jo, by Wednesday', mine: false, today: false, done: false },
  { id: 'boots', home: 'B', title: 'New winter boots, size 1', note: 'Whoever gets there first', mine: false, today: false, done: false },
];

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
