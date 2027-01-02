// SPDX-License-Identifier: AGPL-3.0-or-later
// What GoreeCloud Labs offers, and what this person turned on.
/** `risk` says what may go wrong, and `sends` what leaves this device. */
export interface Idea { readonly id: string; readonly name: string; readonly does: string; readonly risk: string; readonly sends: string }
/** What can be tried in this version: nothing. An idea ends as a normal part of Family, or it is taken out. */
export const IDEAS: readonly Idea[] = [];
/** The two examples of the approved drawing, to see the page with something on it: `?labs=ideas`. They do nothing. */
export const EXAMPLES: readonly Idea[] = [
  { id: 'times', name: 'Times for the change', does: 'Shows the hour when {child} changes homes', risk: 'May be off when the clocks change.', sends: 'Sends nothing.' },
  { id: 'fridge', name: 'A page for the fridge', does: 'Prints the month in two colors', risk: 'Colors can look different on paper.', sends: 'Sends nothing.' },
];
export interface Labs { readonly ideas: readonly Idea[]; readonly on: ReadonlySet<string>; readonly tell: boolean; readonly seen: ReadonlySet<string> }
export const startLabs = (ideas: readonly Idea[]): Labs => ({ ideas, on: new Set(), tell: true, seen: new Set() });
/** Only an idea that exists can be on. */
export const turn = (labs: Labs, id: string): Labs => {
  if (!labs.ideas.some((i) => i.id === id)) return labs;
  const on = new Set(labs.on);
  if (!on.delete(id)) on.add(id);
  return { ...labs, on };
};
export const allOff = (labs: Labs): Labs => ({ ...labs, on: new Set() });
export const look = (labs: Labs): Labs => (labs.ideas.every((i) => labs.seen.has(i.id)) ? labs : { ...labs, seen: new Set(labs.ideas.map((i) => i.id)) });
/** A dot in Settings, never an alert. */
export const hasNew = (labs: Labs): boolean => labs.tell && labs.ideas.some((i) => !labs.seen.has(i.id));
