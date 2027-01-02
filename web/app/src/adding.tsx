// SPDX-License-Identifier: AGPL-3.0-or-later
// Adding an event, asking for nights, and what became of a request.
import { useId, useRef, useState, type FormEvent, type ReactNode } from 'react';
import { EARLIER, she, TODAY } from './demo.ts';
import { CloseIcon, NextIcon } from './icons.tsx';
import { Arrows, EARLIEST, Facts, go, Heading, LATEST, MonthGrid, nightClass, Note, order, Top, to, type Shared, type View } from './parts.tsx';
import { canAsk, effect, homeOn, monthOf, pick, type Day, type Month, type Slot } from './plan.ts';
import { HouseKey, Person, WalkScene } from './scene.tsx';
import { clock, dayNumber, longDate, monthName, nearDay, nightsText, of, shortDate, weekdayName } from './words.ts';

export const TITLE_LENGTH = 60;
const other = (slot: Slot): Slot => (slot === 'A' ? 'B' : 'A');
const later = (d: Day | null): Day => (d !== null && d >= TODAY ? d : TODAY);

function Kinds({ s, on }: { s: Shared; on: View }) {
  const day = s.place.day ?? undefined;
  return (
    <div className="kinds">
      <a className="round" href={to('today')} aria-label="Close"><CloseIcon /></a>
      <nav aria-label="What to add">
        <a href={to('add', day)} aria-current={on === 'add' ? 'page' : undefined}>Event</a>
        <button type="button" onClick={() => s.say('Adding to dos comes next')}>To do</button>
        {s.family.homes === 2 && <a href={to('ask', day)} aria-current={on === 'ask' ? 'page' : undefined}>Nights</a>}
      </nav>
    </div>
  );
}
function PickMonth({ s, chosen, choose, move, picked, allowed, children }: { s: Shared; chosen: Day; choose: (d: Day) => void; move?: (d: Day) => void; picked: (d: Day) => boolean; allowed: (d: Day) => boolean; children?: ReactNode }) {
  const [month, setMonth] = useState<Month>(() => monthOf(chosen));
  const show = (d: Day) => { if (order(monthOf(d)) >= order(EARLIEST) && order(monthOf(d)) <= order(LATEST)) setMonth(monthOf(d)); };
  const middle = Date.UTC(month.year, month.month - 1, 15) / 86_400_000;
  return (
    <div className="pick">
      <div className="month-head"><h2>{monthName(middle)}{month.year !== monthOf(TODAY).year && month.month !== 1 && <small> {month.year}</small>}</h2><Arrows month={month} show={setMonth} /></div>
      <MonthGrid s={s} month={month} chosen={chosen} choose={choose} move={(d) => { show(d); (move ?? choose)(d); }} picked={picked} allowed={allowed} />{children}
    </div>
  );
}

const AGAIN = ['Only once', 'Every week'] as const;
const TELL = ['The evening before', 'An hour before', 'Not at all'] as const;
type Part = 'day' | 'time' | 'who';
export function AddEvent({ s }: { s: Shared }) {
  const { family } = s;
  const people = [...family.people.map((p) => p.name).filter((n) => n !== family.child.name), 'Grandma'];
  const [part, setPart] = useState<Part>('who');
  const [writing, setWriting] = useState(false);
  const [what, setWhat] = useState('');
  const [when, setWhen] = useState<Day>(() => later(s.place.day));
  const [time, setTime] = useState('09:00');
  const [who, setWho] = useState<string | null>(people[0] ?? null);
  const [again, setAgain] = useState(0);
  const [tell, setTell] = useState(0);
  const field = useRef<HTMLInputElement>(null);
  const id = useId();
  const near = when === TODAY ? 'today' : when === TODAY + 1 ? 'tomorrow' : when - TODAY < 7 ? weekdayName(when) : longDate(when);
  const chip = (p: Part, words: string, label: string) => (
    <button type="button" className="chip" aria-pressed={part === p} onClick={() => { setPart(p); setWriting(false); }}><span className="sr">{label}: </span>{words}</button>
  );
  // Written where it stands. It stays open while its menu is used.
  const left = () => setTimeout(() => { if (document.activeElement !== field.current && !document.querySelector('.selection')) setWriting(false); });
  const subject = writing
    ? <span className="chip writing"><span aria-hidden="true">{what || 'something'}</span><input ref={field} value={what} aria-label={`What ${family.child.name} has`} maxLength={TITLE_LENGTH} size={1} autoComplete="off" enterKeyHint="done" placeholder="something" autoFocus onChange={(e) => setWhat(e.target.value)} onBlur={left} /></span>
    : <button type="button" className="chip" onClick={() => setWriting(true)}><span className="sr">What: </span>{what.trim() || 'something'}</button>;
  const save = (e: FormEvent) => {
    e.preventDefault();
    const title = what.trim().replace(/\s+/g, ' ');
    if (!title) { setWriting(true); s.say(`Write what ${family.child.name} has first`); requestAnimationFrame(() => field.current?.focus()); return; }
    s.add({ day: when, time, title: title.charAt(0).toUpperCase() + title.slice(1), along: who ?? '', weekly: again === 1, unsent: s.offline !== null });
    s.say(s.offline === null ? `${title.charAt(0).toUpperCase()}${title.slice(1)} is in the calendar` : 'Safe here. It goes out by itself later');
    go('calendar', when);
  };
  return (
    <main className="full adding column">
      <Kinds s={s} on="add" />
      <form onSubmit={save}>
        <Heading className="sr">Add an event</Heading>
        <p className="sentence">{family.child.name} has {subject} {near.startsWith('to') ? '' : 'on '}{chip('day', near, 'Day')} at {chip('time', clock(time).shown, 'Time')} {who ? <>with {chip('who', who, 'Who goes along')}</> : chip('who', 'alone', 'Who goes along')}</p>
        <div className="editor">
          {part === 'day' && <PickMonth s={s} chosen={when} choose={setWhen} picked={(d) => d === when} allowed={(d) => d >= TODAY} />}
          {part === 'time' && <><label htmlFor={id}>What time?</label><input id={id} className="field" type="time" value={time} required onChange={(e) => { if (e.target.value) setTime(e.target.value); }} /></>}
          {part === 'who' && <fieldset><legend>Who goes along?</legend><div className="people">{people.map((name) => (
            <button key={name} type="button" aria-pressed={who === name} onClick={() => setWho(who === name ? null : name)}><Person dark={s.dark} size={84} on={who === name} />{name}</button>
          ))}</div></fieldset>}
        </div>
        <Facts items={[{ label: 'Again', value: AGAIN[again] ?? '', press: () => setAgain((again + 1) % AGAIN.length) }, { label: 'Tell us', value: TELL[tell] ?? '', press: () => setTell((tell + 1) % TELL.length) }]} />
        <div className="foot"><Note s={s} /><button className="button" type="submit">Add it</button></div>
      </form>
    </main>
  );
}

export function AskNights({ s }: { s: Shared }) {
  const { family, agreement, asked } = s;
  const you = family.you;
  const they = family.names[other(you)];
  const may = (d: Day) => canAsk(agreement.plan, you, d, TODAY) && order(monthOf(d)) <= order(LATEST);
  const [run, setRun] = useState<{ first: Day; last: Day } | null>(asked);
  const [at, setAt] = useState<Day>(() => asked?.first ?? later(s.place.day));
  const [seen, setSeen] = useState(asked);
  if (seen !== asked) { setSeen(asked); setRun(asked); }
  const nights = run && nightsText(run.first, run.last);
  return (
    <main className="full asking column">
      <Kinds s={s} on="ask" />
      <Heading>{asked ? `You asked ${they} for these nights` : 'Which nights would you like?'}</Heading>
      <PickMonth s={s} chosen={at} move={setAt} choose={(d) => { setAt(d); setRun(pick(run, d)); }} picked={(d) => run !== null && d >= run.first && d <= run.last} allowed={(d) => !asked && may(d)} />
      <div className="outcome"><HouseKey dark={s.dark} second={you === 'B'} size={52} /><p role="status">{run
        ? <><strong>{family.child.name} would be at {of(family.names[you])} {nights}.</strong><span>Nothing changes until {they} says yes.</span></>
        : <><strong>Tap the nights at {of(they)}.</strong><span>Your own nights are already yours.</span></>}</p></div>
      <div className="foot">{asked
        ? <button type="button" className="button second" onClick={() => { s.takeBack(); s.say(`Taken back. ${they} no longer sees it`); go('requests'); }}>Take it back</button>
        : <button type="button" className="button" disabled={!run} onClick={() => {
          if (!run) return;
          if (s.offline !== null) { s.say('Asking needs a connection'); return; }
          s.ask({ ...run, slot: you }); go('requests');
        }}>Ask {they}</button>}</div>
    </main>
  );
}

function Request({ nights, title, note, href }: { nights: readonly { day: Day; home: Slot }[]; title: string; note: string; href: string }) {
  return (
    <li><a href={href}><span className="nights" aria-hidden="true">{nights.slice(0, 2).map((n) => <span key={n.day} className={nightClass(n.home === 'A')}>{dayNumber(n.day)}</span>)}{nights.length > 2 && <b>+{nights.length - 2}</b>}</span>
      <span className="name"><strong>{title}</strong><small>{note}</small></span><NextIcon size={18} /></a></li>
  );
}
const span = (first: Day, last: Day, home: Slot) => Array.from({ length: last - first + 1 }, (_, i) => ({ day: first + i, home }));
export function Requests({ s }: { s: Shared }) {
  const { family, agreement, asked, ended } = s;
  const { request } = agreement;
  const them = family.names[request.proposer];
  const pending = request.state === 'pending';
  const answered = request.state === 'accepted' || request.state === 'declined';
  const title = request.first === request.last ? `${nearDay(request.first, TODAY)} night` : nightsText(request.first, request.last).replace(/^(on|from) /, '');
  const earlier = family.fresh ? [] : EARLIER;
  return (
    <main className="requests column">
      <Top title="Requests" back={to('calendar')} />
      {pending && <section><h2>Waiting for you</h2><ul><Request nights={span(request.first, request.last, other(request.slot))} title={`${them} asks for ${title}`} note="Sent this morning" href={s.wide || s.tablet ? to('calendar', request.first) : to('request')} /></ul></section>}
      {asked && <section><h2>Waiting for {family.names[other(family.you)]}</h2><ul><Request nights={span(asked.first, asked.last, other(asked.slot))} title={`You asked for ${nightsText(asked.first, asked.last).replace(/^(on|from) /, '')}`} note="Take it back any time" href={to('ask')} /></ul></section>}
      {!pending && !asked && <p className="quiet none">Nothing is waiting for an answer</p>}
      {(answered || ended || earlier.length > 0) && <section><h2>Earlier</h2><ul>
        {answered && <Request nights={span(request.first, request.last, request.state === 'accepted' ? request.slot : other(request.slot)).slice(0, 1)} title={request.state === 'accepted' ? 'You said yes' : 'You said no'} note={`${shortDate(request.first)}, ${request.state === 'accepted' ? `now at ${of(them)}` : `stays at ${of(family.names[other(request.slot)])}`}`} href={to('calendar', request.first)} />}
        {ended && <Request nights={span(ended.first, ended.last, homeOn(agreement.plan, ended.last))} title="Your request ended" note={`${nightsText(ended.first, ended.last).replace(/^(on|from) /, '')}, after your yes to ${them}`} href={to('calendar', ended.first)} />}
        {earlier.map((e) => <Request key={e.day} nights={[{ day: e.day, home: e.home }]} title={e.title} note={e.note} href={to('calendar', e.day)} />)}
      </ul></section>}
    </main>
  );
}
/** After a yes. The scene helps to see what changed; the button works from the first moment. */
export function Agreed({ s }: { s: Shared }) {
  const { family, agreement: { request } } = s;
  const here = family.names[other(request.slot)];
  const there = family.names[request.slot];
  const when = request.first === request.last ? `on ${nearDay(request.first, TODAY)} night` : nightsText(request.first, request.last);
  return (
    <main className="full agreed">
      <div className="wideband"><WalkScene dark={s.dark} label={`${family.child.name} walks from ${of(here)} house to ${of(there)}. The light goes out behind and comes on at ${of(there)}.`} /></div>
      <div className="over"><Heading>Agreed</Heading><p>{family.child.name} is at {of(there)} {when}</p></div>
      <div className="foot"><a className="button" href={to('calendar', request.first)}>Good</a></div>
    </main>
  );
}
export const askEffect = (s: Shared): string => effect(s.agreement.plan, s.agreement.request, she(s.family));
