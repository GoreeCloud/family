// SPDX-License-Identifier: AGPL-3.0-or-later
// GoreeCloud Labs: new ideas that a person turns on, each one by itself.
import { useId } from 'react';
import { BackIcon } from './icons.tsx';
import { allOff, turn } from './ideas.ts';
import { Heading, to, type Shared } from './parts.tsx';
import { LabsPicture, LabsScene } from './scene.tsx';
import { Pane } from './settings.tsx';

function Toggle({ name, note, quiet, on, press }: { name: string; note: string; quiet?: boolean; on: boolean; press: () => void }) {
  const id = useId();
  return <button type="button" role="switch" aria-checked={on} aria-labelledby={id} aria-describedby={`${id}n`} onClick={press}><span className="name"><strong id={id}>{name}</strong><small id={`${id}n`} className={quiet ? undefined : 'does'}>{note}</small></span><i className="switch" aria-hidden="true" /></button>;
}
export function LabsPage({ s }: { s: Shared }) {
  const { labs, setLabs, family } = s;
  const some = labs.ideas.length > 0;
  const label = `A small house that is still being built${some ? ', with a light in its first window' : ''}`;
  const other = family.names[family.you === 'A' ? 'B' : 'A'];
  const body = some ? <>
    <p className="quiet only">Only for you. {family.homes === 2 ? `${other} sees` : 'The others see'} no difference. Turning one off puts everything back.</p>
    <ul className="switches ideas">{labs.ideas.map((i) => (
      <li key={i.id}><Toggle name={i.name} note={i.does.replace('{child}', () => family.child.name)} on={labs.on.has(i.id)} press={() => { setLabs(turn(labs, i.id)); s.say('This idea is only an example, so nothing changes'); }} />
        <div><p className="quiet">{i.risk} {i.sends}</p><a href={to('support')} aria-label={`Tell us about ${i.name}`}>Tell us</a></div></li>
    ))}</ul>
    <button type="button" className="button second" disabled={labs.on.size === 0} onClick={() => { setLabs(allOff(labs)); s.say('All of them are off'); }}>Turn all of them off</button>
  </> : <>
    <p className="big">Nothing to try right now</p><p className="quiet">New ideas for Family come here first, before they are finished. Each one stays off until you turn it on.</p>
    <ul className="switches"><li><Toggle name="Tell me about new ones" note="A dot in Settings, never an alert" quiet on={labs.tell} press={() => setLabs({ ...labs, tell: !labs.tell })} /></li></ul>
  </>;
  if (s.wide) return <Pane s={s} view="labs" title="GoreeCloud Labs"><LabsPicture dark={s.dark} label={label} lit={some} /><div className="labs">{body}</div></Pane>;
  return (
    <main className="fact-page pictured settings-labs">
      <div className="wideband"><LabsScene dark={s.dark} label={label} lit={some} /></div>
      <div className="over"><a className="round" href={to('settings')} aria-label="Back"><BackIcon /></a><Heading>GoreeCloud Labs</Heading></div>
      <div className="column labs">{body}</div>
    </main>
  );
}
