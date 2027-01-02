// SPDX-License-Identifier: AGPL-3.0-or-later
// Parenting days for the screens. The rules are those of the Rust core: whole
// days without a clock, a repeating cycle from an anchor, agreed exceptions
// that never overlap, and requests that change nothing until they are accepted.
// This decides what is shown. It is never a permission check.
export type Slot = 'A' | 'B';
/** Days since 1970-01-01. No time and no time zone. */
export type Day = number;
export interface Exception { readonly first: Day; readonly last: Day; readonly slot: Slot }
export interface Plan {
  readonly anchor: Day;
  readonly cycle: readonly Slot[];
  readonly exceptions: readonly Exception[];
  readonly revision: number;
}
export type Decision = 'accept' | 'decline';
export interface ChangeRequest extends Exception {
  readonly sequence: number;
  readonly baseRevision: number;
  readonly proposer: Slot;
  readonly state: 'pending' | 'accepted' | 'declined' | 'withdrawn';
}
export interface Agreement { readonly plan: Plan; readonly request: ChangeRequest }

const DAY_MS = 86_400_000;
const LONGEST_LOOK = 366;

export function day(text: string): Day {
  const n = Date.parse(`${text}T00:00:00Z`) / DAY_MS;
  if (!/^\d{4}-\d\d-\d\d$/.test(text) || !Number.isInteger(n) || iso(n) !== text) throw new RangeError('Not a day');
  return n;
}
export const iso = (d: Day): string => new Date(d * DAY_MS).toISOString().slice(0, 10);
export const weekday = (d: Day): number => new Date(d * DAY_MS).getUTCDay();

export function homeOn(plan: Plan, d: Day): Slot {
  if (!Number.isInteger(d) || d < plan.anchor) throw new RangeError('Before the plan starts');
  const agreed = plan.exceptions.find((e) => e.first <= d && d <= e.last);
  const slot = agreed?.slot ?? plan.cycle[(d - plan.anchor) % plan.cycle.length];
  if (!slot) throw new RangeError('Empty plan');
  return slot;
}
/** The next day on which the child sleeps in the other home, if there is one. */
export function nextMove(plan: Plan, from: Day): Day | null {
  const here = homeOn(plan, from);
  for (let d = from + 1; d <= from + LONGEST_LOOK; d += 1) if (homeOn(plan, d) !== here) return d;
  return null;
}
export const withException = (plan: Plan, e: Exception): Plan => ({
  ...plan,
  exceptions: [...plan.exceptions, { first: e.first, last: e.last, slot: e.slot }].sort((a, b) => a.first - b.first),
  revision: plan.revision + 1,
});
/** Each parent may have one open request. A yes to one ends the other when both are for the same night. */
export const endsWith = (open: Exception, agreed: Exception): boolean => open.first <= agreed.last && agreed.first <= open.last;
/** Null means refused. It does not say why, just like the core. */
export function answer(now: Agreement, decision: Decision, actor: Slot, today: Day): Agreement | null {
  const { plan, request } = now;
  if (request.state !== 'pending' || request.baseRevision !== plan.revision) return null;
  if (actor === request.proposer || request.first <= today || request.last < request.first) return null;
  if (decision === 'decline') return { plan, request: { ...request, state: 'declined' } };
  if (plan.exceptions.some((e) => e.first <= request.last && request.first <= e.last)) return null;
  return { plan: withException(plan, request), request: { ...request, state: 'accepted' } };
}

export interface MonthCell { readonly day: Day; readonly number: number; readonly inside: boolean; readonly home: Slot }
export interface Month { readonly year: number; readonly month: number }
export const monthOf = (d: Day): Month => {
  const t = new Date(d * DAY_MS);
  return { year: t.getUTCFullYear(), month: t.getUTCMonth() + 1 };
};
export const firstOf = (m: Month): Day => Date.UTC(m.year, m.month - 1, 1) / DAY_MS;
export const shiftMonth = (m: Month, by: number): Month => monthOf(Date.UTC(m.year, m.month - 1 + by, 1) / DAY_MS);
/** Whole weeks from Sunday to Saturday that cover the month. */
export function monthCells(plan: Plan, m: Month): MonthCell[] {
  const first = firstOf(m);
  const next = firstOf(shiftMonth(m, 1));
  const from = first - weekday(first);
  const to = next - 1 + (6 - weekday(next - 1));
  return Array.from({ length: to - from + 1 }, (_, i) => {
    const d = from + i;
    return { day: d, number: new Date(d * DAY_MS).getUTCDate(), inside: d >= first && d < next, home: homeOn(plan, d) };
  });
}
export const nights = (cells: readonly MonthCell[], slot: Slot): number => cells.filter((c) => c.inside && c.home === slot).length;
/** The two weeks that a family can start with. */
export const PATTERNS = { week: 'AAAAAAABBBBBBB', twoTwoThree: 'AABBAAABBAABBB', weekend: 'BBBBAAABBBBBBB' } as const;
export const cycleOf = (text: string): Slot[] => {
  if (!/^[AB]{14}$/.test(text)) throw new RangeError('Not two weeks');
  return [...text] as Slot[];
};
/** Adds a night to the end of a run, takes one away from its ends, or starts again. A request is always one run of nights. */
export function pick(run: { first: Day; last: Day } | null, d: Day): { first: Day; last: Day } | null {
  if (!run) return { first: d, last: d };
  const { first, last } = run;
  if (d === first && d === last) return null;
  if (d === first) return { first: first + 1, last };
  if (d === last) return { first, last: last - 1 };
  if (d === first - 1) return { first: d, last };
  if (d === last + 1) return { first, last: d };
  return { first: d, last: d };
}
/** Whether this person can ask for that night: it is still to come and in the other home. */
export const canAsk = (plan: Plan, actor: Slot, d: Day, today: Day): boolean => d > today && homeOn(plan, d) !== actor;
/** What a request would change, in plain words. */
export function effect(plan: Plan, r: Exception, who = 'She'): string {
  const n = r.last - r.first + 1;
  const many = n === 1 ? 'one night' : `${n} nights`;
  const before = homeOn(plan, r.first - 1);
  const after = homeOn(plan, r.last + 1);
  if (before !== r.slot && after === r.slot) return `${who} would go ${many} earlier.`;
  if (before === r.slot && after !== r.slot) return `${who} would stay ${many} longer.`;
  return `${who} would be there for ${many}.`;
}
