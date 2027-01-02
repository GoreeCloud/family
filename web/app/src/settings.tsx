// SPDX-License-Identifier: AGPL-3.0-or-later
// Settings. On a computer the list stays next to what was chosen.
import { useId, useState, type ReactNode } from 'react';
import { type Draft } from './demo.ts';
import { Choice, NextIcon, SearchIcon } from './icons.tsx';
import { Facts, Heading, NewDot, Note, to, toSetup, Top, type Fact, type Shared, type View } from './parts.tsx';
import { hasNew } from './ideas.ts';
import { Person } from './scene.tsx';

export const NIGHTS: Record<Draft['pattern'], string> = { week: 'Week by week', twoTwoThree: 'Two, two, three', weekend: 'Every other weekend', own: 'Your own' };
interface Item extends Fact { readonly find: string; readonly view?: View; readonly dot?: boolean }
function groups(s: Shared): { name: string; items: Item[] }[] {
  const { family } = s;
  const two = family.homes === 2;
  const later = (label: string, find: string, value?: string): Item => ({ label, find, ...(value ? { value } : {}), press: () => s.say(`${label} comes next`) });
  const page = (label: string, view: View, find: string, value?: string): Item => ({ label, find, view, href: to(view), ...(value ? { value } : {}) });
  return [
    { name: 'Family', items: [
      { label: 'People and homes', find: 'names child parent house', value: `${family.people.length} people, ${family.homes} ${two ? 'homes' : 'home'}`, href: toSetup(2) },
      ...(two ? [{ label: 'How the nights go', find: 'plan week pattern schedule', value: NIGHTS[s.draft.pattern], href: toSetup(3) }, page('Requests', 'requests', 'asked nights waiting', s.asked || s.agreement.request.state === 'pending' ? 'Waiting' : undefined)] : []),
    ] },
    { name: 'This app', items: [later('Notifications', 'reminders sound'), later('Look', 'dark light theme color', 'Like my device'), page('Privacy and screenshots', 'privacy', 'lock recording hide', 'Allowed')] },
    { name: 'More', items: [page('AI', 'ai', 'openrouter artificial intelligence', 'Off'), { ...page('GoreeCloud Labs', 'labs', 'experiments ideas try new features beta'), dot: hasNew(s.labs) }, page('Support', 'support', 'help bug tips problem'), later('About Family', 'version license')] },
  ];
}
function Search({ label, value, change }: { label: string; value: string; change: (v: string) => void }) {
  return <label className="search"><SearchIcon /><span className="sr">{label}</span><input type="search" placeholder={label} value={value} autoComplete="off" maxLength={60} onChange={(e) => change(e.target.value)} /></label>;
}
const matches = (item: { label: string; find: string }, text: string) => `${item.label} ${item.find}`.toLowerCase().includes(text.trim().toLowerCase());
const Me = ({ s }: { s: Shared }) => <a className="me" href={to('profile')}><Person dark={s.dark} size={56} /><span className="name"><strong>{s.family.names[s.family.you]}</strong><small>Name, photo and email address</small></span><NextIcon size={18} /></a>;

export function Settings({ s }: { s: Shared }) {
  const [text, setText] = useState('');
  if (s.wide) return <Profile s={s} />;
  const all = groups(s);
  const found = [{ label: 'Profile', find: 'name photo email username', href: to('profile') }, ...all.flatMap((g) => g.items)].filter((i) => matches(i, text));
  return (
    <main className="settings column">
      <Top title="Settings" back={to('today')} />
      <Search label="Search settings" value={text} change={setText} /><Note s={s} />
      {text.trim() ? (found.length ? <Facts items={found} /> : <p className="quiet none" role="status">Nothing found</p>)
        : <><Me s={s} />{all.map((g) => <section key={g.name}><h2>{g.name}</h2><Facts items={g.items} /></section>)}</>}
    </main>
  );
}
/** One page of the settings. */
export function Pane({ s, view, title, children }: { s: Shared; view: View; title: string; children: ReactNode }) {
  const [text, setText] = useState('');
  if (!s.wide) return <main className="settings column"><Top title={title} back={to('settings')} />{children}</main>;
  const link = (i: Item) => <li key={i.label}>{i.href ? <a href={i.href} aria-current={i.view === view ? 'page' : undefined}>{i.label}{i.dot && <NewDot />}</a> : <button type="button" onClick={i.press}>{i.label}</button>}</li>;
  const me: Item = { label: 'Profile', find: 'name photo email username', view: 'profile', href: to('profile') };
  return (
    <main className="settings two-pane">
      <div className="menu"><Heading>Settings</Heading><Search label="Search settings" value={text} change={setText} /><Note s={s} />
        {matches(me, text) && <ul>{link(me)}</ul>}
        {groups(s).map((g) => { const found = g.items.filter((i) => matches(i, text)); return found.length > 0 && <section key={g.name}><p>{g.name}</p><ul>{found.map(link)}</ul></section>; })}
      </div>
      <section className="pane" aria-label={title}><h2>{title}</h2>{children}</section>
    </main>
  );
}
export function Profile({ s }: { s: Shared }) {
  const name = s.family.names[s.family.you];
  const plain = name.toLowerCase().replace(/[^a-z0-9]/g, '') || 'you';
  const fields = [['Name', name, 'Your family sees this'], ['Username', plain, 'To change it, you prove who you are first'], ['Email address', `${plain}@example.org`, 'Only you see this'], ['About me', 'Nothing yet', 'Your family sees this']] as const;
  return (
    <Pane s={s} view="profile" title="Profile">
      <div className="photo"><Person dark={s.dark} size={104} /><div><button type="button" className="button" onClick={() => s.say('Photos come with the GoreeCloud sign-in')}>Choose a photo</button><p className="quiet">It appears in your window</p></div></div>
      <dl className="fields">{fields.map(([label, value, note]) => <div key={label}><dt>{label}</dt><dd><strong>{value}</strong><small>{note}</small></dd></div>)}</dl>
      <p className="quiet">Your profile is kept by GoreeCloud Identity and is the same in every app you sign in to.</p>
    </Pane>
  );
}
/** A switch or choice that this version cannot offer is shown, but says so and cannot be used. */
function Switch({ label, note }: { label: string; note: string }) {
  const id = useId();
  return <li><button type="button" role="switch" aria-checked="false" aria-disabled="true" aria-describedby={id}><span className="name"><strong>{label}</strong><small id={id}>{note}</small></span><i className="switch" aria-hidden="true" /></button></li>;
}
export function Privacy({ s }: { s: Shared }) {
  const options = [['Blocked', 'Also covers screen recording and sharing'], ['Allowed until I leave the app', 'Then blocked again'], ['Always allowed', 'Anyone holding this device can take one']] as const;
  return (
    <Pane s={s} view="privacy" title="Privacy">
      <h2>Screenshots</h2>
      <p className="quiet">A browser can’t block screenshots, so here they are always possible. The Android app blocks them until you choose otherwise.</p>
      <ul className="options" role="radiogroup" aria-label="Screenshots">{options.map(([label, note], i) => (
        <li key={label} role="presentation"><button type="button" role="radio" aria-checked={i === 2} aria-disabled={i !== 2}><Choice on={i === 2} /><span className="name"><strong>{label}</strong><small>{note}</small></span></button></li>
      ))}</ul>
      <h2>On this device</h2>
      <ul className="switches"><Switch label="Hide in recent apps" note="In the Android app. It shows the houses only" /><Switch label="Ask for the screen lock" note="In the Android app, when you open Family" /><Switch label="Names in notifications" note="Off says “A plan has changed”" /></ul>
    </Pane>
  );
}
export function Ai({ s }: { s: Shared }) {
  const never = () => s.say('AI comes later. It stays off');
  const field = (label: string) => <li><button type="button" onClick={never}><small>{label}</small><span>Not set</span></button></li>;
  return (
    <Pane s={s} view="ai" title="AI">
      <ul className="switches"><li><button type="button" role="switch" aria-checked="false" onClick={never}><span className="name"><strong>Use AI in Family</strong><small>Write “swimming every Saturday at 9” and it fills in the rest</small></span><i className="switch" aria-hidden="true" /></button></li></ul>
      <p className="quiet">Only the sentence you write is sent, to the service you pick. Nothing else about your family goes with it. Family works fully without AI.</p>
      <h2>My GoreeCloud AI server</h2><ul className="blanks">{field('Address')}{field('Access token')}</ul>
      <h2>OpenRouter</h2><ul className="blanks">{field('API key')}</ul>
      <p className="quiet">OpenRouter can cost money. Family never switches between the two by itself.</p>
    </Pane>
  );
}
export function Support({ s }: { s: Shared }) {
  const [text, setText] = useState('');
  const two = s.family.homes === 2;
  const later = (label: string, find: string, note?: string) => ({ label, find, ...(note ? { note } : {}), press: () => s.say(`${label}: this comes next`) });
  const items = [later('Help and questions', 'how'), { label: 'Show the tips again', find: 'explain tour start', press: s.showTips }, later('Report a bug', 'broken wrong error', 'You see everything before it is sent'), later('Suggest something', 'idea wish'), later('Report a security problem', 'vulnerability', 'Goes to us privately')].filter((i) => matches(i, text));
  return (
    <Pane s={s} view="support" title="Support">
      <Search label="Search help" value={text} change={setText} />{!s.wide && <Note s={s} />}
      {two && !text.trim() && <div className="notice"><p className="big">Is a night on the wrong side?</p><p>See who asked for it, and what was answered.</p><a className="button" href={to('requests')}>Look it up</a></div>}
      {items.length ? <Facts items={items} /> : <p className="quiet none" role="status">Nothing found</p>}
    </Pane>
  );
}
