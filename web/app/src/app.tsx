// SPDX-License-Identifier: AGPL-3.0-or-later
import { useCallback, useEffect, useMemo, useRef, useState, useSyncExternalStore, type KeyboardEvent, type ReactNode } from 'react';
import { DemoAnswers, entriesOn, FIRST_DAY, LAST_DAY, ONE_HOME, TODAY, TODOS, TWO_HOMES, type Entry, type Family, type Todo } from './demo.ts';
import { AddIcon, BackIcon, CalendarIcon, CheckCircle, ChildIcon, NextIcon, RequestsIcon, SettingsIcon, TodayIcon, TodoIcon } from './icons.tsx';
import { day, effect, homeOn, iso, monthCells, monthOf, nextMove, nights, shiftMonth, withException, type Agreement, type Day, type Decision, type Month, type Slot } from './plan.ts';
import { ChildWindow, HouseKey, LostScene, OneHomeScene, RequestScene, SignInScene, TodayScene, WideScene } from './scene.tsx';
import { clock, dayNumber, leftToday, list, longDay, monthName, nearDay, of, shortWeekday, weekdayName } from './words.ts';

function useMedia(query: string): boolean {
  const [media] = useState(() => matchMedia(query));
  return useSyncExternalStore((changed) => { media.addEventListener('change', changed); return () => media.removeEventListener('change', changed); }, () => media.matches);
}
const VIEWS = ['sign-in', 'today', 'calendar', 'child', 'to-do', 'request', 'lost'] as const;
type View = (typeof VIEWS)[number];
interface Place { view: View; day: Day | null }
function readPlace(): Place {
  const [name = '', chosen = ''] = location.hash.replace(/^#\/?/, '').split('/');
  const view = VIEWS.find((v) => v === name) ?? 'sign-in';
  try {
    const d = day(chosen);
    return { view, day: d >= FIRST_DAY && d <= LAST_DAY ? d : null };
  } catch { return { view, day: null }; }
}
const to = (view: View, d?: Day): string => `#/${view}${d === undefined ? '' : `/${iso(d)}`}`;
const go = (view: View, d?: Day): void => { location.hash = to(view, d); };

interface Shared {
  family: Family; agreement: Agreement; dark: boolean; wide: boolean; tablet: boolean; place: Place;
  todos: readonly Todo[]; toggle: (id: string) => void;
  say: (text: string) => void; decide: (d: Decision) => Promise<void>; lookAgain: () => Promise<void>; waiting: boolean; sent: string;
}

function Heading({ children, className, level: Level = 'h1' }: { children: ReactNode; className?: string; level?: 'h1' | 'h2' }) {
  return <Level className={className} tabIndex={Level === 'h1' ? -1 : undefined}>{children}</Level>;
}
function Rows({ entries }: { entries: readonly { key: string; time?: string; label?: string; title: string; note: string; href?: string }[] }) {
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
const rowsOf = (entries: readonly Entry[]) => entries.map((e) => ({ key: `${e.day}-${e.time}-${e.title}`, time: e.time, title: e.title, note: e.note }));

function Nav({ s }: { s: Shared }) {
  const { family, wide, place, agreement } = s;
  const pending = agreement.request.state === 'pending' && family.homes === 2;
  const items: [View, string, ReactNode][] = [['today', 'Today', <TodayIcon />], ['calendar', 'Calendar', <CalendarIcon />], ['child', family.child.name, <ChildIcon />], ['to-do', 'To do', <TodoIcon />]];
  const link = ([view, name, icon]: [View, string, ReactNode]) => (
    <a key={view} href={to(view)} aria-current={place.view === view ? 'page' : undefined}>{icon}<span>{name}</span><i aria-hidden="true" /></a>
  );
  if (wide) {
    return (
      <nav className="side glass" aria-label="Main">
        <img src="./icons/app-icon.svg" alt="" width="48" height="48" />
        {items.map(link)}
        {pending && <a href={to('calendar', agreement.request.first)}><RequestsIcon /><span>Requests</span><b className="dot"><span className="sr">, one new</span></b></a>}
        <button className="round end" type="button" aria-label="Settings and profile" onClick={() => s.say('Settings come next')}><SettingsIcon /></button>
      </nav>
    );
  }
  return (
    <div className="dock">
      <nav className="bottom glass" aria-label="Main">{items.map(link)}</nav>
      <button className="add" type="button" aria-label="Add something" onClick={() => s.say('Adding things comes next')}><AddIcon /></button>
    </div>
  );
}

function headline(s: Shared): { title: string; below: string; label: string; home: boolean[] } {
  const { family, agreement, dark } = s;
  const time = dark ? 'Evening' : 'Morning';
  if (family.homes === 1) {
    const out = family.people.filter((p) => p.backAt);
    const back = out[0]?.backAt;
    return {
      title: out.length === 0 ? 'Everyone is home' : out.length === 1 ? `Only ${out[0]?.name} is out` : `${list(out.map((p) => p.name))} are out`,
      below: back ? `Back at ${clock(back).shown}, everyone else is home` : 'All the lights are on',
      label: `${time}. One house. ${family.people.map((p) => `${p.name} is ${p.backAt ? 'out, so that window is dark' : 'home'}`).join('. ')}.`,
      home: family.people.map((p) => !p.backAt),
    };
  }
  const here = homeOn(agreement.plan, TODAY);
  const there: Slot = here === 'A' ? 'B' : 'A';
  const move = nextMove(agreement.plan, TODAY);
  return {
    title: `${family.child.name} is at ${of(family.names[here])}`,
    below: move ? `She goes to ${family.names[there]} on ${nearDay(move, TODAY)}` : `She stays at ${of(family.names[here])}`,
    label: `${time}. ${family.child.name} is in the window at ${of(family.names[here])}, where the light is on. ${of(family.names[there])} house is across the hill.`,
    home: [],
  };
}
function Today({ s }: { s: Shared }) {
  const { family, agreement, dark, wide, tablet } = s;
  const h = headline(s);
  const from = dark ? '17:30' : '08:10';
  const now = entriesOn(family, TODAY).filter((e) => e.time >= from).slice(0, 3);
  const at = homeOn(agreement.plan, TODAY);
  const request = agreement.request;
  const words = <div className="over"><p>{weekdayName(TODAY)} {dark ? 'evening' : 'morning'}</p><Heading>{h.title}</Heading><p>{h.below}</p></div>;
  const wideScene = <WideScene dark={dark} label={h.label} at={at} centered={tablet} home={family.homes === 1 ? h.home : undefined} />;
  const settings = <button className="round corner" type="button" aria-label="Settings and profile" onClick={() => s.say('Settings come next')}><SettingsIcon /></button>;
  if (wide) {
    const tomorrow = TODAY + 1;
    const asked = family.homes === 2 && request.state === 'pending' && request.first === tomorrow;
    return (
      <main className="split">
        <div className="stage">{wideScene}{words}</div>
        <div className="sheet">
          <div className="sheet-head"><Heading level="h2">{dark ? 'Tonight' : 'Today'}</Heading><button className="pill" type="button" onClick={() => s.say('Adding things comes next')}><AddIcon size={20} weight={2.8} />Add</button></div>
          <Rows entries={rowsOf(now)} />
          <Heading level="h2">{weekdayName(tomorrow)}</Heading>
          <Rows entries={[...rowsOf(entriesOn(family, tomorrow)), ...(asked ? [{ key: 'asked', label: 'Asked', title: `${family.names[request.proposer]} asks to have ${family.child.name}`, note: 'You haven’t answered yet', href: to('calendar', request.first) }] : [])]} />
        </div>
      </main>
    );
  }
  if (tablet) return <main><div className="stage band">{wideScene}{words}{settings}</div><div className="column"><Rows entries={rowsOf(now)} /></div></main>;
  return (
    <main className="today">
      {family.homes === 1 ? <OneHomeScene dark={dark} label={h.label} home={h.home} /> : <TodayScene dark={dark} label={h.label} at={at} />}
      {words}
      {settings}
      <Rows entries={rowsOf(now)} />
    </main>
  );
}

const nightClass = (first: boolean, ...more: (string | false | undefined)[]) => ['night', first ? 'first' : 'second', ...more].filter(Boolean).join(' ');
function Night({ d, home, s, ringed, today }: { d: Day; home: Slot; s: Shared; ringed?: boolean; today?: boolean }) {
  const one = s.family.homes === 1;
  return <span className={nightClass(one || home === 'A', ringed && 'ringed', today && 'now')}>{dayNumber(d)}<span className="sr">{one ? '' : `, at ${of(s.family.names[home])}`}{today ? ', today' : ''}</span></span>;
}
function HomeKey({ s, slot, note, size }: { s: Shared; slot: Slot; note: string; size: number }) {
  return <div className="key"><HouseKey dark={s.dark} second={slot === 'B'} size={size} /><span><strong>At {of(s.family.names[slot])}</strong><small>{note}</small></span></div>;
}
const EARLIEST: Month = shiftMonth(monthOf(FIRST_DAY), 1);
const LATEST: Month = shiftMonth(monthOf(LAST_DAY), -1);
const order = (m: Month) => m.year * 12 + m.month;

function MonthGrid({ s, month, chosen, choose }: { s: Shared; month: Month; chosen: Day; choose: (d: Day) => void }) {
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
    choose(next);
  };
  return (
    <div className="month" ref={grid} role="group" aria-label={`${monthName(cells[10]?.day ?? chosen)} ${month.year}`} onKeyDown={keys}>
      {['S', 'M', 'T', 'W', 'T', 'F', 'S'].map((x, i) => <span key={i} className="weekday" aria-hidden="true">{x}</span>)}
      {cells.map((c) => {
        const n = entriesOn(family, c.day).length;
        const one = family.homes === 1;
        const name = [longDay(c.day), one ? '' : `at ${of(family.names[c.home])}`, c.day === TODAY ? 'today' : '', n ? (n === 1 ? '1 event' : `${n} events`) : ''].filter(Boolean).join(', ');
        const cls = nightClass(one || c.home === 'A', !c.inside && 'faded', c.day === chosen && 'ringed', c.day === TODAY && 'now');
        return <button key={c.day} type="button" className={cls} aria-label={name} aria-pressed={c.day === chosen} tabIndex={c.day === stop ? 0 : -1} onClick={() => choose(c.day)}>{c.number}{n > 0 && <i aria-hidden="true" />}</button>;
      })}
    </div>
  );
}
function RequestDays({ s }: { s: Shared }) {
  const { request, plan } = s.agreement;
  const days = Array.from({ length: request.last - request.first + 5 }, (_, i) => request.first - 2 + i);
  const then = withException(plan, request);
  const line = (label: string, p: typeof plan) => (
    <tr><th scope="row">{label}</th>{days.map((d) => <td key={d}><Night s={s} d={d} home={homeOn(p, d)} ringed={d >= request.first && d <= request.last} /></td>)}</tr>
  );
  return (
    <table className="days"><thead><tr><td />{days.map((d) => <th key={d} scope="col" className={d >= request.first && d <= request.last ? 'asked' : undefined}>{shortWeekday(d)}</th>)}</tr></thead>
      <tbody>{line('Now', plan)}{line('Then', then)}</tbody></table>
  );
}
function askTitle(s: Shared): string {
  const { request } = s.agreement;
  const { names, child } = s.family;
  const when = request.first === request.last ? `on ${nearDay(request.first, TODAY)} night` : `from ${nearDay(request.first, TODAY)} to ${nearDay(request.last, TODAY)}`;
  return `${names[request.proposer]} asks to have ${child.name} ${when}`;
}
function RequestText({ s }: { s: Shared }) {
  const { names } = s.family;
  const { plan, request } = s.agreement;
  return <p className="quiet">{effect(plan, request)} Nothing changes until you answer, and only you and {names[request.proposer]} can decide.</p>;
}
function Choices({ s }: { s: Shared }) {
  return <div className="choices"><button type="button" className="button second" disabled={s.waiting} onClick={() => void s.decide('decline')}>No</button><button type="button" className="button" disabled={s.waiting} onClick={() => void s.decide('accept')}>Yes, that works</button></div>;
}
function Calendar({ s }: { s: Shared }) {
  const { family, agreement, wide, tablet, place } = s;
  const { request, plan } = agreement;
  const pending = family.homes === 2 && request.state === 'pending';
  const chosen = place.day ?? (pending ? request.first : TODAY);
  const [month, setMonth] = useState<Month>(() => monthOf(place.day === null && pending ? TODAY : chosen));
  const choose = useCallback((d: Day) => { setMonth(monthOf(d)); history.replaceState(null, '', to('calendar', d)); window.dispatchEvent(new HashChangeEvent('hashchange')); }, []);
  const cells = useMemo(() => monthCells(plan, month), [plan, month]);
  const count = (slot: Slot) => { const n = nights(cells, slot); return n === 1 ? '1 night' : `${n} nights`; };
  const covered = pending && chosen >= request.first && chosen <= request.last;
  const entries = rowsOf(entriesOn(family, chosen));
  const middle = cells[10]?.day ?? chosen;
  const title = `${weekdayName(chosen)} ${dayNumber(chosen)}`;
  const arrows = (
    <div className="arrows">
      <button type="button" className="round" aria-label="Earlier month" disabled={order(month) <= order(EARLIEST)} onClick={() => setMonth(shiftMonth(month, -1))}><BackIcon /></button>
      <button type="button" className="round" aria-label="Later month" disabled={order(month) >= order(LATEST)} onClick={() => setMonth(shiftMonth(month, 1))}><NextIcon /></button>
    </div>
  );
  const keysRow = family.homes === 2 && <div className="keys"><HomeKey s={s} slot="A" note={count('A')} size={wide ? 44 : 36} /><HomeKey s={s} slot="B" note={count('B')} size={wide ? 44 : 36} /></div>;
  const heading = <Heading>{monthName(middle)}{month.year !== monthOf(TODAY).year && <small> {month.year}</small>}</Heading>;
  const grid = <MonthGrid s={s} month={month} chosen={chosen} choose={choose} />;
  const none = <p className="quiet none">Nothing planned</p>;
  const ask = covered && <section className="ask"><h3>{askTitle(s)}</h3><RequestDays s={s} /><RequestText s={s} /><Choices s={s} /></section>;
  if (wide) {
    return (
      <main className="calendar-wide">
        <div className="month-side"><div className="month-head">{heading}<div className="month-tools">{keysRow}{arrows}</div></div>{grid}</div>
        <aside aria-label={longDay(chosen)}><Heading level="h2">{title}</Heading>{entries.length ? <Rows entries={entries} /> : none}{ask}</aside>
      </main>
    );
  }
  const asked = covered && !tablet ? [{ key: 'asked', label: 'Asked', title: `${family.names[request.proposer]} asks to have ${family.child.name} that night`, note: 'You haven’t answered yet', href: to('request') }] : [];
  return (
    <main className="calendar column">
      <div className="month-head">{heading}{arrows}</div>{keysRow}{grid}
      <Heading level="h2">{title}</Heading>{entries.length + asked.length ? <Rows entries={[...entries, ...asked]} /> : none}{tablet && ask}
    </main>
  );
}
function RequestPage({ s }: { s: Shared }) {
  const { family } = s;
  return (
    <main className="full request">
      <RequestScene dark={s.dark} label={`${family.child.name} walks from ${of(family.names.A)} house to ${of(family.names.B)} house`} />
      <a className="round back" href={to('calendar')} aria-label="Back"><BackIcon /></a>
      <div className="text"><Heading>{askTitle(s)}</Heading><RequestDays s={s} />
        <div className="legend"><span><HouseKey dark={s.dark} size={24} />{of(family.names.A)}</span><span><HouseKey dark={s.dark} second size={24} />{of(family.names.B)}</span></div><RequestText s={s} /></div>
      <Choices s={s} />
    </main>
  );
}
function Lost({ s }: { s: Shared }) {
  return (
    <main className="full lost-page">
      <LostScene centered={s.tablet} dark={s.dark} label="Your answer is on its way as a letter. A cloud hides the other house." />
      <a className="round back" href={to('today')} aria-label="Back"><BackIcon /></a>
      <div className="text"><Heading>Did your {s.sent} arrive?</Heading><p className="quiet">The connection dropped on the way, so we don’t know yet. You don’t need to answer again. We look first, so it can’t count twice.</p></div>
      <div className="stack"><button type="button" className="button" disabled={s.waiting} onClick={() => void s.lookAgain()}>Look again</button><a className="button bare" href={to('today')}>Back to Today</a></div>
    </main>
  );
}
function Child({ s }: { s: Shared }) {
  const { family, agreement, dark } = s;
  const { plan } = agreement;
  const here = homeOn(plan, TODAY);
  const move = nextMove(plan, TODAY);
  const where = family.homes === 1 ? 'At home' : `At ${of(family.names[here])}${move ? ` until ${nearDay(move, TODAY)}` : ''}`;
  const from = dark ? '17:30' : '08:10';
  const next = [...entriesOn(family, TODAY).filter((e) => e.time >= from), ...entriesOn(family, TODAY + 1)][0];
  const week = Array.from({ length: 7 }, (_, i) => TODAY + i);
  return (
    <main className="child">
      <div className="wall"><div className="column"><div><Heading>{family.child.name}</Heading><p>{family.child.age} years old</p><p className="where">{where}</p></div><ChildWindow dark={dark} label={`${family.child.name} in the window`} /></div></div>
      <div className="column body">
        <ol className="week">{week.map((d) => <li key={d}><span aria-hidden="true">{shortWeekday(d).slice(0, 1)}</span><span className="sr">{longDay(d)}: </span><Night s={s} d={d} home={homeOn(plan, d)} today={d === TODAY} /></li>)}</ol>
        <button type="button" className="button alert" onClick={() => s.say('The emergency card comes next')}><AddIcon size={20} weight={3.4} />Emergency card</button>
        <ul className="facts">
          {next && <li><a href={to('calendar', next.day)}><strong>Next</strong><span>{next.title}, {clock(next.time).shown}</span><NextIcon size={18} /></a></li>}
          {family.child.facts.map((f) => <li key={f.label}><button type="button" onClick={() => s.say(`${f.label} comes next`)}><strong>{f.label}</strong><span>{f.value}</span><NextIcon size={18} /></button></li>)}
        </ul>
      </div>
    </main>
  );
}
function TodoPage({ s }: { s: Shared }) {
  const { family, agreement, todos } = s;
  const here = homeOn(agreement.plan, TODAY);
  const there: Slot = here === 'A' ? 'B' : 'A';
  const move = nextMove(agreement.plan, TODAY);
  const left = todos.filter((t) => t.mine && t.today && !t.done).length;
  const group = (items: readonly Todo[]) => <ul className="todos">{items.map((t) => (
    <li key={t.id}><button type="button" role="checkbox" aria-checked={t.done} onClick={() => s.toggle(t.id)}><CheckCircle done={t.done} /><span><strong>{t.title}</strong><small>{t.note}</small></span></button></li>
  ))}</ul>;
  return (
    <main className="todo column">
      <Heading>To do</Heading><p className="lead" role="status">{leftToday(left)}</p>
      {family.homes === 1 ? group(todos) : [here, there].map((slot) => (
        <section key={slot} aria-label={`At ${of(family.names[slot])}`}><HomeKey s={s} slot={slot} size={44} note={move ? `${slot === here ? 'Until' : 'From'} ${nearDay(move, TODAY)}` : slot === here ? 'For now' : 'Not planned'} />{group(todos.filter((t) => t.home === slot))}</section>
      ))}
    </main>
  );
}
function SignIn({ s }: { s: Shared }) {
  const label = 'Two houses on a hill, joined by a path. A child is in the window of the first.';
  const text = (
    <div className="sign">
      <div className="brand"><img src="./icons/app-icon.svg" alt="" width="68" height="68" /><Heading>Family</Heading></div>
      <p className="lead">See who is where today, and what comes next. Only for your family.</p>
      <a className="button" href={to('today')}>Sign in with GoreeCloud</a>
      <p className="quiet">No account yet? The person who runs your family’s server makes one for you.</p>
      <p className="quiet">This version only shows a made-up family. It signs nobody in and saves nothing.</p>
    </div>
  );
  if (s.tablet) return <main><div className="stage band"><WideScene dark={s.dark} label={label} moon centered /></div><div className="column">{text}</div></main>;
  return s.wide
    ? <main className="split sign-wide"><div className="stage"><WideScene dark={s.dark} label={label} moon /></div><div className="sheet">{text}</div></main>
    : <main className="full sign-in"><SignInScene dark={s.dark} label={label} />{text}</main>;
}

const TITLES: Record<View, string> = { 'sign-in': 'Sign in', today: 'Today', calendar: 'Calendar', child: 'Child', 'to-do': 'To do', request: 'Request', lost: 'Answer' };
export function App() {
  const options = useMemo(() => new URLSearchParams(location.search), []);
  const family = options.get('family') === 'one' ? ONE_HOME : TWO_HOMES;
  const [answers] = useState(() => new DemoAnswers(family.you, options.get('answer') === 'lost'));
  const [agreement, setAgreement] = useState(() => answers.current());
  const [place, setPlace] = useState(readPlace);
  const [todos, setTodos] = useState<readonly Todo[]>(() => (family.homes === 1 ? TODOS.filter((t) => t.home === 'A') : TODOS));
  const [message, setMessage] = useState('');
  const [waiting, setWaiting] = useState(false);
  const [sent, setSent] = useState('answer');
  const dark = useMedia('(prefers-color-scheme: dark)');
  const wide = useMedia('(min-width: 68.75em)');
  const tablet = useMedia('(min-width: 37.5em)') && !wide;
  const frame = useRef<HTMLDivElement>(null);
  const shown = useRef<View | null>(null);

  useEffect(() => { const read = () => setPlace(readPlace()); addEventListener('hashchange', read); return () => removeEventListener('hashchange', read); }, []);
  useEffect(() => {
    document.title = place.view === 'sign-in' ? 'Family' : `${place.view === 'child' ? family.child.name : TITLES[place.view]} – Family`;
    if (shown.current !== null && shown.current !== place.view) { scrollTo(0, 0); frame.current?.querySelector('h1')?.focus({ preventScroll: true }); }
    shown.current = place.view;
  }, [place.view, family]);
  useEffect(() => { if (!message) return; const t = setTimeout(() => setMessage(''), 5000); return () => clearTimeout(t); }, [message]);

  const settle = (outcome: 'done' | 'refused' | 'unsure') => {
    if (outcome === 'unsure') { go('lost'); return; }
    const now = answers.current();
    setAgreement(now);
    const { request } = now;
    const jo = family.names[request.proposer];
    setMessage(outcome === 'refused' ? 'This can’t be answered any more'
      : request.state === 'accepted' ? `Agreed. ${family.child.name} is at ${of(jo)} on ${nearDay(request.first, TODAY)} night`
      : `Nothing changes. ${jo} can see your answer`);
    go('calendar', request.first);
  };
  const run = async (work: () => Promise<'done' | 'refused' | 'unsure'>) => { setWaiting(true); try { settle(await work()); } catch { settle('unsure'); } finally { setWaiting(false); } };
  const s: Shared = {
    family, agreement, dark, wide, tablet, place, todos, waiting, sent, say: setMessage,
    toggle: (id) => setTodos((all) => all.map((t) => (t.id === id ? { ...t, done: !t.done } : t))),
    decide: (d) => { setSent(d === 'accept' ? 'yes' : 'no'); return run(() => answers.answer(d)); }, lookAgain: () => run(() => answers.look()),
  };
  const pending = agreement.request.state === 'pending' && family.homes === 2;
  // With enough room, and once it is answered, a request is part of the calendar.
  const view: View = place.view === 'request' && (!pending || wide || tablet) ? 'calendar' : place.view;
  const page = { 'sign-in': SignIn, today: Today, calendar: Calendar, child: Child, 'to-do': TodoPage, request: RequestPage, lost: Lost }[view];
  const Page = page;
  const bare = view === 'sign-in' || view === 'request' || view === 'lost';
  return (
    <div ref={frame} className={`app ${dark ? 'dark' : 'light'} ${wide && !bare ? 'with-side' : ''} ${bare ? '' : 'with-nav'}`}>
      {!bare && <a className="skip" href="#content" onClick={(e) => { e.preventDefault(); frame.current?.querySelector('h1')?.focus(); }}>Skip to content</a>}
      <Page s={s} />
      {!bare && <Nav s={s} />}
      <p className={message ? 'message shown' : 'message'} role="status">{message}</p>
    </div>
  );
}
