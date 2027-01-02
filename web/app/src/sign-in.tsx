// SPDX-License-Identifier: AGPL-3.0-or-later
// The way into the app. The public demo does not contain this page.
import type { Shared } from './parts.tsx';
import { StartPage } from './start.tsx';

export const SignIn = ({ s }: { s: Shared }) => (
  <StartPage s={s} title="Family">
    <p className="lead">See who is where today, and what comes next. Only for your family.</p>
    <a className="button" href="#/setup/1">Sign in with GoreeCloud</a>
    <p className="quiet">No account yet? The person who runs your family’s server makes one for you.</p>
    <p className="quiet">This version only shows a made-up family. It signs nobody in and saves nothing.</p>
  </StartPage>
);
