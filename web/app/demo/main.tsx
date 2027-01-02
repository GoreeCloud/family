// SPDX-License-Identifier: AGPL-3.0-or-later
// The public demo: the same screens with the made-up family, and no way to any server, account or storage.
import { StrictMode, useMemo, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from '../src/app.tsx';
import type { Edition } from '../src/edition.ts';
import { RestartIcon } from '../src/icons.tsx';
import { to, type Shared } from '../src/parts.tsx';
import { StartPage } from '../src/start.tsx';
import { BUILT_IN } from '../src/waiting.ts';
import '../src/style.css';

const NOTE = 'Please don’t enter anything real.';
const Try = ({ s }: { s: Shared }) => (
  <StartPage s={s} title="Try Family">
    <p className="lead">This is a demo. Sam, Jo and Mia are made up, so press anything you like.</p>
    <a className="button" href={to('today')}>Look around</a>
    <p className="quiet"><strong>{NOTE}</strong> Nothing is sent or kept. Close the page and it is gone.</p>
  </StartPage>
);
function Demo() {
  const [round, setRound] = useState(0);
  const edition = useMemo((): Edition => ({
    name: 'Family demo', title: 'Try Family', Start: Try, plans: BUILT_IN, options: new URLSearchParams(), note: NOTE,
    strip: <div className="strip-top" role="note"><span><strong>Demo.</strong> Nobody here is real.</span>
      <button type="button" onClick={() => { location.hash = to('sign-in'); setRound((n) => n + 1); }}><RestartIcon />Start over</button></div>,
  }), []);
  return <App key={round} edition={edition} />;
}
const root = document.getElementById('app');
if (root) createRoot(root).render(<StrictMode><Demo /></StrictMode>);
