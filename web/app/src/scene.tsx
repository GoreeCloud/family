// SPDX-License-Identifier: AGPL-3.0-or-later
// The approved Two homes drawings. Light is a morning, dark is an evening.
import { useId, type ReactNode } from 'react';
import type { Slot } from './plan.ts';

interface HouseColors { wall: string; wall2: string; roof: string; roof2: string; window: string }
interface Palette {
  sky: readonly [string, string, string, string];
  hills: readonly (readonly [string, string])[];
  path: string; glow: string; glowStrength: number;
  first: HouseColors; second: HouseColors; keyFirst: HouseColors; keySecond: HouseColors;
  walker: string; cloud: string; letter: string; seeker: string;
}
const house = (wall: string, wall2: string, roof: string, roof2: string, window: string): HouseColors => ({ wall, wall2, roof, roof2, window });
const EVENING: Palette = {
  sky: ['#2A2560', '#6A4691', '#E27F8A', '#FFC08F'],
  hills: [['#A65C8E', '#6B4185'], ['#6E4289', '#3A2A66'], ['#40306F', '#1C183F']],
  path: '#F3B79B', glow: '#FFD98A', glowStrength: 0.65,
  first: house('#FFE3C9', '#F2B49C', '#8E3F6B', '#6A2F5E', '#FFD36E'), second: house('#B77BA8', '#8B5796', '#55376F', '#43306A', '#6A4486'),
  keyFirst: house('#FFE3C9', '#F2B49C', '#C26A86', '#A34E78', '#FFC94F'), keySecond: house('#8D7CC2', '#7464AE', '#5A4C97', '#4A3E86', '#39336B'),
  walker: '#FFE3B0', cloud: '#8A6AA8', letter: '#FFE9D2', seeker: '#FFE9B8',
};
const MORNING: Palette = {
  sky: ['#A9C4FF', '#CFD3FF', '#F3DDF2', '#FFE6D0'],
  hills: [['#D3BDEB', '#C4ABE2'], ['#BBA0DE', '#A98BD2'], ['#EAD3E6', '#FFF7F2']],
  path: '#FFF3E4', glow: '#FFF3C9', glowStrength: 0.9,
  first: house('#FFF1E2', '#FFCDAE', '#C4577C', '#9C3D69', '#FFC94F'), second: house('#A98BD0', '#8E70BC', '#6A4A9C', '#553A85', '#7A5AAE'),
  keyFirst: house('#FFD9BC', '#FFB994', '#C4577C', '#9C3D69', '#FFF0B8'), keySecond: house('#A594D6', '#8D79C4', '#6A54A8', '#574393', '#D9CEF2'),
  walker: '#4A2A5E', cloud: '#FFFFFF', letter: '#FFFFFF', seeker: '#FFF3C9',
};
/** The near house is where the child is, with the light on. The far one is dark. */
const nearAndFar = (p: Palette, at: Slot): [HouseColors, HouseColors] => at === 'A'
  ? [p.first, p.second]
  : [{ ...p.second, window: p.first.window }, { ...p.first, window: p.second.window }];
const palette = (dark: boolean) => (dark ? EVENING : MORNING);
const PERSON = '#4A2A5E';

/** With `off`, the window starts in that color and the light comes on: first the window, then the loft, then the child. */
function House({ x, y, size, colors, child, glow, off }: { x: number; y: number; size: number; colors: HouseColors; child?: boolean | undefined; glow?: string; off?: string | undefined }) {
  const id = useId();
  const c = colors;
  return (
    <>
      {child && glow && <ellipse className={off && 'comes glow'} cx={x} cy={y - 34 * size} rx={104 * size} ry={80 * size} fill={glow} />}
      <g transform={`translate(${x} ${y}) scale(${size})`}>
        <defs>
          <linearGradient id={`${id}w`}><stop stopColor={c.wall} /><stop offset="1" stopColor={c.wall2} /></linearGradient>
          <linearGradient id={`${id}r`} gradientUnits="userSpaceOnUse" x1="-66" x2="66"><stop stopColor={c.roof} /><stop offset="1" stopColor={c.roof2} /></linearGradient>
        </defs>
        <rect x="24" y="-118" width="15" height="34" rx="3" fill={c.roof2} />
        <path d="M-54 2V-66L0-110L54-66V2z" fill={`url(#${id}w)`} />
        <path d="M-66-60L0-114L66-60" fill="none" stroke={`url(#${id}r)`} strokeWidth="15" strokeLinecap="round" strokeLinejoin="round" />
        {off && <><rect x="-41.5" y="-55.5" width="37" height="41" rx="6.5" fill={off} /><circle cy="-80" r="7.5" fill={off} /></>}
        <rect className={off && 'comes lamp'} x="-42" y="-56" width="38" height="42" rx="7" fill={c.window} />
        {child && <g className={off && 'comes peek'}><g transform="translate(-23 -6)" fill={PERSON}><circle cy="-39" r="8" /><path d="M-14-8v-6a14 13 0 0 1 28 0v6z" /></g></g>}
        <path d="M12 2V-32a13 13 0 0 1 26 0V2z" fill={c.roof2} /><circle cx="33" cy="-15" r="2" fill={c.window} /><circle className={off && 'comes loft'} cy="-80" r="8" fill={c.window} />
      </g>
    </>
  );
}
export function HouseKey({ dark, second, size }: { dark: boolean; second?: boolean; size: number }) {
  const p = palette(dark);
  return <svg className="house-key" aria-hidden="true" width={size} height={size - 2} viewBox="-74 -124 148 130"><House x={0} y={0} size={1} colors={second ? p.keySecond : p.keyFirst} /></svg>;
}
const STARS = [[125, 143, 1.5, 0.6], [73, 164, 1.7, 0.7], [208, 197, 1.2, 0.5], [22, 149, 1.5, 0.5], [175, 159, 1.7, 0.6], [224, 146, 1.2, 0.5], [308, 147, 1.7, 0.7], [292, 194, 1.2, 0.7], [335, 170, 1.5, 0.5]] as const;
const Stars = ({ dx = 1, dy = 0, from = 0 }: { dx?: number; dy?: number; from?: number }) => <>{STARS.filter(([x]) => x * dx >= from).map(([x, y, r, o]) => <circle key={x} cx={x * dx} cy={y + dy} r={r} fill="#fff" opacity={o} />)}</>;
const Cloud = ({ x, y, size, color, opacity = 1 }: { x: number; y: number; size: number; color: string; opacity?: number }) =>
  <path transform={`translate(${x} ${y}) scale(${size})`} d="M-46 0a20 20 0 0 1 4-39a30 30 0 0 1 56-8a24 24 0 0 1 34 22a13 13 0 0 1-2 25z" fill={color} opacity={opacity} />;
const Light = ({ dark, x, y }: { dark: boolean; x: number; y: number }) => dark
  ? <path transform={`translate(${x} ${y})`} d="M8-22a23 23 0 1 0 14 34a19 19 0 0 1-14-34z" fill="#FFE6C2" />
  : <circle cx={x} cy={y} r="24" fill="#FFE08A" />;

/** Without a label it is decoration. An `open` scene goes on beyond its sides, for windows that are wider than the drawing. */
function Frame({ dark, label, box, skyHeight, className, crop = 'xMidYMin meet', open, children }: { dark: boolean; label: string; open?: boolean; box: readonly [number, number, number]; skyHeight: number; className: string; crop?: string; children: (ids: { hill: (n: number) => string; glow: string }) => ReactNode }) {
  const id = useId();
  const p = palette(dark);
  const [width, height, top] = box;
  return (
    <svg className={`scene ${className}${open ? ' open' : ''}`} {...(label ? { role: 'img', 'aria-label': label } : { 'aria-hidden': true })} viewBox={`0 ${top} ${width} ${height}`} preserveAspectRatio={crop}>
      <defs>
        <linearGradient id={`${id}s`} gradientUnits="userSpaceOnUse" x2="0" y1={top} y2={top + skyHeight}>{p.sky.map((c, i) => <stop key={c} offset={[0, 0.45, 0.78, 1][i]} stopColor={c} />)}</linearGradient>
        <radialGradient id={`${id}g`}><stop stopColor={p.glow} stopOpacity={p.glowStrength} /><stop offset="1" stopColor="#FFD98A" stopOpacity="0" /></radialGradient>
        {p.hills.map(([a, b], i) => <linearGradient key={a} id={`${id}h${i}`} {...(open ? { gradientUnits: 'userSpaceOnUse' as const, y1: [290, 335, 416][i], y2: 560 } : { y2: 1 })} x2="0"><stop stopColor={a} /><stop offset="1" stopColor={b} /></linearGradient>)}
      </defs>
      <rect x={open ? -SIDE : 0} y={open ? top - SIDE : top} width={open ? width + 2 * SIDE : width} height={open ? skyHeight + SIDE : skyHeight} fill={`url(#${id}s)`} />
      {children({ hill: (n) => `url(#${id}h${n})`, glow: `url(#${id}g)` })}
    </svg>
  );
}
const SIDE = 1400;
const HILLS = ['C70 286 150 296 220 318S340 330 390 296', 'C90 360 170 372 240 352S350 326 390 338', 'C60 408 130 414 200 432S330 456 390 430'] as const;
/** Each hill, and the same one going on at both sides. */
const CLOSED = [`M0 330${HILLS[0]}V560H0z`, `M0 392${HILLS[1]}V560H0z`, `M0 424${HILLS[2]}V560H0z`] as const;
const OPEN = [`M-1400 300C-600 420-70 374 0 330${HILLS[0]}C440 262 800 250 1790 320V560H-1400z`, `M-1400 390C-600 330-90 424 0 392${HILLS[1]}C430 350 800 420 1790 360V560H-1400z`, `M-1400 430C-600 470-60 440 0 424${HILLS[2]}C450 404 800 440 1790 424V560H-1400z`] as const;
function Hills({ dark, hill, far, path = true, open, behind, under, lit, children }: { open?: boolean; behind?: ReactNode; /** Just behind the far house. */ under?: ReactNode; lit?: ReactNode; dark: boolean; hill: (n: number) => string; far?: HouseColors | null; path?: boolean; children?: ReactNode }) {
  const p = palette(dark);
  const hills = open ? OPEN : CLOSED;
  return (
    <>
      {behind}
      <path d={hills[0]} fill={hill(0)} />{under}
      {far !== null && <House x={306} y={338} size={0.62} colors={far ?? p.second} />}{lit}
      <path d={hills[1]} fill={hill(1)} />
      {path && <path d="M300 344C250 366 330 384 262 404S190 420 176 446" fill="none" stroke={p.path} strokeWidth="7" strokeLinecap="round" strokeDasharray="1 15" />}
      <path d={hills[2]} fill={hill(2)} />
      {children}
    </>
  );
}
type Spot = readonly [x: number, y: number, size: number];
const NEAR: Spot = [108, 424, 1.12];
const FAR: Spot = [306, 338, 0.62];
const WIDE_NEAR: Spot = [300, 622, 1.8];
const WIDE_FAR: Spot = [770, 470, 1.02];
/** The light of a window, around the house. */
const Shine = ({ at: [x, y, size], glow, name }: { at: Spot; glow: string; name: string }) => <ellipse className={name} cx={x} cy={y - 34 * size} rx={104 * size} ry={80 * size} fill={glow} />;
/** While the plans are on their way, a small light goes from house to house. Where it looks in, the window lights up. */
function Seeker({ p, glow, near, far, wide }: { p: Palette; glow: string; near: Spot; far: Spot; wide?: boolean }) {
  const windows = ([x, y, size]: Spot, name: string) => <g className={name} fill={p.first.window}><g transform={`translate(${x} ${y}) scale(${size})`}><rect x="-42" y="-56" width="38" height="42" rx="7" /><circle cy="-80" r="8" /></g></g>;
  return <>{windows(near, 'looks one')}{windows(far, 'looks two')}<g className={wide ? 'seeker far-path' : 'seeker'}><circle r="26" fill={glow} /><circle r="9" fill={p.seeker} /><circle r="5" fill="#FFFFFF" /></g></>;
}
/** `seeks` has the light on its way, `dark` is without an answer. Both windows are dark, because nobody knows yet who is where. */
export type Unknown = 'seeks' | 'dark';
function WideHills({ dark, hill, glow, at, home, still, wakes, unknown }: { unknown?: Unknown | undefined; still?: boolean | undefined; wakes?: boolean | undefined; dark: boolean; hill: (n: number) => string; glow: string; at: Slot; home: readonly boolean[] | undefined }) {
  const p = palette(dark);
  const [near, far] = nearAndFar(p, at);
  const seeks = unknown === 'seeks' && !home;
  return (
    <>
      <path d="M0 470C180 380 380 400 560 440S810 470 960 420V800H0z" fill={hill(0)} />{seeks && <Shine at={WIDE_FAR} glow={glow} name="looks two" />}
      {!home && <House x={770} y={470} size={1.02} colors={far} />}
      <path d="M0 560C220 500 420 530 620 500S800 470 960 480V800H0z" fill={hill(1)} />
      {!home && <path d="M752 482C640 520 800 552 640 582S470 606 430 640" fill="none" stroke={p.path} strokeWidth="10" strokeLinecap="round" strokeDasharray="1 22" />}
      <path d="M0 620C160 590 330 600 520 632S800 680 960 640V800H0z" fill={hill(2)} />
      {home ? <g transform="translate(145 -40) scale(1.6)"><OneHouse dark={dark} glow={glow} home={home} /></g> : <>{seeks && <Shine at={WIDE_NEAR} glow={glow} name="looks one" />}<House x={300} y={622} size={1.8} colors={still || unknown ? { ...near, window: p.second.window } : near} child={!still && !unknown} glow={glow} off={wakes ? p.second.window : undefined} />{seeks && <Seeker p={p} glow={glow} near={WIDE_NEAR} far={WIDE_FAR} wide />}</>}
    </>
  );
}
interface SceneProps { dark: boolean; label: string }
/** For the moment that evening comes: `still` is the day before the light is on, `wakes` is the evening when it comes on. */
interface Dusk { still?: boolean | undefined; wakes?: boolean | undefined; unknown?: Unknown | undefined }
export function TodayScene({ dark, label, at, still, wakes, unknown }: SceneProps & Dusk & { at: Slot }) {
  const p = palette(dark);
  const [near, far] = nearAndFar(p, at);
  const seeks = unknown === 'seeks';
  return (
    <Frame dark={dark} label={label} box={[390, 560, 0]} skyHeight={440} className="tall">
      {({ hill, glow }) => <>
        <g className="weather">{dark ? <Stars /> : <><Light dark={false} x={318} y={196} /><Cloud x={210} y={240} size={0.8} color="#fff" opacity={0.75} /><Cloud x={70} y={214} size={0.6} color="#fff" opacity={0.6} /></>}</g>
        <Hills dark={dark} hill={hill} far={far} under={seeks && <Shine at={FAR} glow={glow} name="looks two" />}>
          {seeks && <Shine at={NEAR} glow={glow} name="looks one" />}
          <House x={108} y={424} size={1.12} colors={still || unknown ? { ...near, window: p.second.window } : near} child={!still && !unknown} glow={glow} off={wakes ? p.second.window : undefined} />
          {seeks && <Seeker p={p} glow={glow} near={NEAR} far={FAR} />}
        </Hills>
      </>}
    </Frame>
  );
}
/** For a computer and, centered, for a tablet. With `home` it shows one house. */
export function WideScene({ dark, label, moon, at = 'A', home, centered, still, wakes, unknown }: SceneProps & Dusk & { moon?: boolean; at?: Slot; home?: readonly boolean[] | undefined; centered?: boolean }) {
  return (
    <Frame dark={dark} label={label} box={[960, 800, 0]} skyHeight={640} className="wide" crop={centered ? 'xMidYMax slice' : 'xMinYMax slice'}>
      {({ hill, glow }) => <>
        {dark ? <><Stars dx={2.4} dy={70} from={420} />{moon && <Light dark x={620} y={190} />}</> : centered ? <><Light dark={false} x={800} y={270} /><Cloud x={530} y={370} size={1} color="#fff" opacity={0.75} /></> : <><Light dark={false} x={640} y={250} /><Cloud x={470} y={300} size={1.3} color="#fff" opacity={0.75} /><Cloud x={790} y={240} size={1} color="#fff" opacity={0.6} /></>}
        <WideHills dark={dark} hill={hill} glow={glow} at={at} home={home} still={still} wakes={wakes} unknown={unknown} />
      </>}
    </Frame>
  );
}
export function SignInScene({ dark, label }: SceneProps) {
  const p = palette(dark);
  return (
    <Frame dark={dark} label={label} box={[390, 560, 40]} skyHeight={440} className="tall">
      {({ hill, glow }) => <>
        {dark && <Stars dy={-50} />}<Light dark={dark} x={296} y={150} />
        {!dark && <><Cloud x={120} y={170} size={0.9} color="#fff" opacity={0.75} /><Cloud x={230} y={226} size={0.6} color="#fff" opacity={0.6} /></>}
        <Hills dark={dark} hill={hill}><House x={108} y={424} size={1.12} colors={p.first} child glow={glow} /></Hills>
      </>}
    </Frame>
  );
}
export function RequestScene({ dark, label }: SceneProps) {
  const p = palette(dark);
  return (
    <Frame dark={dark} label={label} box={[390, 430, 130]} skyHeight={310} className="short">
      {({ hill }) => <>
        {dark && <Stars dy={-6} />}
        <Hills dark={dark} hill={hill}>
          <House x={84} y={424} size={0.86} colors={p.first} />
          <g transform="translate(226 414) scale(.95)" fill={p.walker}><circle cy="-41" r="10" /><path d="M-15 0v-10a15 16 0 0 1 30 0V0z" /></g>
        </Hills>
      </>}
    </Frame>
  );
}
export function LostScene({ dark, label, centered }: SceneProps & { centered: boolean }) {
  const p = palette(dark);
  return (
    <Frame dark={dark} label={label} box={[390, 470, 90]} skyHeight={350} className="lost" crop={centered ? 'xMidYMid slice' : undefined}>
      {({ hill }) => <>
        {dark && <Stars />}
        <Hills dark={dark} hill={hill}><House x={96} y={424} size={1} colors={p.first} /></Hills>
        <Cloud x={330} y={330} size={1.35} color={p.cloud} opacity={0.96} /><Cloud x={262} y={352} size={0.8} color={p.cloud} opacity={0.9} />
        <g transform="translate(226 372) rotate(-10)"><rect x="-27" y="-19" width="54" height="38" rx="7" fill={p.letter} stroke="#8E3F6B" strokeWidth="3" /><path d="M-24-15L0 5L24-15" fill="none" stroke="#8E3F6B" strokeWidth="3.5" strokeLinecap="round" strokeLinejoin="round" /></g>
      </>}
    </Frame>
  );
}
const ROOMS = [[169, 258, 0.85], [98, 336, 1.12], [240, 336, 1.12]] as const;
function OneHouse({ dark, glow, home }: { dark: boolean; glow: string; home: readonly boolean[] }) {
  const id = useId();
  const p = palette(dark);
  const c = p.first;
  return (
    <>
      {home.some(Boolean) && <ellipse cx="195" cy="352" rx="190" ry="128" fill={glow} />}
      <defs>
        <linearGradient id={`${id}w`}><stop stopColor={c.wall} /><stop offset="1" stopColor={c.wall2} /></linearGradient>
        <linearGradient id={`${id}r`} gradientUnits="userSpaceOnUse" x1="62" x2="328"><stop stopColor={c.roof} /><stop offset="1" stopColor={c.roof2} /></linearGradient>
      </defs>
      <rect x="262" y="206" width="22" height="50" rx="4" fill={c.roof2} /><path d="M80 428V290L195 214L310 290V428z" fill={`url(#${id}w)`} />
      <path d="M62 296L195 208L328 296" fill="none" stroke={`url(#${id}r)`} strokeWidth="22" strokeLinecap="round" strokeLinejoin="round" />
      {ROOMS.map(([x, y, size], i) => (
        <g key={x}>
          <rect x={x} y={y} width="52" height="58" rx="9" fill={home[i] ? c.window : p.second.window} />
          {home[i] && <g transform={`translate(${x + 26} ${y + 58}) scale(${size})`} fill={PERSON}><circle cy="-34" r="9.5" /><path d="M-17 0v-6a17 16 0 0 1 34 0v6z" /></g>}
        </g>
      ))}
      <path d="M172 428V362a23 23 0 0 1 46 0V428z" fill={c.roof2} /><circle cx="210" cy="398" r="3" fill={c.window} />
    </>
  );
}
export function OneHomeScene({ dark, label, home }: SceneProps & { home: readonly boolean[] }) {
  return (
    <Frame dark={dark} label={label} box={[390, 560, 0]} skyHeight={440} className="tall">
      {({ hill, glow }) => <>
        {dark ? <Stars /> : <><Light dark={false} x={336} y={176} /><Cloud x={70} y={214} size={0.6} color="#fff" opacity={0.7} /></>}
        <Hills dark={dark} hill={hill} far={null} path={false}><OneHouse dark={dark} glow={glow} home={home} /></Hills>
      </>}
    </Frame>
  );
}
export function ChildWindow({ dark, label }: SceneProps) {
  const id = useId();
  return (
    <svg className="child-window" role="img" aria-label={label} viewBox="196 36 182 190">
      <defs><linearGradient id={id} x2="0" y2="1"><stop stopColor="#FFE69A" /><stop offset="1" stopColor="#FFC65A" /></linearGradient><clipPath id={`${id}c`}><rect x="224" y="54" width="126" height="148" rx="13" /></clipPath></defs>
      <rect x="212" y="42" width="150" height="172" rx="22" fill={dark ? '#3E2357' : '#9C3D69'} /><rect x="224" y="54" width="126" height="148" rx="13" fill={`url(#${id})`} />
      <g clipPath={`url(#${id}c)`} fill={PERSON}><circle cx="287" cy="124" r="25" /><path d="M239 210v-14a48 42 0 0 1 96 0v14z" /><path d="M224 54h42c-2 34-16 56-42 66zM350 54h-42c2 34 16 56 42 66z" fill="#F6A07E" /></g>
      <rect x="200" y="206" width="174" height="15" rx="7.5" fill={dark ? '#2F1A47' : '#7E2B57'} />
    </svg>
  );
}
/** A small window with somebody in it, or dark when they are not part of it. */
export function Person({ dark, size, on = true, child }: { dark: boolean; size: number; on?: boolean; child?: boolean }) {
  const p = palette(dark);
  const id = useId();
  return (
    <svg className="person" aria-hidden="true" width={size} height={Math.round(size * 1.18)} viewBox="0 0 80 94">
      <clipPath id={id}><rect x="7" y="7" width="66" height="80" rx="8" /></clipPath>
      <rect width="80" height="94" rx="14" fill={dark ? '#3E2357' : '#9C3D69'} /><rect x="7" y="7" width="66" height="80" rx="8" fill={on ? '#FFD36E' : p.second.window} />
      {on && <g clipPath={`url(#${id})`}><g transform={`translate(40 88) scale(${child ? 0.8 : 1})`} fill={PERSON}><circle cy="-46" r="14.5" /><path d="M-28 0v-8a28 25 0 0 1 56 0v8z" /></g></g>}
    </svg>
  );
}
const Walker = () => <><circle cy="-41" r="10" /><path d="M-15 0v-10a15 16 0 0 1 30 0V0z" /></>;
/** Plays once: the child walks to the other home, the light goes out here and comes on there. Without motion it shows the end. */
export function WalkScene({ dark, label }: SceneProps) {
  const p = palette(dark);
  const [x, y, size] = [306, 338, 0.62];
  return (
    <Frame dark={dark} label={label} box={[390, 560, 0]} skyHeight={440} className="walk" open>
      {({ hill, glow }) => <>
        {dark ? <Stars /> : <><Light dark={false} x={60} y={200} /></>}
        <Hills dark={dark} hill={hill} open behind={<ellipse className="arrives" cx={x} cy={317} rx={78} ry={58} fill={glow} />}
          lit={<g className="arrives"><g transform={`translate(${x} ${y}) scale(${size})`}>
            <rect x="-42" y="-56" width="38" height="42" rx="7" fill={p.first.window} /><circle cy="-80" r="8" fill={p.first.window} />
            <g transform="translate(-23 -6)" fill={PERSON}><circle cy="-39" r="8" /><path d="M-14-8v-6a14 13 0 0 1 28 0v6z" /></g></g></g>}>
          <House x={84} y={424} size={0.86} colors={p.first} />
          <g className="leaves" transform="translate(84 424) scale(.86)" fill={p.second.window}><rect x="-42" y="-56" width="38" height="42" rx="7" /><circle cy="-80" r="8" /></g>
          <g className="walker" fill={p.walker}><g className="pace"><Walker /></g></g>
        </Hills>
      </>}
    </Frame>
  );
}
export function LetterScene({ dark, label }: SceneProps) {
  const p = palette(dark);
  return (
    <Frame dark={dark} label={label} box={[390, 470, 90]} skyHeight={350} className="letter" open>
      {({ hill, glow }) => <>
        {dark ? <Stars /> : <Light dark={false} x={70} y={190} />}
        <Hills dark={dark} hill={hill} open far={{ ...p.second, window: p.first.window }}>
          <House x={96} y={424} size={1} colors={p.first} child glow={glow} />
          <g transform="translate(236 372) rotate(-8)"><rect x="-29" y="-20" width="58" height="40" rx="7" fill={p.letter} stroke="#8E3F6B" strokeWidth="3" /><path d="M-26-16L0 5L26-16" fill="none" stroke="#8E3F6B" strokeWidth="3.5" strokeLinecap="round" strokeLinejoin="round" /></g>
        </Hills>
      </>}
    </Frame>
  );
}
/** One of the two answers to "Where does your child sleep?" */
export function HomesPicture({ dark, two }: { dark: boolean; two: boolean }) {
  const id = useId();
  const p = palette(dark);
  const h = p.hills;
  const side = 'H1790V482H-1400V';
  return (
    <svg className="scene open" aria-hidden="true" viewBox="0 246 390 236" preserveAspectRatio="xMidYMax meet">
      <defs><radialGradient id={id}><stop stopColor={p.glow} stopOpacity={p.glowStrength} /><stop offset="1" stopColor="#FFD98A" stopOpacity="0" /></radialGradient></defs>
      {two ? <>
        <path d={`M0 392C120 350 250 380 390 346${side}392z`} fill={h[0]?.[0]} /><House x={300} y={384} size={0.7} colors={p.second} />
        <path d={`M0 430C120 396 260 420 390 384${side}430z`} fill={h[1]?.[0]} />
        <path d="M290 390C262 410 250 420 188 432" fill="none" stroke={p.path} strokeWidth="7" strokeLinecap="round" strokeDasharray="1 15" />
        <House x={116} y={448} size={1.02} colors={p.first} child glow={`url(#${id})`} /><path d={`M0 458C120 440 260 448 390 440${side}458z`} fill={h[2]?.[0]} />
      </> : <>
        <path d={`M0 420C120 384 260 392 390 412${side}420z`} fill={h[0]?.[1]} /><House x={196} y={428} size={1.05} colors={p.second} /><path d={`M0 440C120 420 260 424 390 442${side}440z`} fill={h[1]?.[1]} />
      </>}
    </svg>
  );
}
const MEADOW = 'M0 306C120 288 280 292 390 312C520 334 900 300 1790 316V380H-1400V316C-700 340-120 324 0 306z';
function Low({ dark, label, sky, children }: SceneProps & { sky: number; children: ReactNode }) {
  return (
    <Frame dark={dark} label={label} box={[390, 380, 0]} skyHeight={sky} className="low" open>
      {() => children}
    </Frame>
  );
}
/** A small house that is still being built. The first window is lit once there is something to try. */
function Site({ dark, lit }: { dark: boolean; lit: boolean }) {
  const p = palette(dark);
  const [beam, wood] = dark ? ['#B67E50', '#D9A06B'] : ['#A96C3D', '#C98A55'];
  return (
    <>
      <path d="M0-150V-88" stroke={beam} strokeWidth="8" /><path d="M-46-112H46" stroke={beam} strokeWidth="7" />
      {[10, 38, 66].map((x) => <rect key={x} x={x} y="-84" width="8" height="78" fill={wood} />)}
      <rect x="-74" y="-84" width="78" height="78" fill={p.first.wall} /><rect x="-80" y="-92" width="160" height="9" rx="2" fill={beam} /><rect x="-86" y="-8" width="172" height="10" rx="3" fill={beam} />
      <path d="M0-154L92-84" stroke={wood} strokeWidth="9" strokeLinecap="round" /><path d="M-94-84L0-156" stroke={p.first.roof} strokeWidth="17" strokeLinecap="round" />
      <rect className="window" x="-58" y="-68" width="40" height="42" rx="7" fill={lit ? p.first.window : p.second.window} />
      <path d="M98 0L64-122M130 0L96-122M98-14h26M92-33h26M87-52h26M82-71h26M76-90h26M71-109h26" fill="none" stroke={p.first.roof2} strokeWidth="5" strokeLinecap="round" />
      <rect x="-154" y="-9" width="56" height="9" rx="2" fill={wood} /><rect x="-148" y="-19" width="50" height="9" rx="2" fill={beam} /><rect x="-140" y="-29" width="38" height="9" rx="2" fill={wood} />
    </>
  );
}
export function LabsScene({ dark, label, lit }: SceneProps & { lit: boolean }) {
  const p = palette(dark);
  const id = useId();
  return (
    <Low dark={dark} label={label} sky={330}>
      <defs><linearGradient id={id} gradientUnits="userSpaceOnUse" x2="0" y1="295" y2="380"><stop stopColor={p.hills[2]?.[0]} /><stop offset="1" stopColor={p.hills[2]?.[1]} /></linearGradient><radialGradient id={`${id}g`}><stop stopColor={p.glow} stopOpacity={p.glowStrength} /><stop offset="1" stopColor="#FFD98A" stopOpacity="0" /></radialGradient></defs>
      {dark ? <Stars dy={-58} /> : <Cloud x={66} y={142} size={0.6} color="#fff" opacity={0.8} />}
      <path d="M0 286C90 262 250 262 390 290C520 316 900 280 1790 300V380H-1400V300C-700 330-90 310 0 286z" fill={p.hills[0]?.[0]} /><path d={MEADOW} fill={`url(#${id})`} />
      <g transform="translate(190 310)">{lit && <ellipse cx="-34" cy="-48" rx="104" ry="80" fill={`url(#${id}g)`} />}<Site dark={dark} lit={lit} /></g>
    </Low>
  );
}
/** The same house without a sky, next to the list of settings on a computer. */
export function LabsPicture({ dark, label, lit }: SceneProps & { lit: boolean }) {
  return (
    <svg className="labs-picture" role="img" aria-label={label} viewBox="0 0 640 236">
      <path d="M0 236C120 178 250 196 340 206S560 190 640 236z" fill={dark ? '#6E4289' : '#C4ABE2'} opacity=".55" /><g transform="translate(310 216)"><Site dark={dark} lit={lit} /></g>
    </svg>
  );
}
export function SchoolScene({ dark, label }: SceneProps) {
  const p = palette(dark);
  const c = p.first;
  const id = useId();
  return (
    <Low dark={dark} label={label} sky={330}>
      <defs><linearGradient id={id} gradientUnits="userSpaceOnUse" x2="0" y1="295" y2="380"><stop stopColor={p.hills[2]?.[0]} /><stop offset="1" stopColor={p.hills[2]?.[1]} /></linearGradient></defs>
      {dark ? <Stars dy={-100} /> : <Cloud x={300} y={120} size={0.7} color="#fff" opacity={0.75} />}
      <path d="M0 286C90 262 250 262 390 290C520 316 900 280 1790 300V380H-1400V300C-700 330-90 310 0 286z" fill={p.hills[0]?.[0]} /><path d={MEADOW} fill={`url(#${id})`} />
      <g transform="translate(195 300)">
        <path d="M-3-192v34" stroke={c.roof2} strokeWidth="5" /><path d="M0-192h34l-9 10l9 10H0z" fill={dark ? '#FFC59A' : '#5B3691'} />
        <rect x="-135" y="-84" width="270" height="84" fill={c.wall2} /><path d="M-46 0V-112L0-150L46-112V0z" fill={c.wall} />
        <path d="M-60-106L0-156L60-106" fill="none" stroke={c.roof} strokeWidth="16" strokeLinecap="round" strokeLinejoin="round" /><path d="M-142-86H-52M52-86H142" stroke={c.roof} strokeWidth="14" strokeLinecap="round" />
        <circle cy="-98" r="17" fill="#fff" /><path d="M0-107v9l7 5" fill="none" stroke={c.roof2} strokeWidth="4" strokeLinecap="round" strokeLinejoin="round" />
        {[-122, -84, 56, 94].map((x) => <rect key={x} x={x} y="-62" width="28" height="34" rx="5" fill={c.window} />)}<path d="M-19 0v-34a19 19 0 0 1 38 0V0z" fill={c.roof2} />
      </g>
    </Low>
  );
}
export function SizesScene({ dark, label, shirt, trousers, jacket }: SceneProps & { shirt: string; trousers: string; jacket: string }) {
  const p = palette(dark);
  const id = useId();
  const line = dark ? '#FFE6C2' : '#7E2B57';
  const words = (x: number, y: number, text: string, fill: string) => <text x={x} y={y} fill={fill}>{text}</text>;
  return (
    <Low dark={dark} label={label} sky={340}>
      <defs><linearGradient id={id} gradientUnits="userSpaceOnUse" x2="0" y1="285" y2="380"><stop stopColor={p.hills[2]?.[0]} /><stop offset="1" stopColor={p.hills[2]?.[1]} /></linearGradient></defs>
      {dark ? <Stars dy={-120} /> : <Cloud x={318} y={84} size={0.7} color="#fff" opacity={0.7} />}
      <path d="M-1400 60C-600 80-105 74-5 118C100 150 290 150 395 112C510 70 900 90 1790 60" fill="none" stroke={line} strokeWidth="3.5" />
      <path d="M42 134l-26 20l14 26l14-8v66h56v-66l14 8l14-26l-26-20h-14a14 12 0 0 1-32 0z" fill={dark ? '#FFC59A' : '#C4577C'} />{words(72, 214, shirt, dark ? '#2A1740' : '#fff')}
      <path d="M150 142h64l6 104h-26l-10-66l-10 66h-28z" fill={dark ? '#8D7CC2' : '#7A5AAE'} />{words(182, 176, trousers, '#fff')}
      <path d="M262 138l-28 22l14 30l14-9v72h30v-114zM296 139v114h30v-72l14 9l14-30l-28-22z" fill={dark ? '#E27F8A' : '#E08A5C'} />{words(294, 226, jacket, '#2A1740')}
      {[[44, 132], [100, 137], [156, 143], [208, 143], [262, 139], [326, 131]].map(([x = 0, y = 0]) => <rect key={x} x={x - 3} y={y - 9} width="6" height="18" rx="3" fill={line} />)}
      <path d="M0 300C110 278 270 282 390 304C520 328 900 296 1790 310V380H-1400V310C-700 336-110 322 0 300z" fill={`url(#${id})`} />
    </Low>
  );
}
export function PapersPicture({ dark }: { dark: boolean }) {
  return (
    <svg className="papers-picture" aria-hidden="true" viewBox="0 0 342 150">
      <g transform="rotate(-6 120 80)"><rect x="66" y="14" width="104" height="120" rx="8" fill={dark ? '#C9BFE6' : '#D9CEF2'} /></g><g transform="rotate(5 220 80)"><rect x="168" y="12" width="104" height="120" rx="8" fill={dark ? '#FFD9B0' : '#FFD3A8'} /></g>
      <rect x="118" y="8" width="104" height="126" rx="8" fill={dark ? '#FFE9D2' : '#FFFFFF'} stroke="#EBDCE2" strokeWidth={dark ? 0 : 2} /><path d="M136 34h68M136 50h48" stroke={PERSON} strokeWidth="6" strokeLinecap="round" /><circle cx="170" cy="84" r="17" fill={dark ? '#F8B08C' : '#E08A5C'} />
      <path d="M34 92h274v46a12 12 0 0 1-12 12H46a12 12 0 0 1-12-12z" fill={dark ? '#5A4C97' : '#5B3691'} /><rect x="146" y="108" width="50" height="12" rx="6" fill={dark ? '#FFC59A' : '#FFD3A8'} />
    </svg>
  );
}
