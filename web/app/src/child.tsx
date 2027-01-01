// SPDX-License-Identifier: AGPL-3.0-or-later
// What belongs to the child: the emergency card, health, school, sizes and papers.
import { ALLERGY, called, HAPPENED, HEALTH, her, PAPERS, SCHOOL, SIZES, TAKE, TODAY } from './demo.ts';
import { BackIcon, CloseIcon, PhoneIcon } from './icons.tsx';
import { Facts, Heading, Rows, to, Top, type Shared } from './parts.tsx';
import { homeOn } from './plan.ts';
import { PapersPicture, Person, SchoolScene, SizesScene } from './scene.tsx';
import { list } from './words.ts';

const parents = (s: Shared): string => list([s.family.names.A, s.family.names.B]);
/** One big thing first. This family is made up, so no button here ever calls a real number. */
export function Emergency({ s }: { s: Shared }) {
  const { family, agreement } = s;
  const { child, names } = family;
  const at = homeOn(agreement.plan, TODAY);
  const nobody = () => s.say('This family is made up, so nobody is called');
  const parent = (slot: 'A' | 'B') => ({ name: names[slot], role: family.homes === 2 && at === slot ? `Parent, with ${child.name} now` : 'Parent' });
  return (
    <main className="full emergency">
      <a className="round leave" href={to('child')} aria-label="Close"><CloseIcon /></a>
      <div className="column">
        <div className="who"><Person dark={s.dark} size={58} child /><p><strong>{child.name === 'Mia' ? 'Mia Reyes' : child.name}</strong><span>{child.age} years old, blood type O+</span></p></div>
        <Heading>{ALLERGY.name}</Heading><p className="first-aid">{her(family)} {ALLERGY.urgent}</p>
        <ul className="calls">{[parent('A'), parent('B'), { name: 'Dr. Lin', role: `${her(family)} doctor` }].map((p) => (
          <li key={p.name}><button type="button" onClick={nobody} aria-label={`Call ${p.name}, ${p.role}`}><span><strong>{p.name}</strong><small>{p.role}</small></span><i><PhoneIcon /></i></button></li>
        ))}</ul>
      </div>
      <div className="foot column"><button type="button" className="button" onClick={nobody}>Call 911</button><p>Works without a connection. This family is made up, so nobody is called.</p></div>
    </main>
  );
}
export function Health({ s }: { s: Shared }) {
  return (
    <main className="fact-page">
      <div className="column"><Top title="Health" back={to('child')}><p className="lead">Only {parents(s)} can see this</p></Top></div>
      <div className="notice"><div className="column"><p>Everyone should know</p><p className="big">{ALLERGY.name}</p><p>{ALLERGY.what}</p></div></div>
      <div className="column"><Facts items={HEALTH} /><h2>What happened</h2><Rows entries={HAPPENED.map((h) => ({ key: h.when, label: h.when, title: h.title, note: called(s.family, h.note) }))} /></div>
    </main>
  );
}
const Over = ({ title }: { title: string }) => <div className="over"><a className="round" href={to('child')} aria-label="Back"><BackIcon /></a><Heading>{title}</Heading></div>;
export function School({ s }: { s: Shared }) {
  return (
    <main className="fact-page pictured">
      <div className="wideband"><SchoolScene dark={s.dark} label={`${s.family.child.name}’s school, a wide building with a clock`} /></div><Over title="School" />
      <div className="column"><Facts items={SCHOOL} /><h2>Take along</h2><Rows entries={TAKE.map((t) => ({ key: t.when, label: t.when, title: t.title, note: called(s.family, t.note) }))} /></div>
    </main>
  );
}
export function Sizes({ s }: { s: Shared }) {
  return (
    <main className="fact-page pictured">
      <div className="wideband"><SizesScene dark={s.dark} shirt="8" trousers="8" jacket="10" label={`${s.family.child.name}’s clothes on a line: shirt size 8, trousers size 8, jacket size 10`} /></div><Over title="Sizes" />
      <div className="column"><Facts items={SIZES} /></div>
    </main>
  );
}
export function Papers({ s }: { s: Shared }) {
  return (
    <main className="fact-page">
      <div className="column"><Top title="Papers" back={to('child')}><p className="lead">Only {parents(s)} can see them</p></Top><PapersPicture dark={s.dark} /><Facts items={PAPERS} /></div>
    </main>
  );
}
