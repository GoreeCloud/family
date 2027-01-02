// SPDX-License-Identifier: AGPL-3.0-or-later
// The first steps: homes, people, nights, and the other parent's yes. Settings opens single steps again.
import { useRef, type FormEvent } from 'react';
import { NAME_LENGTH, type Draft } from './demo.ts';
import { AddIcon } from './icons.tsx';
import { Heading, nightClass, Note, to, toSetup, type Shared } from './parts.tsx';
import { day, PATTERNS, type Slot } from './plan.ts';
import { HomesPicture, HouseKey, LetterScene, Person } from './scene.tsx';
import { dayNumber, longDay, of } from './words.ts';

const Tick = () => <svg className="tick" aria-hidden="true" width="34" height="34" viewBox="0 0 34 34"><circle cx="17" cy="17" r="17" /><path d="M10 17.500l5 5l9-10" /></svg>;
const next = (step: number) => { location.hash = toSetup(step); };
interface StepProps { s: Shared; total: number }
/** Only a first setup has steps. A single page from Settings has none. */
const Steps = ({ s, n, total }: StepProps & { n: number }) => (s.draft.first ? <div className="steps" role="img" aria-label={`Step ${n} of ${total}`}>{Array.from({ length: total }, (_, i) => <i key={i} className={i < n ? 'done' : undefined} />)}</div> : null);
const Back = ({ s, step }: { s: Shared; step: number }) => <a className="button bare" href={s.draft.first ? toSetup(step) : to('settings')}>Back</a>;

function Homes({ s, total }: StepProps) {
  const { draft, change } = s;
  const home = (n: 1 | 2, label: string) => (
    <button type="button" role="radio" aria-checked={draft.homes === n} className={`home-choice ${n === 1 ? 'one' : 'two'}`} onClick={() => change({ homes: n })}><HomesPicture dark={s.dark} two={n === 2} /><strong>{label}</strong>{draft.homes === n && <Tick />}</button>
  );
  return (
    <main className="full setup">
      <Steps s={s} n={1} total={total} /><div className="column"><Heading>Where does your child sleep?</Heading><p className="lead">You can change this later.</p></div>
      <div className="home-choices" role="radiogroup" aria-label="Where does your child sleep?">{home(1, 'In one home')}{home(2, 'In two homes')}</div>
      <div className="foot column"><button type="button" className="button" onClick={() => next(2)}>Go on</button></div>
    </main>
  );
}
function People({ s, total }: StepProps) {
  const { draft, change, finish } = s;
  const form = useRef<HTMLFormElement>(null);
  const two = draft.homes === 2;
  const rows = [['child', 'Child'], ['you', two ? 'You, at the first home' : 'You'], ['other', two ? 'Parent at the second home' : 'Parent']] as const;
  const save = (e: FormEvent) => {
    e.preventDefault();
    const names = rows.map(([key]) => draft[key].trim().replace(/\s+/g, ' '));
    const wrong = names.findIndex((n, i) => !n || names.findIndex((m) => m.toLowerCase() === n.toLowerCase()) < i);
    if (wrong >= 0) { s.say(names[wrong] ? 'Two people have the same name' : 'A name is missing'); form.current?.querySelectorAll('input')[wrong]?.focus(); return; }
    const [child = '', you = '', other = ''] = names;
    change({ child, you, other });
    if (!draft.first || !two) finish('people', { child, you, other }); else next(3);
  };
  return (
    <main className="full setup">
      <Steps s={s} n={2} total={total} />
      <form className="column" ref={form} onSubmit={save} noValidate>
        <Heading>Who is in your family?</Heading><p className="lead">Names are enough. Birthdays and photos can wait.</p>
        <ul className="names">{rows.map(([key, role]) => <li key={key}><Person dark={s.dark} size={62} child={key === 'child'} /><label><span>{role}</span><input value={draft[key]} maxLength={NAME_LENGTH} autoComplete="off" onChange={(e) => change({ [key]: e.target.value } as Partial<Draft>)} /></label></li>)}</ul>
        <button type="button" className="more" onClick={() => s.say('Adding more people comes next')}><AddIcon size={22} weight={2.8} />Someone else</button>
        <div className="foot"><Note s={s} /><button type="submit" className="button">{!draft.first ? 'Save' : two ? 'Go on' : 'Start'}</button><Back s={s} step={1} /></div>
      </form>
    </main>
  );
}
const TWO_WEEKS = day('2027-01-04');
const PATTERN_NAMES = [['week', 'Week by week'], ['twoTwoThree', 'Two, two, three'], ['weekend', 'Every other weekend'], ['own', 'Paint my own']] as const;
const Strip = ({ text }: { text: string }) => <span className="strip" aria-hidden="true">{[...text].map((c, i) => <i key={i} className={c === 'A' ? 'first' : 'other'} />)}</span>;
function Nights({ s, total }: StepProps) {
  const { draft, change } = s;
  const own = draft.pattern === 'own';
  const text = draft.pattern === 'own' ? draft.own : PATTERNS[draft.pattern];
  const name = (slot: string) => of(slot === 'A' ? draft.you : draft.other);
  const count = (slot: Slot) => { const n = [...text].filter((c) => c === slot).length; return n === 1 ? '1 night' : `${n} nights`; };
  const paint = (i: number) => change({ own: `${text.slice(0, i)}${text[i] === 'A' ? 'B' : 'A'}${text.slice(i + 1)}` });
  return (
    <main className="full setup">
      <Steps s={s} n={3} total={total} />
      <div className="column">
        <Heading>How do the nights go?</Heading>
        <div className="month two-weeks" role="group" aria-label="Two weeks">
          {['M', 'T', 'W', 'T', 'F', 'S', 'S'].map((x, i) => <span key={i} className="weekday" aria-hidden="true">{x}</span>)}
          {[...text].map((c, i) => {
            const d = TWO_WEEKS + i;
            const label = `${longDay(d)}, at ${name(c)}`;
            return own ? <button key={i} type="button" className={nightClass(c === 'A')} aria-label={label} onClick={() => paint(i)}>{dayNumber(d)}</button> : <span key={i} className={nightClass(c === 'A')}><span aria-hidden="true">{dayNumber(d)}</span><span className="sr">{label}</span></span>;
          })}
        </div>
        <div className="keys">{(['A', 'B'] as const).map((slot) => <div key={slot} className="key"><HouseKey dark={s.dark} second={slot === 'B'} size={36} /><span><strong>At {name(slot)}</strong><small>{count(slot)}</small></span></div>)}</div>
        {own && <p className="quiet" role="status">Tap a night to move it to the other home. The two weeks repeat.</p>}
        <div className="patterns" role="radiogroup" aria-label="How do the nights go?">{PATTERN_NAMES.map(([key, label]) => (
          <button key={key} type="button" role="radio" aria-checked={draft.pattern === key} onClick={() => change({ pattern: key })}>
            {draft.pattern === key ? <Tick /> : <i className="blank" aria-hidden="true" />}<strong>{label}</strong><Strip text={key === 'own' ? (own ? text : 'ABBABAABABBABA') : PATTERNS[key]} /></button>
        ))}</div>
      </div>
      <div className="foot column"><button type="button" className="button" onClick={() => next(4)}>Go on</button><Back s={s} step={2} /></div>
    </main>
  );
}
function Together({ s, total }: StepProps) {
  const { draft, finish } = s;
  const jo = draft.other.trim();
  return (
    <main className="full setup together">
      <div className="wideband"><LetterScene dark={s.dark} label={`A letter goes along the path from your home to ${of(jo)} home`} /></div><Steps s={s} n={4} total={total} />
      <div className="column"><Heading>Now {jo} says yes</Heading>
        <p className="lead">{jo} gets the same nights to look at. Your plan starts when both of you agree. Until then you can already use everything else.</p>
        <p className="quiet">{jo} needs an account first. The person who runs your server makes it.</p></div>
      <div className="foot column"><button type="button" className="button" onClick={() => finish('send')}>Send it to {jo}</button><button type="button" className="button bare" onClick={() => finish('later')}>Not now</button></div>
    </main>
  );
}
const STEPS = [Homes, People, Nights, Together];
export function Setup({ s }: { s: Shared }) {
  const one = s.draft.homes === 1;
  const step = one ? Math.min(s.place.step, 2) : s.place.step;
  const Step = STEPS[step - 1] ?? Homes;
  return <Step key={step} s={s} total={one ? 2 : 4} />;
}
