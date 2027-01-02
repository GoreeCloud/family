// SPDX-License-Identifier: AGPL-3.0-or-later
// What is shown while the plans are on their way, and when nobody answers.
import { useEffect, useState } from 'react';
import { TODAY } from './demo.ts';
import { AddIcon, SettingsIcon } from './icons.tsx';
import { Facts, Heading, to, type Shared } from './parts.tsx';
import { monthCells, type Month } from './plan.ts';
import { OneHomeScene, TodayScene, WideScene, type Unknown } from './scene.tsx';
import { since, until } from './waiting.ts';
import { clock, monthName, weekdayName } from './words.ts';

/** A place for words that are not here yet. Sizes are those of the drawings, and grow with the text. */
export const Bar = ({ w, h, top = 0 }: { w: number; h: number; top?: number }) => <i className="bone" aria-hidden="true" style={{ width: `${w / 16}rem`, height: `${h / 16}rem`, marginTop: `${top / 16}rem` }} />;
const TODAY_ROWS = [[38, 118, 86], [38, 92, 104], [38, 134, 90]] as const;
const NEXT_ROWS = [[44, 168, 88], [44, 150, 74], [44, 142, 132]] as const;
const DAY_ROWS = [[44, 168, 88], [44, 214, 142]] as const;
function Bars({ rows }: { rows: readonly (readonly [number, number, number])[] }) {
  return <ul className="rows bars" aria-hidden="true">{rows.map(([when, what, note], i) => <li key={i} className="row"><span className="when"><Bar w={when} h={12} /></span><span className="breathes" style={{ animationDelay: `${i * 0.35}s` }}><Bar w={what} h={15} /><Bar w={note} h={11} top={10} /></span></li>)}</ul>;
}
export const DayBars = () => <div className="day-bars"><Bar w={112} h={18} /><Bars rows={DAY_ROWS} /></div>;
/** The month and its numbers are known. The light goes from night to night. */
export function WaitingMonth({ s, month }: { s: Shared; month: Month }) {
  const cells = monthCells(s.agreement.plan, month);
  return (
    <div className="month looking" role="img" aria-label={`${monthName(cells[10]?.day ?? TODAY)} ${month.year}. Loading, so it is not known yet who has which night.`}>
      {['S', 'M', 'T', 'W', 'T', 'F', 'S'].map((x, i) => <span key={i} className="weekday">{x}</span>)}
      {cells.map((c, i) => <span key={c.day} className="night unknown"><i style={{ animationDelay: `${(i * 0.09).toFixed(2)}s` }} /><b>{c.number}</b></span>)}
    </div>
  );
}
const SettingsLink = () => <a className="round corner" href={to('settings')} aria-label="Settings and profile"><SettingsIcon /></a>;
const moment = (dark: boolean) => `${weekdayName(TODAY)} ${dark ? 'evening' : 'morning'}`;
function Houses({ s, label, unknown }: { s: Shared; label: string; unknown: Unknown }) {
  const one = s.family.homes === 1 ? s.family.people.map(() => false) : undefined;
  if (s.wide || s.tablet) return <WideScene dark={s.dark} label={label} centered={s.tablet} home={one} unknown={unknown} />;
  return one ? <OneHomeScene dark={s.dark} label={label} home={one} /> : <TodayScene dark={s.dark} label={label} at="A" unknown={unknown} />;
}
export function WaitingToday({ s }: { s: Shared }) {
  const one = s.family.homes === 1;
  const scene = <Houses s={s} unknown="seeks" label={one ? 'Loading. The windows are still dark.' : 'Loading. A small light walks from house to house and looks who is home.'} />;
  const words = <div className="over"><p>{moment(s.dark)}</p><Heading className="sr">Looking who is home</Heading><div className="breathes">{s.wide ? <><Bar w={400} h={48} top={18} /><Bar w={262} h={18} top={20} /></> : <><Bar w={258} h={34} top={9} /><Bar w={188} h={15} top={13} /></>}</div></div>;
  if (s.wide) {
    return (
      <main className="split" aria-busy="true"><div className="stage">{scene}{words}</div>
        <div className="sheet"><div className="sheet-head"><Heading level="h2">{s.dark ? 'Tonight' : 'Today'}</Heading><a className="pill" href={to('add')}><AddIcon size={20} weight={2.8} />Add</a></div><Bars rows={TODAY_ROWS} />
          <Heading level="h2">{weekdayName(TODAY + 1)}</Heading><Bars rows={NEXT_ROWS} /></div></main>
    );
  }
  if (s.tablet) return <main aria-busy="true"><div className="stage band">{scene}{words}<SettingsLink /></div><div className="column"><Bars rows={TODAY_ROWS} /></div></main>;
  return <main className="today" aria-busy="true"><div className="stage">{scene}</div>{words}<SettingsLink /><div className="under"><Bars rows={TODAY_ROWS} /></div></main>;
}
/** Only what was checked is said: that the connection works, and when Family asked. */
export function NoAnswer({ s }: { s: Shared }) {
  const [at, setAt] = useState(() => Date.now());
  useEffect(() => { const t = setInterval(() => setAt(Date.now()), 1000); return () => clearInterval(t); }, []);
  const { silent } = s;
  if (!silent) return null;
  const last = new Date(silent.last);
  const time = clock(`${last.getHours()}:${String(last.getMinutes()).padStart(2, '0')}`).shown;
  const scene = <Houses s={s} unknown="dark" label={s.family.homes === 1 ? 'The house is dark.' : 'Both houses are dark.'} />;
  const words = <div className="over"><p>{moment(s.dark)}</p><Heading>No answer yet</Heading><p>{silent.works && 'Your connection works. '}The server that holds your family’s plans does not answer.</p></div>;
  const facts = <><Facts items={[{ label: 'Last try', value: `${time}, ${since(silent.last, at)}` }, { label: 'Next try', value: until(silent, at) }]} /><p className="quiet">Nothing is lost. If this goes on, tell the person who runs your family’s server.</p></>;
  const button = <button type="button" className="button" disabled={silent.trying} onClick={s.tryNow}>Try now</button>;
  if (s.wide) return <main className="split silent"><div className="stage">{scene}{words}</div><div className="sheet">{facts}{button}</div></main>;
  if (s.tablet) return <main className="silent"><div className="stage band">{scene}{words}<SettingsLink /></div><div className="column">{facts}{button}</div></main>;
  return <main className="today silent"><div className="stage">{scene}</div>{words}<SettingsLink /><div className="under">{facts}</div><div className="foot">{button}</div></main>;
}
