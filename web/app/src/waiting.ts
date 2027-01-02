// SPDX-License-Identifier: AGPL-3.0-or-later
// Waiting for the family's plans: how long, what happens without an answer, and when Family asks again.
/** Where the plans come from. A real service can take this place later. */
export interface Plans {
  /** True when they are here already, so nobody has to wait. */
  readonly ready: boolean;
  /** Ends when the plans are here. It only reads, so asking again is always safe. */
  load(): Promise<void>;
  /** Whether the connection itself works. Only asked when the plans did not come. */
  reach(): Promise<boolean>;
}
export type Arrival =
  | { readonly is: 'waiting' }
  | { readonly is: 'here' }
  /** `works` is true only when the connection was checked. */
  | { readonly is: 'silent'; readonly works: boolean; readonly last: number; readonly next: number; readonly tries: number; readonly trying: boolean };
export type Silent = Extract<Arrival, { is: 'silent' }>;
export const WAITING: Arrival = { is: 'waiting' };
export const HERE: Arrival = { is: 'here' };
/** As long as Family waits for one answer. */
export const PATIENCE = 15_000;
/** As long as it checks the connection. */
export const CHECK = 3_000;
const FIRST_PAUSE = 20_000;
const LONGEST_PAUSE = 300_000;
/** Twice as long each time, so that a server that comes back is not flooded. */
export const pauseAfter = (tries: number): number => Math.min(FIRST_PAUSE * 2 ** (tries - 1), LONGEST_PAUSE);
/** What is already here stays here when a later try fails. */
export function failed(now: Arrival, at: number, works: boolean): Arrival {
  if (now.is === 'here') return now;
  const tries = now.is === 'silent' ? now.tries + 1 : 1;
  return { is: 'silent', works, last: at, next: at + pauseAfter(tries), tries, trying: false };
}
export const trying = (now: Arrival): Arrival => (now.is === 'silent' ? { ...now, trying: true } : now);
const count = (n: number, one: string): string => `${n} ${one}${n === 1 ? '' : 's'}`;
export const since = (last: number, at: number): string => { const m = Math.floor((at - last) / 60_000); return m < 1 ? 'just now' : `${count(m, 'minute')} ago`; };
export function until(now: Silent, at: number): string {
  const s = Math.ceil((now.next - at) / 1000);
  if (now.trying || s <= 0) return 'Right now';
  return `By itself in ${s < 60 ? count(s, 'second') : count(Math.ceil(s / 60), 'minute')}`;
}
/** Fails when it takes too long. */
export function within<T>(work: Promise<T>, limit: number): Promise<T> {
  return new Promise((done, fail) => { const t = setTimeout(() => fail(new Error('Too slow')), limit); work.then(done, fail).finally(() => clearTimeout(t)); });
}
/** The plans of the made-up family are part of the app. */
export const BUILT_IN: Plans = { ready: true, load: async () => undefined, reach: async () => false };
const later = (ms: number) => new Promise<void>((done) => { setTimeout(done, ms); });
const no = async () => { throw new Error('No answer'); };
/** To see the waiting: `?plans=` with one of these. Nothing is really asked. */
export function acted(name: string | null): Plans {
  const yes = async () => true;
  let first = true;
  switch (name) {
    case 'slow': return { ready: false, load: () => later(6_000), reach: yes };
    case 'never': return { ready: false, load: () => new Promise(() => undefined), reach: yes };
    case 'gone': return { ready: false, load: no, reach: yes };
    case 'unsure': return { ready: false, load: no, reach: async () => false };
    case 'back': return { ready: false, load: async () => { if (first) { first = false; await no(); } }, reach: yes };
    default: return BUILT_IN;
  }
}
