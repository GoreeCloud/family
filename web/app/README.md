# Family web app

The approved **Two homes** screens as an installable web app. **Made-up data only.** It signs nobody in, sends nothing and saves nothing. It is not deployed and not for real family use.

The founder approved the drawings on December 26, 2026. Change a screen only after a new drawing is approved.

## What works

| Screen | What it does |
| --- | --- |
| Sign in | The approved page. Its button opens the made-up family. There is no sign-in yet |
| Today | Who is where, when that changes, and the next things today. With one home it shows one house |
| Calendar | Every night has the color of the home where the child sleeps, with a count for each. Arrow keys move between days |
| Request | Now and then side by side. An answer really changes the plan, once |
| Lost answer | Asks what happened, and never sends the answer a second time |
| Child, To do | The week, the facts and the lists of each home |

The day rules in [src/plan.ts](src/plan.ts) are those of the Rust core: whole days, a repeating cycle, agreed exceptions that never overlap, and requests that change nothing until the other home accepts. They decide what is shown and are never a permission check.

**Not drawn, so not built:** adding something, settings, the emergency card, and the pages behind Health, School, Sizes and Papers. Their buttons are where the drawings have them and say that this comes next. On a tablet, and for the child and To do on a computer, the approved phone screens are laid out for the width.

## Offline and updates

- A service worker keeps the files of the app and nothing else. Anything outside its list goes to the network and is never kept.
- A version is kept whole or not at all, and each file must match its checksum. A new version waits until the open windows of the old one are closed.
- To take a faulty version back, serve the output of `node scripts/worker.mjs dist --withdraw`.

## Checks

Node 24, or 22.18 and later. Nothing is installed with scripts.

    npm ci --ignore-scripts
    npm run check
    npm test
    npm run build
    npm run test:browser

The browser test uses the finished build in Chrome: nine widths, light and dark, double text size, touch sizes, both answers, a lost answer, the keyboard, installing, no connection, an update and a withdrawal. Set `CHROME` if the browser is somewhere else.

To see special cases, add `?family=one` for a family with one home, or `?answer=lost` to lose the first answer, before the `#`.

## Outside parts

| Part | Why | License |
| --- | --- | --- |
| React and React DOM 19.3.1 | The framework, in the version GoreeCloud UI uses. The only packages that reach the browser | MIT |
| Vite 8.4.2, TypeScript 7.1.2, React types, Playwright Core 1.65.2 | Building and checking only | MIT, Apache-2.0 |
| Figtree, from `@fontsource-variable/figtree` 6.0.0 | The typeface of the approved drawings, served by the app itself | [OFL-1.1](public/fonts/OFL.txt) |
| Family icon | Unchanged from [brand-assets](https://github.com/GoreeCloud/brand-assets/tree/main/products/family) | Artwork, not covered by the code license |

| File in `public/` | SHA-256 |
| --- | --- |
| `favicon.ico` | `a463cb6b5470a89927ec4c5efb03c047f954e1ee0b1d077e3f04b0bab73d318b` |
| `fonts/figtree-latin-ext.woff2` | `fac68380bc09a878cffd6b3f6fdc69999204ba9e1ca6e97346cc3711928374cf` |
| `fonts/figtree-latin.woff2` | `85d7f36bea5381fb9d47b8bf214dcac04a358c7f8676cb186cf0ecbc4ca3968f` |
| `icons/app-icon.svg` | `ffec7002f7af80d25436aa394332d667b01041c08b06c29268c0d24e310cd6d4` |
| `icons/favicon.svg` | `f4c42aab6628488e27cf279cf7600733168197382cd6dda766062c439bbfdb64` |
| `icons/icon-192.png` | `76dcd9bbb64b6dceaefd56f18afd4567f974b38855cc6d2bb4bb762a0b63c607` |
| `icons/icon-512.png` | `5c7cd11d20d02f4349be5d785b6bea4b8fee1635e3c109cedbb1304b8ba4e7c9` |

Packages were checked on December 26, 2026: `npm audit` found no known vulnerability, every package has a checksum, and three reach the browser: React, React DOM and its scheduler.

Internal document revision: rev.1. External document version: 1.0.0. Last edited: 2026-12-26T23:16:01+00:00.
