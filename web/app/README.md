# Family web app

The approved **Two homes** screens as an installable web app, from the first steps to Settings. **Made-up data only.** It signs nobody in, sends nothing and saves nothing. It is not deployed and not for real family use.

The founder approved two sets of drawings on December 26, 2026, and those of GoreeCloud Labs, waiting, copying and the public demo on January 2, 2027. Change a screen only after a new drawing is approved.

## What works

| Screen | What it does |
| --- | --- |
| Sign in | The approved page. Its button starts the first steps with the made-up family. There is no sign-in yet |
| First steps, tips | One home or two, names, how the nights go or painted by hand, and the other parent’s yes. Then four tips next to the real thing, which one tap ends and Support shows again |
| Waiting, no answer | While the plans are on their way, both houses are dark and a small light goes from one to the other. In the calendar it goes from night to night. What is known is shown at once. After 15 seconds without an answer, the page says what was checked, when Family asks again by itself, and has a button |
| Selected words | A menu of Family’s own: a bar next to the words on a touch screen, the right-click menu with a mouse or keyboard. Copy, Copy line and Select all everywhere, Cut and Paste only where words can be changed |
| Today | Who is where, when that changes, and the next things today. With one home it shows one house. A day without plans and a lost connection have their own state |
| Add an event | One sentence, of which every part can be changed. A new event without a connection waits and says so |
| Ask for nights, Requests | One run of coming nights at the other home. It can be taken back, and asking changes nothing |
| Calendar | Every night has the color of the home where the child sleeps, with a count for each. Arrow keys move between days |
| Request | Now and then side by side. An answer really changes the plan, once. After a yes, the child walks to the other home |
| Lost answer | Asks what happened, and never sends the answer a second time |
| Child, To do | The week, the facts and the lists of each home |
| Emergency card, Health, School, Sizes, Papers | Fictional facts. **The call buttons call nobody** and say so |
| GoreeCloud Labs | New ideas that a person turns on, each one by itself. There is nothing to try yet, and the page says so |
| Settings, Profile, Privacy, AI, Support | A list that can be searched. What a browser or this version cannot do is shown as not possible, never as if it worked |

The day rules in [src/plan.ts](src/plan.ts) are those of the Rust core: whole days, a repeating cycle, agreed exceptions that never overlap, and requests that change nothing until the other home accepts. They decide what is shown and are never a permission check.

**Moving pictures:** the walk after a yes, and the evening that comes once for each start in dark colors. Each plays once and holds nothing up. The light that looks who is home goes on until the plans are here. Whoever asks their device for less motion sees only the end.

**Not drawn, so not built:** adding a to do or another person, Notifications, Look, About, the bug report, and several children. Their buttons say that this comes next. The tips except the calendar one, and the pages on tablets and most of them on a computer, follow the approved phone drawings.

**Two requests at once:** each parent may have one open request, like in the Rust core. A yes to one ends the other only when both are for some of the same nights. Whoever sent it is told at once and finds it under Earlier.

## Waiting

[src/waiting.ts](src/waiting.ts) has the rules, and `Plans` is the place for a real service. Nobody waits in this version, because the made-up plans are part of the app.

- What is here stays here. A later try that fails changes nothing on the page.
- Family asks again after 20 seconds, then after twice as long each time, up to five minutes. An answer that comes late still counts.
- “Your connection works” is only said when that was checked. Without a connection, the offline page is shown instead.
- The emergency card, the settings and adding an event never wait. Every other page except the calendar waits with the picture of Today. Family with one home sees its own house with dark windows. Neither has a drawing of its own yet.

## Copying

- The keys and menus of the device keep working. Shift with a right click opens the menu of the browser. Times keep only the menu of the device.
- The clipboard is read only when somebody presses “Paste”. Family keeps none of its own. Pasted text becomes one line of plain text that fits.
- A cut or a paste can be undone with the usual keys. If the browser refuses, Family says so and changes nothing.
- On a phone, the bar of the device may appear as well. A web page cannot turn that off.
- The parts are Family’s own until the shared ones of GoreeCloud UI are released.

## Public demo

`npm run build:demo` writes it to `dist-demo`. Its place is <https://goreecloud.github.io/family/>. The founder approved that address and the first publication on January 2, 2027.

- It has an entry of its own, [demo/main.tsx](demo/main.tsx), so the sign-in page, the service worker and the special cases of the app are not in its files. [scripts/demo.mjs](scripts/demo.mjs) stops the build if an address, a sign-in, storage or a way to a server is in any of them.
- Its page forbids every request. Nothing is stored, and closing it ends everything. “Start over” does the same.
- **Putting a version online:** start the workflow [Public demo](../../.github/workflows/demo.yml) by hand, from `main`. It runs every check again first. A merge alone changes nothing that people see.
- **Taking it down:** switch off Pages in the settings of the repository, or run `gh api -X DELETE repos/GoreeCloud/family/pages`. Nobody keeps a copy on their device, because the demo has no service worker.
- Browsers treat `goreecloud.github.io` as a site of its own, apart from every real app. Keep it that way: never put the demo on a subdomain of one.
- **Limit:** GitHub Pages sends no headers of our choice, so another page can show the demo in a frame. There is nothing to sign in to and nothing is kept.
- The licenses of React and the typeface are among its files, in `licenses.md` and `fonts/OFL.txt`.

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
    npm run build:demo
    npm run test:browser

The browser test uses both finished builds in Chrome: nine widths, light and dark, double text size, split words, touch sizes, adding, asking, both answers, a lost answer, the first steps, tips, settings, Labs, two requests at once, both moving pictures, the keyboard, waiting, no answer, copying by touch, mouse and keyboard, the demo, installing, no connection, an update and a withdrawal. Set `CHROME` if the browser is somewhere else.

To see special cases, add one of these before the `#`: `?family=one` for a family with one home, `?answer=lost` to lose the first answer, `?asked=yes` for nights that wait for the other parent, `?asked=same` for a request that ends after a yes to the other one, `?labs=ideas` for the two examples of the Labs drawing, which change nothing, `?today=free` for a day without plans. `?plans=` shows the waiting: `slow` for six seconds, `never` until Family gives up, `gone` for no answer, `unsure` when the connection was not confirmed, `back` for an answer to the second try.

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

Internal document revision: rev.5. External document version: 1.0.0. Last edited: 2027-01-02T13:41:27+00:00.
