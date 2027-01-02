// SPDX-License-Identifier: AGPL-3.0-or-later
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { AddEvent, Agreed, askEffect, AskNights, Requests } from './adding.tsx';
import { Emergency, Health, Papers, School, Sizes } from './child.tsx';
import { called, DemoAnswers, DRAFT, entriesOn, familyFrom, ONE_HOME, planFrom, she, TODAY, TODOS, TWO_HOMES, type Added, type Draft, type Entry, type Family, type Todo } from './demo.ts';
import { AddIcon, BackIcon, CalendarIcon, CheckCircle, ChildIcon, DoneIcon, NextIcon, NoCloudIcon, RequestsIcon, SettingsIcon, TodayIcon, TodoIcon } from './icons.tsx';
import { Arrows, go, Heading, HomeKey, MonthGrid, NewDot, Night, readPlace, Rows, rowsOf, to, useMedia, useOffline, type Shared, type View } from './parts.tsx';
import { endsWith, homeOn, monthCells, monthOf, nextMove, nights, withException, type Day, type Exception, type Month, type Slot } from './plan.ts';
import { ChildWindow, HouseKey, LostScene, OneHomeScene, RequestScene, TodayScene, WideScene } from './scene.tsx';
import { EXAMPLES, hasNew, IDEAS, look, startLabs } from './ideas.ts';
import { LabsPage } from './labs.tsx';
import { Ai, Privacy, Profile, Settings, Support } from './settings.tsx';
import { SelectionMenu } from './selection.tsx';
import { Setup } from './setup.tsx';
import { useArrival } from './arrival.ts';
import type { Edition } from './edition.ts';
import { DayBars, NoAnswer, Bar, WaitingMonth, WaitingToday } from './waiting-pages.tsx';
import { TipBubble, tipsFor } from './tips.tsx';
import { clock, dayNumber, leftToday, list, longDay, lower, monthName, nearDay, nightsText, of, shortWeekday, weekdayName } from './words.ts';

const IN_SETTINGS: readonly View[] = ['settings', 'profile', 'privacy', 'ai', 'labs', 'support'];
function Nav({ s }: { s: Shared }) {
  const { family, wide, place, agreement } = s;
  const pending = agreement.request.state === 'pending' && family.homes === 2;
  const isNew = pending && !s.loading && !s.silent;
  const items: [View, string, ReactNode][] = [['today', 'Today', <TodayIcon />], ['calendar', 'Calendar', <CalendarIcon />], ['child', family.child.name, <ChildIcon />], ['to-do', 'To do', <TodoIcon />]];
  const within: Partial<Record<View, View>> = { health: 'child', school: 'child', sizes: 'child', papers: 'child', requests: 'calendar' };
  const at = within[place.view] ?? place.view;
  const plus = to('add', place.view === 'calendar' && place.day !== null && place.day >= TODAY ? place.day : undefined);
  const link = ([view, name, icon]: [View, string, ReactNode]) => (
    <a key={view} href={to(view)} aria-current={at === view && !(wide && place.view === 'requests') ? 'page' : undefined}>{icon}<span>{name}</span><i aria-hidden="true" /></a>
  );
  if (wide) {
    return (
      <nav className="side glass" aria-label="Main">
        <img src="./icons/app-icon.svg" alt="" width="48" height="48" />
        {items.map(link)}
        {(pending || s.asked || place.view === 'requests') && family.homes === 2 && <a href={to('requests')} aria-current={place.view === 'requests' ? 'page' : undefined}><RequestsIcon /><span>Requests</span>{isNew && <b className="dot"><span className="sr">, one new</span></b>}</a>}
        <a className="round end" href={to('settings')} aria-label={`Settings and profile${hasNew(s.labs) ? ', something new' : ''}`} aria-current={IN_SETTINGS.includes(place.view) ? 'page' : undefined}><SettingsIcon />{hasNew(s.labs) && <NewDot />}</a>
      </nav>
    );
  }
  return (
    <div className="dock">
      <nav className="bottom glass" aria-label="Main">{items.map(link)}</nav>
      <a className="add" href={plus} aria-label="Add something"><AddIcon /></a>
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
    below: move ? `${she(family)} goes to ${family.names[there]} on ${nearDay(move, TODAY)}` : `${she(family)} stays at ${of(family.names[here])}`,
    label: `${time}. ${family.child.name} is in the window at ${of(family.names[here])}, where the light is on. ${of(family.names[there])} house is across the hill.`,
    home: [],
  };
}
/** Evening comes once for each start of the app, and only where the evening is shown. */
let eveningCame = false;
function Today({ s }: { s: Shared }) {
  const { family, agreement, dark, wide, tablet, offline } = s;
  // After a wait, the light only comes on where the child is.
  const [soon] = useState(s.fresh);
  const [dusk, setDusk] = useState(() => dark && !eveningCame && family.homes === 2 && !soon);
  useEffect(() => { if (dark) eveningCame = true; }, [dark]);
  const wakes = dusk && dark;
  const lights = wakes || soon;
  const stage = soon ? 'stage soon' : 'stage';
  const h = headline(s);
  const from = dark ? '17:30' : '08:10';
  const now = s.entries(TODAY).filter((e) => e.time >= from).slice(0, 3);
  const free = now.length === 0;
  const at = homeOn(agreement.plan, TODAY);
  const move = nextMove(agreement.plan, TODAY);
  const request = agreement.request;
  const title = free ? `A free ${dark ? 'evening' : 'day'}` : h.title;
  const below = !free ? h.below : family.homes === 1 ? h.title : `${h.title}${move ? ` until ${nearDay(move, TODAY)}` : ''}`;
  const words = <div className={wakes ? 'over dusk-words' : 'over'}><p>{weekdayName(TODAY)} {dark ? 'evening' : 'morning'}</p><Heading>{title}</Heading><p>{below}</p></div>;
  const wideScene = <WideScene dark={dark} label={h.label} at={at} centered={tablet} home={family.homes === 1 ? h.home : undefined} wakes={lights} />;
  const day = (scene: ReactNode) => wakes && <div className="daylight">{scene}</div>;
  // The child at the window is the last thing to come. Then the light layer goes.
  const end = (e: { animationName: string }) => { if (e.animationName === 'peek') setDusk(false); };
  const settings = <a className="round corner" href={to('settings')} aria-label={`Settings and profile${hasNew(s.labs) ? ', something new' : ''}`}><SettingsIcon />{hasNew(s.labs) && <NewDot />}</a>;
  const band = offline !== null && <div className="offline" role="status"><NoCloudIcon /><p><strong>No connection</strong><span>This is how it was at {offline}</span></p></div>;
  const safe = offline !== null && s.unsent && <p className="quiet safe">Your change is safe here. It goes out by itself later.</p>;
  const next = free ? Array.from({ length: 30 }, (_, i) => s.entries(TODAY + 1 + i)[0]).find(Boolean) : undefined;
  const nothing = (button: boolean) => (
    <div className="free"><p className="big">Nothing planned{dark ? ' for the rest of today' : ' today'}</p>
      {next && <p className="lead">Next up is {[...family.people.map((p) => p.name)].some((n) => next.title.startsWith(n)) ? next.title : lower(next.title)}, {next.day === TODAY + 1 ? 'tomorrow' : `on ${nearDay(next.day, TODAY)}`} at {clock(next.time).shown}.</p>}
      {button && <a className="button second" href={to('add', TODAY)}>Plan something</a>}</div>
  );
  if (wide) {
    const tomorrow = TODAY + 1;
    const asked = family.homes === 2 && request.state === 'pending' && request.first === tomorrow;
    return (
      <main className="split">
        <div className={stage} onAnimationEnd={end}>{wideScene}{day(<WideScene dark={false} label="" at={at} still />)}{words}</div>
        <div className="sheet">
          <div className="sheet-head"><Heading level="h2">{dark ? 'Tonight' : 'Today'}</Heading><a className="pill" href={to('add')}><AddIcon size={20} weight={2.8} />Add</a></div>
          {band}{free ? nothing(false) : <Rows entries={rowsOf(now)} />}{safe}
          <Heading level="h2">{weekdayName(tomorrow)}</Heading>
          <Rows entries={[...rowsOf(s.entries(tomorrow)), ...(asked ? [{ key: 'asked', label: 'Asked', title: `${family.names[request.proposer]} asks to have ${family.child.name}`, note: 'You haven’t answered yet', href: to('calendar', request.first) }] : [])]} />
        </div>
      </main>
    );
  }
  const below_ = <>{band}{free ? nothing(true) : <Rows entries={rowsOf(now)} />}{safe}</>;
  if (tablet) return <main><div className={`${stage} band`} onAnimationEnd={end}>{wideScene}{day(<WideScene dark={false} label="" at={at} centered still />)}{words}{settings}</div><div className="column">{below_}</div></main>;
  return (
    <main className={offline !== null ? 'today cut' : 'today'}>
      <div className={stage} onAnimationEnd={end}>{family.homes === 1 ? <OneHomeScene dark={dark} label={h.label} home={h.home} /> : <TodayScene dark={dark} label={h.label} at={at} wakes={lights} />}{day(<TodayScene dark={false} label="" at={at} still />)}</div>
      {words}
      {settings}
      <div className="under">{below_}</div>
    </main>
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
  const { request } = s.agreement;
  return <p className="quiet">{askEffect(s)} Nothing changes until you answer, and only you and {names[request.proposer]} can decide.</p>;
}
function Choices({ s }: { s: Shared }) {
  return <div className="choices"><button type="button" className="button second" disabled={s.waiting} onClick={() => void s.decide('decline')}>No</button><button type="button" className="button" disabled={s.waiting} onClick={() => void s.decide('accept')}>Yes, that works</button></div>;
}
function Calendar({ s }: { s: Shared }) {
  const { family, agreement, wide, tablet, place } = s;
  const { request, plan } = agreement;
  const pending = family.homes === 2 && request.state === 'pending' && !s.loading;
  const chosen = place.day ?? (pending ? request.first : TODAY);
  const [month, setMonth] = useState<Month>(() => monthOf(place.day === null && pending ? TODAY : chosen));
  const choose = useCallback((d: Day) => { setMonth(monthOf(d)); history.replaceState(null, '', to('calendar', d)); window.dispatchEvent(new HashChangeEvent('hashchange')); }, []);
  const cells = useMemo(() => monthCells(plan, month), [plan, month]);
  const count = (slot: Slot): ReactNode => { if (s.loading) return <Bar w={64} h={11} top={6} />; const n = nights(cells, slot); return n === 1 ? '1 night' : `${n} nights`; };
  const covered = pending && chosen >= request.first && chosen <= request.last;
  const entries = rowsOf(s.entries(chosen));
  const mine = s.asked && chosen >= s.asked.first && chosen <= s.asked.last ? [{ key: 'mine', label: 'Asked', title: `You asked to have ${family.child.name} that night`, note: 'Take it back any time', href: to('ask') }] : [];
  const middle = cells[10]?.day ?? chosen;
  const title = `${weekdayName(chosen)} ${dayNumber(chosen)}`;
  const arrows = <Arrows month={month} show={setMonth} />;
  const keysRow = family.homes === 2 && <div className="keys"><HomeKey s={s} slot="A" note={count('A')} size={wide ? 44 : 36} /><HomeKey s={s} slot="B" note={count('B')} size={wide ? 44 : 36} /></div>;
  const heading = <Heading>{monthName(middle)}{month.year !== monthOf(TODAY).year && <small> {month.year}</small>}</Heading>;
  const grid = s.loading ? <WaitingMonth s={s} month={month} /> : <MonthGrid s={s} month={month} chosen={chosen} choose={choose} />;
  const none = <p className="quiet none">Nothing planned</p>;
  const ask = covered && <section className="ask"><h3>{askTitle(s)}</h3><RequestDays s={s} /><RequestText s={s} /><Choices s={s} /></section>;
  if (wide) {
    return (
      <main className="calendar-wide" aria-busy={s.loading}>
        <div className="month-side"><div className="month-head">{heading}<div className="month-tools">{keysRow}{arrows}</div></div>{grid}</div>
        <aside aria-label={longDay(chosen)}>{s.loading ? <DayBars /> : <><Heading level="h2">{title}</Heading>{entries.length + mine.length ? <Rows entries={[...entries, ...mine]} /> : none}{ask}</>}</aside>
      </main>
    );
  }
  const asked = [...mine, ...(covered && !tablet ? [{ key: 'asked', label: 'Asked', title: `${family.names[request.proposer]} asks to have ${family.child.name} that night`, note: 'You haven’t answered yet', href: to('request') }] : [])];
  return (
    <main className="calendar column" aria-busy={s.loading}>
      <div className="month-head">{heading}{arrows}</div>{keysRow}{grid}
      {s.loading ? <DayBars /> : <><Heading level="h2">{title}</Heading>{entries.length + asked.length ? <Rows entries={[...entries, ...asked]} /> : none}{tablet && ask}</>}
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
const MORE: Readonly<Record<string, string>> = { Health: 'Doctor, medicine and what happened', School: 'Times and what to take along', Sizes: 'Shoes are new since October', Papers: 'Passport, insurance and more' };
function Child({ s }: { s: Shared }) {
  const { family, agreement, dark, wide } = s;
  const { plan } = agreement;
  const here = homeOn(plan, TODAY);
  const move = nextMove(plan, TODAY);
  const where = family.homes === 1 ? 'At home' : `At ${of(family.names[here])}${move ? ` until ${nearDay(move, TODAY)}` : ''}`;
  const from = dark ? '17:30' : '08:10';
  const next = [...s.entries(TODAY).filter((e) => e.time >= from), ...s.entries(TODAY + 1)][0];
  const week = Array.from({ length: 7 }, (_, i) => TODAY + i);
  const pages: Readonly<Record<string, View>> = { Health: 'health', School: 'school', Sizes: 'sizes', Papers: 'papers' };
  const window_ = <ChildWindow dark={dark} label={`${family.child.name} in the window`} />;
  const person = <div><Heading>{family.child.name}</Heading><p>{family.child.age} years old</p><p className="where">{where}</p></div>;
  const body = <>
    <ol className="week">{week.map((d) => <li key={d}><span aria-hidden="true">{shortWeekday(d).slice(0, 1)}</span><span className="sr">{longDay(d)}: </span><Night s={s} d={d} home={homeOn(plan, d)} today={d === TODAY} /></li>)}</ol>
    <a className="button alert" href={to('emergency')}><AddIcon size={20} weight={3.4} />Emergency card</a>
    <ul className="facts">
      {next && <li><a href={to('calendar', next.day)}><span className="name"><strong>Next</strong></span><span>{next.title}, {clock(next.time).shown}</span><NextIcon size={18} /></a></li>}
      {family.child.facts.map((f) => <li key={f.label}><a href={to(pages[f.label] ?? 'child')}><span className="name"><strong>{f.label}</strong>{wide && <small>{MORE[f.label]}</small>}</span><span>{f.value}</span><NextIcon size={18} /></a></li>)}
    </ul>
  </>;
  if (wide) return <main className="split child-wide"><div className="wall">{person}{window_}</div><div className="sheet">{body}</div></main>;
  return <main className="child"><div className="wall"><div className="column">{person}{window_}</div></div><div className="column body">{body}</div></main>;
}
function TodoPage({ s }: { s: Shared }) {
  const { family, agreement, todos, wide } = s;
  const here = homeOn(agreement.plan, TODAY);
  const there: Slot = here === 'A' ? 'B' : 'A';
  const move = nextMove(agreement.plan, TODAY);
  const left = todos.filter((t) => t.mine && t.today && !t.done).length;
  const group = (items: readonly Todo[]) => <ul className="todos">{items.map((t) => (
    <li key={t.id}><button type="button" role="checkbox" aria-checked={t.done} onClick={() => s.toggle(t.id)}><CheckCircle done={t.done} /><span><strong>{called(family, t.title)}</strong><small>{called(family, t.note)}</small></span></button></li>
  ))}</ul>;
  return (
    <main className="todo column">
      <div className="todo-head"><div><Heading>To do</Heading><p className="lead" role="status">{leftToday(left)}</p></div>{wide && <a className="pill" href={to('add')}><AddIcon size={20} weight={2.8} />Add</a>}</div>
      <div className="homes">{family.homes === 1 ? group(todos) : [here, there].map((slot) => (
        <section key={slot} aria-label={`At ${of(family.names[slot])}`}><HomeKey s={s} slot={slot} size={wide ? 132 : 44} note={move ? `${slot === here ? 'Until' : 'From'} ${nearDay(move, TODAY)}` : slot === here ? 'For now' : 'Not planned'} />{group(todos.filter((t) => t.home === slot))}</section>
      ))}</div>
    </main>
  );
}
const TITLES: Record<View, string> = {
  'sign-in': 'Sign in', today: 'Today', calendar: 'Calendar', child: 'Child', 'to-do': 'To do', request: 'Request', lost: 'Answer', add: 'Add an event', ask: 'Ask for nights', requests: 'Requests', agreed: 'Agreed',
  emergency: 'Emergency card', health: 'Health', school: 'School', sizes: 'Sizes', papers: 'Papers', settings: 'Settings', profile: 'Profile', privacy: 'Privacy', ai: 'AI', labs: 'GoreeCloud Labs', support: 'Support', setup: 'Setup',
};
/** The first page comes from the edition. */
const PAGES = {
  today: Today, calendar: Calendar, child: Child, 'to-do': TodoPage, request: RequestPage, lost: Lost, add: AddEvent, ask: AskNights, requests: Requests, agreed: Agreed,
  emergency: Emergency, health: Health, school: School, sizes: Sizes, papers: Papers, settings: Settings, profile: Profile, privacy: Privacy, ai: Ai, labs: LabsPage, support: Support, setup: Setup,
};
/** These fill the window. The second list does so on a phone only. */
const ALONE: readonly View[] = ['sign-in', 'request', 'lost', 'agreed', 'emergency', 'setup'];
const ALONE_SMALL: readonly View[] = ['add', 'ask', 'requests', ...IN_SETTINGS];
/** These need no plans. The emergency card never waits for anything. */
const WITHOUT_PLANS: readonly View[] = ['sign-in', 'setup', 'emergency', ...IN_SETTINGS];
/** To see the drawn request that waits for Jo: `?asked=yes`. */
const ASKED: Exception = { first: Date.UTC(2027, 0, 15) / 86_400_000, last: Date.UTC(2027, 0, 16) / 86_400_000, slot: 'A' };
/** To see a request end, because a yes to the other one is for the same night: `?asked=same`. */
const SAME: Exception = { first: TODAY + 1, last: TODAY + 2, slot: 'A' };

export function App({ edition }: { edition: Edition }) {
  const { options } = edition;
  const [family, setFamily] = useState<Family>(() => ({ ...(options.get('family') === 'one' ? ONE_HOME : TWO_HOMES), ...(options.get('today') === 'free' ? { free: true } : {}) }));
  const [answers] = useState(() => new DemoAnswers(family.you, options.get('answer') === 'lost'));
  const [agreement, setAgreement] = useState(() => answers.current());
  const [place, setPlace] = useState(readPlace);
  const [done, setDone] = useState<Readonly<Record<string, boolean>>>({});
  const [added, setAdded] = useState<readonly Added[]>([]);
  const [asked, setAsked] = useState<Exception | null>(() => (family.homes === 1 ? null : ({ yes: ASKED, same: SAME })[options.get('asked') ?? ''] ?? null));
  const [ended, setEnded] = useState<Exception | null>(null);
  const [draft, setDraft] = useState<Draft>(() => ({ ...DRAFT, homes: family.homes }));
  const [saved, setSaved] = useState<Draft>(draft);
  const [labs, setLabs] = useState(() => startLabs(options.get('labs') === 'ideas' ? EXAMPLES : IDEAS));
  const [tip, setTip] = useState<number | null>(null);
  const [message, setMessage] = useState({ text: '', done: false });
  const say = useCallback((text: string, done = false) => setMessage({ text, done }), []);
  const [waiting, setWaiting] = useState(false);
  const [sent, setSent] = useState('answer');
  const offline = useOffline();
  // Without a connection, what is kept on this device is shown, and the page says how old it is.
  const arrival = useArrival(edition.plans, offline !== null);
  const loading = arrival.now.is === 'waiting' && offline === null;
  const silent = arrival.now.is === 'silent' && offline === null ? arrival.now : null;
  const dark = useMedia('(prefers-color-scheme: dark)');
  const wide = useMedia('(min-width: 68.75em)');
  const tablet = useMedia('(min-width: 37.5em)') && !wide;
  const frame = useRef<HTMLDivElement>(null);
  const shown = useRef<string | null>(null);
  const todos = useMemo(() => TODOS.filter((t) => family.homes === 2 || t.home === 'A').map((t) => ({ ...t, done: done[t.id] ?? t.done })), [family.homes, done]);
  const unsent = added.some((e) => e.unsent);

  useEffect(() => { const read = () => setPlace(readPlace()); addEventListener('hashchange', read); return () => removeEventListener('hashchange', read); }, []);
  const spot = place.view === 'setup' ? `setup ${place.step}` : place.view;
  useEffect(() => {
    document.title = place.view === 'sign-in' ? edition.title : `${place.view === 'child' ? family.child.name : TITLES[place.view]} – ${edition.name}`;
    if (shown.current !== null && shown.current !== spot) { scrollTo(0, 0); frame.current?.querySelector('h1')?.focus({ preventScroll: true }); }
    shown.current = spot;
  }, [place.view, spot, family, edition]);
  useEffect(() => { if (!message.text) return; const t = setTimeout(() => say(''), 5000); return () => clearTimeout(t); }, [message, say]);
  useEffect(() => {
    if (offline !== null || !unsent) return;
    setAdded((all) => all.map((e) => ({ ...e, unsent: false })));
    say('Connected again. Your change went out');
  }, [offline, unsent, say]);

  // Signing in starts the first steps. Settings opens single pages, and forgets what was not saved.
  const starts = place.view === 'sign-in';
  useEffect(() => { if (place.view === 'labs') setLabs(look); }, [place.view]);
  const inSettings = IN_SETTINGS.includes(place.view);
  useEffect(() => { if (starts || inSettings) setDraft({ ...saved, first: starts }); }, [starts, inSettings, saved]);

  const settle = (outcome: 'done' | 'refused' | 'unsure') => {
    if (outcome === 'unsure') { go('lost'); return; }
    const now = answers.current();
    setAgreement(now);
    const { request } = now;
    if (outcome === 'done' && request.state === 'accepted') {
      if (asked && endsWith(asked, request)) { setAsked(null); setEnded(asked); say(`Your request for ${nightsText(asked.first, asked.last).replace(/^(on|from) /, '')} ended, because ${of(family.child.name)} nights changed`); }
      go('agreed'); return;
    }
    say(outcome === 'refused' ? 'This can’t be answered any more' : `Nothing changes. ${family.names[request.proposer]} can see your answer`);
    go('calendar', request.first);
  };
  const run = async (work: () => Promise<'done' | 'refused' | 'unsure'>) => {
    if (offline !== null) { say('Answering needs a connection'); return; }
    setWaiting(true);
    try { settle(await work()); } catch { settle('unsure'); } finally { setWaiting(false); }
  };
  const finish: Shared['finish'] = (how, names) => {
    const all = { ...draft, ...names };
    setDraft({ ...all, first: false }); setSaved({ ...all, first: false });
    if (how !== 'people' || draft.first || all.homes !== family.homes) {
      answers.restart(planFrom(all));
      setAgreement(answers.current()); setAsked(null); setEnded(null); setAdded([]);
      setFamily({ ...familyFrom(all), fresh: true });
    } else setFamily({ ...familyFrom(all), ...(family.fresh ? { fresh: true } : {}), ...(family.free ? { free: true } : {}) });
    if (draft.first) setTip(0);
    say(how === 'send' ? `${all.other} said yes. Made-up people are quick` : how === 'later' ? `Not sent. These nights are your idea until ${all.other} says yes` : draft.first ? '' : 'Saved');
    go(draft.first ? 'today' : 'settings');
  };
  const s: Shared = {
    family, agreement, dark, wide, tablet, place, todos, waiting, sent, offline, unsent, asked, ended, draft, finish, say, loading, fresh: arrival.fresh, silent, tryNow: arrival.tryNow, note: edition.note, labs, setLabs,
    entries: (d: Day): Entry[] => entriesOn(family, d, added), add: (e) => setAdded((all) => [...all, e]),
    ask: setAsked, takeBack: () => setAsked(null), change: (d) => setDraft((now) => ({ ...now, ...d })),
    toggle: (id) => setDone((all) => ({ ...all, [id]: !(all[id] ?? TODOS.find((t) => t.id === id)?.done) })),
    decide: (d) => { setSent(d === 'accept' ? 'yes' : 'no'); return run(() => answers.answer(d)); }, lookAgain: () => run(() => answers.look()),
    showTips: () => { setTip(0); say(''); go('today'); },
  };
  const two = family.homes === 2;
  const pending = agreement.request.state === 'pending' && two;
  // With enough room, and once it is answered, a request is part of the calendar.
  const view: View = (place.view === 'request' && (!pending || wide || tablet)) || (place.view === 'agreed' && agreement.request.state !== 'accepted') || (!two && ['ask', 'requests', 'agreed', 'lost'].includes(place.view)) ? 'calendar' : place.view;
  const needs = !WITHOUT_PLANS.includes(view);
  const nobody = silent !== null && needs;
  // The calendar waits in its own way, and something can be added at any time. Every other page waits with the houses.
  const waits = loading && needs && view !== 'calendar' && view !== 'add';
  const Page = nobody ? NoAnswer : waits ? WaitingToday : view === 'sign-in' ? edition.Start : PAGES[view];
  const bare = nobody ? !wide : waits ? false : ALONE.includes(view) || (!wide && ALONE_SMALL.includes(view));
  const now = tip === null ? undefined : tipsFor(s)[tip];
  return (<>
    {view !== 'sign-in' && edition.strip}
    <div ref={frame} className={`app ${dark ? 'dark' : 'light'} ${wide && !bare ? 'with-side' : ''} ${bare ? '' : 'with-nav'} at-${view}`}>
      {!bare && <a className="skip" href="#content" onClick={(e) => { e.preventDefault(); frame.current?.querySelector('h1')?.focus(); }}>Skip to content</a>}
      <Page s={s} />
      {now && tip !== null && now.view === view && !waits && !nobody && !loading && <TipBubble key={tip} s={s} tip={now} at={tip} frame={frame} stop={() => setTip(null)} next={() => { const then = tipsFor(s)[tip + 1]; setTip(tip + 1); say(''); if (then) go(then.view); }} />}
      {!bare && <Nav s={s} />}
      <SelectionMenu frame={frame} say={say} />
      <p className={`message${message.text ? ' shown' : ''}${message.done ? ' done' : ''}`} role="status">{message.done && <DoneIcon />}<span>{message.text}</span></p>
    </div>
  </>);
}
