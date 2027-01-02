// SPDX-License-Identifier: AGPL-3.0-or-later
// What several screens share: where a person is, what they may do there, and the small pieces.
import { useEffect, useRef, useState, useSyncExternalStore, type KeyboardEvent, type ReactNode } from 'react';
import { FIRST_DAY, LAST_DAY, TODAY, type Added, type Draft, type Entry, type Family, type Todo } from './demo.ts';
import { BackIcon, CloseIcon, NextIcon } from './icons.tsx';
import { day, iso, monthCells, monthOf, shiftMonth, type Agreement, type Day, type Decision, type Exception, type Month, type Slot } from './plan.ts';
import { type Labs } from './ideas.ts';
import { type Silent } from './waiting.ts';
import { HouseKey } from './scene.tsx';
import { clock, dayNumber, longDay, monthName, of } from './words.ts';

export function useMedia(query: string): boolean {
  const [media] = useState(() => matchMedia(query));
  return useSyncExternalStore((changed) => { media.addEventListener('change', changed); return () => media.removeEventListener('change', changed); }, () => media.matches);
}
export const VIEWS = ['sign-in', 'today', 'calendar', 'child', 'to-do', 'request', 'lost', 'add', 'ask', 'requests', 'agreed', 'emergency', 'health', 'school', 'sizes', 'papers', 'settings', 'profile', 'privacy', 'ai', 'labs', 'support', 'setup'] as const;
export type View = (typeof VIEWS)[number];
export interface Place { view: View; day: Day | null; step: number }
export function readPlace(): Place {
  const [name = '', chosen = ''] = location.hash.replace(/^#\/?/, '').split('/');
  const view = VIEWS.find((v) => v === name) ?? 'sign-in';
  const step = /^[1-4]$/.test(chosen) ? Number(chosen) : 1;
  try {
    const d = day(chosen);
    return { view, day: d >= FIRST_DAY && d <= LAST_DAY ? d : null, step };
  } catch { return { view, day: null, step }; }
}
export const to = (view: View, d?: Day): string => `#/${view}${d === undefined ? '' : `/${iso(d)}`}`;
export const go = (view: View, d?: Day): void => { location.hash = to(view, d); };
export const toSetup = (step: number): string => `#/setup/${step}`;

export interface Shared {
  family: Family; agreement: Agreement; dark: boolean; wide: boolean; tablet: boolean; place: Place;
  todos: readonly Todo[]; toggle: (id: string) => void; labs: Labs; setLabs: (now: Labs) => void;
  /** `done` has a check in front of it. */
  say: (text: string, done?: boolean) => void; decide: (d: Decision) => Promise<void>; lookAgain: () => Promise<void>; waiting: boolean; sent: string;
  entries: (d: Day) => Entry[]; add: (e: Added) => void;
  /** Nights that this person asked for and that nobody has answered yet. Each parent has one open request at a time, like the core. */
  asked: Exception | null; /** Ended because of a yes to the other request. */ ended: Exception | null; ask: (e: Exception) => void; takeBack: () => void;
  draft: Draft; change: (d: Partial<Draft>) => void; /** Ends the setup, or saves one page of it from Settings. */
  finish: (how: 'send' | 'later' | 'people', names?: Partial<Draft>) => void;
  /** When the connection was lost, or null while there is one. */
  offline: string | null;
  /** Whether something is still waiting to go out. */
  unsent: boolean;
  showTips: () => void;
  /** The plans are on their way, so nobody knows yet who is where. */
  loading: boolean;
  /** They came a moment ago. */
  fresh: boolean;
  /** The last try, when nobody answered. */
  silent: Silent | null; tryNow: () => void;
  /** What a demo says next to everything that can be typed into. */
  note: string | undefined;
}
export const Note = ({ s }: { s: Shared }) => (s.note ? <p className="quiet real">{s.note}</p> : null);

export function Heading({ children, className, level: Level = 'h1' }: { children: ReactNode; className?: string; level?: 'h1' | 'h2' }) {
  return <Level className={className} tabIndex={Level === 'h1' ? -1 : undefined}>{children}</Level>;
}
export function Rows({ entries }: { entries: readonly { key: string; time?: string; label?: string; title: string; note: string; href?: string | undefined }[] }) {
  return (
    <ul className="rows">
      {entries.map((e) => {
        const t = e.time ? clock(e.time) : null;
        const body = <>
          <span className="when">{t ? <><span aria-hidden="true">{t.shown}</span><span className="sr">{t.spoken}</span></> : e.label}</span>
          <span><strong>{e.title}</strong><small>{e.note}</small></span>
        </>;
        return <li key={e.key}>{e.href ? <a className="row" href={e.href}>{body}</a> : <div className="row">{body}</div>}</li>;
      })}
    </ul>
  );
}
export const rowsOf = (entries: readonly Entry[]) => entries.map((e) => ({ key: `${e.day}-${e.time}-${e.title}`, time: e.time, title: e.title, note: e.note }));

export const nightClass = (first: boolean, ...more: (string | false | undefined)[]) => ['night', first ? 'first' : 'second', ...more].filter(Boolean).join(' ');
export function Night({ d, home, s, ringed, today }: { d: Day; home: Slot; s: Shared; ringed?: boolean; today?: boolean }) {
  const one = s.family.homes === 1;
  return <span className={nightClass(one || home === 'A', ringed && 'ringed', today && 'now')}>{dayNumber(d)}<span className="sr">{one ? '' : `, at ${of(s.family.names[home])}`}{today ? ', today' : ''}</span></span>;
}
export function HomeKey({ s, slot, note, size }: { s: Shared; slot: Slot; note: ReactNode; size: number }) {
  return <div className="key"><HouseKey dark={s.dark} second={slot === 'B'} size={size} /><span><strong>At {of(s.family.names[slot])}</strong><small>{note}</small></span></div>;
}
export const EARLIEST: Month = shiftMonth(monthOf(FIRST_DAY), 1);
export const LATEST: Month = shiftMonth(monthOf(LAST_DAY), -1);
export const order = (m: Month) => m.year * 12 + m.month;

/** Tapping a day chooses it. With `picked`, days are picked on their own and the arrow keys only move. */
export function MonthGrid({ s, month, chosen, choose, move = choose, picked, allowed }: { s: Shared; month: Month; chosen: Day; choose: (d: Day) => void; move?: (d: Day) => void; picked?: (d: Day) => boolean; allowed?: (d: Day) => boolean }) {
  const { family, agreement } = s;
  const cells = monthCells(agreement.plan, month);
  const first = cells[0]?.day ?? chosen;
  const last = cells[cells.length - 1]?.day ?? chosen;
  const grid = useRef<HTMLDivElement>(null);
  const moved = useRef(false);
  useEffect(() => { if (moved.current) { moved.current = false; grid.current?.querySelector<HTMLElement>('[tabindex="0"]')?.focus(); } }, [chosen]);
  const stop = chosen >= first && chosen <= last ? chosen : first;
  const keys = (e: KeyboardEvent) => {
    const by = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key];
    if (by === undefined || e.altKey || e.ctrlKey || e.metaKey) return;
    e.preventDefault();
    const next = stop + by;
    if (order(monthOf(next)) < order(EARLIEST) || order(monthOf(next)) > order(LATEST)) return;
    moved.current = true;
    move(next);
  };
  return (
    <div className="month" ref={grid} role="group" aria-label={`${monthName(cells[10]?.day ?? chosen)} ${month.year}`} onKeyDown={keys}>
      {['S', 'M', 'T', 'W', 'T', 'F', 'S'].map((x, i) => <span key={i} className="weekday" aria-hidden="true">{x}</span>)}
      {cells.map((c) => {
        const n = picked || s.loading ? 0 : s.entries(c.day).length;
        const on = picked ? picked(c.day) : c.day === chosen;
        const may = !allowed || allowed(c.day);
        const one = family.homes === 1 || s.loading;
        const name = [longDay(c.day), one ? '' : `at ${of(family.names[c.home])}`, c.day === TODAY ? 'today' : '', n ? (n === 1 ? '1 event' : `${n} events`) : ''].filter(Boolean).join(', ');
        const cls = s.loading ? ['night unknown', on && 'ringed', !may && 'closed'].filter(Boolean).join(' ') : nightClass(one || c.home === 'A', !c.inside && 'faded', on && 'ringed', c.day === TODAY && 'now', !may && 'closed', !may && c.day < TODAY && 'past');
        return <button key={c.day} type="button" className={cls} aria-label={name} aria-pressed={on} aria-disabled={may ? undefined : true} tabIndex={c.day === stop ? 0 : -1} onClick={() => { if (may) choose(c.day); }}>{c.number}{n > 0 && <i aria-hidden="true" />}</button>;
      })}
    </div>
  );
}
/** Earlier and later month, within the plan. */
export function Arrows({ month, show }: { month: Month; show: (m: Month) => void }) {
  return (
    <div className="arrows">
      <button type="button" className="round" aria-label="Earlier month" disabled={order(month) <= order(EARLIEST)} onClick={() => show(shiftMonth(month, -1))}><BackIcon /></button>
      <button type="button" className="round" aria-label="Later month" disabled={order(month) >= order(LATEST)} onClick={() => show(shiftMonth(month, 1))}><NextIcon /></button>
    </div>
  );
}
/** The top of a page that is not one of the four places. */
export function Top({ title, back, close, children }: { title: string; back: string; close?: boolean; children?: ReactNode }) {
  return <><a className="round leave" href={back} aria-label={close ? 'Close' : 'Back'}>{close ? <CloseIcon /> : <BackIcon />}</a><Heading>{title}</Heading>{children}</>;
}
export interface Fact { readonly label: string; readonly value?: string; readonly note?: string; readonly href?: string; readonly press?: () => void; readonly dot?: boolean }
/** Something new that nobody has looked at yet. */
export const NewDot = () => <b className="new"><span className="sr">, something new</span></b>;
/** A flat list. Only a line that leads somewhere is a link and has an arrow. */
export function Facts({ items }: { items: readonly Fact[] }) {
  return (
    <ul className="facts">
      {items.map((f) => {
        const body = <><span className="name"><strong>{f.label}{f.dot && <NewDot />}</strong>{f.note && <small>{f.note}</small>}</span>{f.value && <span>{f.value}</span>}</>;
        return <li key={f.label}>{f.href ? <a href={f.href}>{body}<NextIcon size={18} /></a> : f.press ? <button type="button" onClick={f.press}>{body}<NextIcon size={18} /></button> : <div>{body}</div>}</li>;
      })}
    </ul>
  );
}
export function useOffline(): string | null {
  const online = useSyncExternalStore((changed) => { addEventListener('online', changed); addEventListener('offline', changed); return () => { removeEventListener('online', changed); removeEventListener('offline', changed); }; }, () => navigator.onLine);
  const [since, setSince] = useState<string | null>(null);
  useEffect(() => { const t = new Date(); setSince(online ? null : clock(`${t.getHours()}:${String(t.getMinutes()).padStart(2, '0')}`).shown); }, [online]);
  return online ? null : (since ?? 'the last time');
}
