// SPDX-License-Identifier: AGPL-3.0-or-later
// The first page: the houses, and next to or below them what it is about.
import type { ReactNode } from 'react';
import { Heading, type Shared } from './parts.tsx';
import { SignInScene, WideScene } from './scene.tsx';

export function StartPage({ s, title, children }: { s: Shared; title: string; children: ReactNode }) {
  const label = 'Two houses on a hill, joined by a path. A child is in the window of the first.';
  const text = <div className="sign"><div className="brand"><img src="./icons/app-icon.svg" alt="" width="68" height="68" /><Heading>{title}</Heading></div>{children}</div>;
  if (s.tablet) return <main><div className="stage band"><WideScene dark={s.dark} label={label} moon centered /></div><div className="column">{text}</div></main>;
  return s.wide
    ? <main className="split sign-wide"><div className="stage"><WideScene dark={s.dark} label={label} moon /></div><div className="sheet">{text}</div></main>
    : <main className="full sign-in"><SignInScene dark={s.dark} label={label} />{text}</main>;
}
