// SPDX-License-Identifier: AGPL-3.0-or-later
import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from './app.tsx';
import type { Edition } from './edition.ts';
import { SignIn } from './sign-in.tsx';
import { acted } from './waiting.ts';
import './style.css';

const options = new URLSearchParams(location.search);
const edition: Edition = { name: 'Family', title: 'Family', Start: SignIn, plans: acted(options.get('plans')), options };
const root = document.getElementById('app');
if (root) createRoot(root).render(<StrictMode><App edition={edition} /></StrictMode>);
// Only a finished build has a service worker. Without one, Family still works.
if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  addEventListener('load', () => { navigator.serviceWorker.register('./worker.js', { scope: './', updateViaCache: 'none' }).catch(() => undefined); });
}
