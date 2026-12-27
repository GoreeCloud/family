// SPDX-License-Identifier: AGPL-3.0-or-later
import { type Day } from './plan.ts';
const DAY_MS = 86_400_000;
const format = (o: Intl.DateTimeFormatOptions) => {
  const f = new Intl.DateTimeFormat('en-US', { ...o, timeZone: 'UTC' });
  return (d: Day): string => f.format(d * DAY_MS);
};
export const longDay = format({ weekday: 'long', month: 'long', day: 'numeric' });
export const weekdayName = format({ weekday: 'long' });
export const shortWeekday = format({ weekday: 'short' });
export const monthName = format({ month: 'long' });
export const shortDate = format({ month: 'short', day: 'numeric' });
export const dayNumber = (d: Day): number => new Date(d * DAY_MS).getUTCDate();
/** A weekday for the coming week, else the date. */
export const nearDay = (d: Day, today: Day): string => (d > today && d - today < 7 ? weekdayName(d) : shortDate(d));
/** Shown without AM and PM. The spoken time always has them. */
export function clock(time: string): { shown: string; spoken: string } {
  const [h = 0, m = 0] = time.split(':').map(Number);
  const shown = `${h % 12 || 12}:${String(m).padStart(2, '0')}`;
  return { shown, spoken: `${shown} ${h < 12 ? 'AM' : 'PM'}` };
}
export const longDate = format({ month: 'long', day: 'numeric' });
export const lower = (text: string): string => text.charAt(0).toLowerCase() + text.slice(1);
export const upper = (text: string): string => text.charAt(0).toUpperCase() + text.slice(1);
/** One night, two, or a run of them. */
export const nightsText = (first: Day, last: Day): string =>
  first === last ? `on ${longDate(first)}` : last - first === 1 ? `on ${longDate(first)} and ${longDate(last).replace(`${monthName(first)} `, '')}` : `from ${longDate(first)} to ${longDate(last)}`;
export const of = (name: string): string => `${name}’s`;
export const list = (names: readonly string[]): string =>
  names.length < 2 ? (names[0] ?? '') : `${names.slice(0, -1).join(', ')} and ${names[names.length - 1]}`;
const COUNT = ['Nothing', 'One thing', 'Two things', 'Three things', 'Four things', 'Five things'];
export const leftToday = (n: number): string => `${COUNT[n] ?? `${n} things`} left for you today`;
