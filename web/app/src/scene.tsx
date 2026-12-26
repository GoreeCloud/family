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
  walker: string; cloud: string; letter: string;
}
const house = (wall: string, wall2: string, roof: string, roof2: string, window: string): HouseColors => ({ wall, wall2, roof, roof2, window });
const EVENING: Palette = {
  sky: ['#2A2560', '#6A4691', '#E27F8A', '#FFC08F'],
  hills: [['#A65C8E', '#6B4185'], ['#6E4289', '#3A2A66'], ['#40306F', '#1C183F']],
  path: '#F3B79B', glow: '#FFD98A', glowStrength: 0.65,
  first: house('#FFE3C9', '#F2B49C', '#8E3F6B', '#6A2F5E', '#FFD36E'), second: house('#B77BA8', '#8B5796', '#55376F', '#43306A', '#6A4486'),
  keyFirst: house('#FFE3C9', '#F2B49C', '#C26A86', '#A34E78', '#FFC94F'), keySecond: house('#8D7CC2', '#7464AE', '#5A4C97', '#4A3E86', '#39336B'),
  walker: '#FFE3B0', cloud: '#8A6AA8', letter: '#FFE9D2',
};
const MORNING: Palette = {
  sky: ['#A9C4FF', '#CFD3FF', '#F3DDF2', '#FFE6D0'],
  hills: [['#D3BDEB', '#C4ABE2'], ['#BBA0DE', '#A98BD2'], ['#EAD3E6', '#FFF7F2']],
  path: '#FFF3E4', glow: '#FFF3C9', glowStrength: 0.9,
  first: house('#FFF1E2', '#FFCDAE', '#C4577C', '#9C3D69', '#FFC94F'), second: house('#A98BD0', '#8E70BC', '#6A4A9C', '#553A85', '#7A5AAE'),
  keyFirst: house('#FFD9BC', '#FFB994', '#C4577C', '#9C3D69', '#FFF0B8'), keySecond: house('#A594D6', '#8D79C4', '#6A54A8', '#574393', '#D9CEF2'),
  walker: '#4A2A5E', cloud: '#FFFFFF', letter: '#FFFFFF',
};
/** The near house is where the child is, with the light on. The far one is dark. */
const nearAndFar = (p: Palette, at: Slot): [HouseColors, HouseColors] => at === 'A'
  ? [p.first, p.second]
  : [{ ...p.second, window: p.first.window }, { ...p.first, window: p.second.window }];
const palette = (dark: boolean) => (dark ? EVENING : MORNING);
const PERSON = '#4A2A5E';

function House({ x, y, size, colors, child, glow }: { x: number; y: number; size: number; colors: HouseColors; child?: boolean; glow?: string }) {
  const id = useId();
  const c = colors;
  return (
    <>
      {child && glow && <ellipse cx={x} cy={y - 34 * size} rx={104 * size} ry={80 * size} fill={glow} />}
      <g transform={`translate(${x} ${y}) scale(${size})`}>
        <defs>
          <linearGradient id={`${id}w`}><stop stopColor={c.wall} /><stop offset="1" stopColor={c.wall2} /></linearGradient>
          <linearGradient id={`${id}r`} gradientUnits="userSpaceOnUse" x1="-66" x2="66"><stop stopColor={c.roof} /><stop offset="1" stopColor={c.roof2} /></linearGradient>
        </defs>
        <rect x="24" y="-118" width="15" height="34" rx="3" fill={c.roof2} />
        <path d="M-54 2V-66L0-110L54-66V2z" fill={`url(#${id}w)`} />
        <path d="M-66-60L0-114L66-60" fill="none" stroke={`url(#${id}r)`} strokeWidth="15" strokeLinecap="round" strokeLinejoin="round" />
        <rect x="-42" y="-56" width="38" height="42" rx="7" fill={c.window} />
        {child && <g transform="translate(-23 -6)" fill={PERSON}><circle cy="-39" r="8" /><path d="M-14-8v-6a14 13 0 0 1 28 0v6z" /></g>}
        <path d="M12 2V-32a13 13 0 0 1 26 0V2z" fill={c.roof2} /><circle cx="33" cy="-15" r="2" fill={c.window} /><circle cy="-80" r="8" fill={c.window} />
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

function Frame({ dark, label, box, skyHeight, className, crop = 'xMidYMin meet', children }: { dark: boolean; label: string; box: readonly [number, number, number]; skyHeight: number; className: string; crop?: string; children: (ids: { hill: (n: number) => string; glow: string }) => ReactNode }) {
  const id = useId();
  const p = palette(dark);
  const [width, height, top] = box;
  return (
    <svg className={`scene ${className}`} role="img" aria-label={label} viewBox={`0 ${top} ${width} ${height}`} preserveAspectRatio={crop}>
      <defs>
        <linearGradient id={`${id}s`} x2="0" y2="1">{p.sky.map((c, i) => <stop key={c} offset={[0, 0.45, 0.78, 1][i]} stopColor={c} />)}</linearGradient>
        <radialGradient id={`${id}g`}><stop stopColor={p.glow} stopOpacity={p.glowStrength} /><stop offset="1" stopColor="#FFD98A" stopOpacity="0" /></radialGradient>
        {p.hills.map(([a, b], i) => <linearGradient key={a} id={`${id}h${i}`} x2="0" y2="1"><stop stopColor={a} /><stop offset="1" stopColor={b} /></linearGradient>)}
      </defs>
      <rect y={top} width={width} height={skyHeight} fill={`url(#${id}s)`} />
      {children({ hill: (n) => `url(#${id}h${n})`, glow: `url(#${id}g)` })}
    </svg>
  );
}
function Hills({ dark, hill, far, path = true, children }: { dark: boolean; hill: (n: number) => string; far?: HouseColors | null; path?: boolean; children?: ReactNode }) {
  const p = palette(dark);
  return (
    <>
      <path d="M0 330C70 286 150 296 220 318S340 330 390 296V560H0z" fill={hill(0)} />
      {far !== null && <House x={306} y={338} size={0.62} colors={far ?? p.second} />}
      <path d="M0 392C90 360 170 372 240 352S350 326 390 338V560H0z" fill={hill(1)} />
      {path && <path d="M300 344C250 366 330 384 262 404S190 420 176 446" fill="none" stroke={p.path} strokeWidth="7" strokeLinecap="round" strokeDasharray="1 15" />}
      <path d="M0 424C60 408 130 414 200 432S330 456 390 430V560H0z" fill={hill(2)} />
      {children}
    </>
  );
}
function WideHills({ dark, hill, glow, at, home }: { dark: boolean; hill: (n: number) => string; glow: string; at: Slot; home: readonly boolean[] | undefined }) {
  const p = palette(dark);
  const [near, far] = nearAndFar(p, at);
  return (
    <>
      <path d="M0 470C180 380 380 400 560 440S810 470 960 420V800H0z" fill={hill(0)} />
      {!home && <House x={770} y={470} size={1.02} colors={far} />}
      <path d="M0 560C220 500 420 530 620 500S800 470 960 480V800H0z" fill={hill(1)} />
      {!home && <path d="M752 482C640 520 800 552 640 582S470 606 430 640" fill="none" stroke={p.path} strokeWidth="10" strokeLinecap="round" strokeDasharray="1 22" />}
      <path d="M0 620C160 590 330 600 520 632S800 680 960 640V800H0z" fill={hill(2)} />
      {home ? <g transform="translate(145 -40) scale(1.6)"><OneHouse dark={dark} glow={glow} home={home} /></g> : <House x={300} y={622} size={1.8} colors={near} child glow={glow} />}
    </>
  );
}
interface SceneProps { dark: boolean; label: string }
export function TodayScene({ dark, label, at }: SceneProps & { at: Slot }) {
  const [near, far] = nearAndFar(palette(dark), at);
  return (
    <Frame dark={dark} label={label} box={[390, 560, 0]} skyHeight={440} className="tall">
      {({ hill, glow }) => <>
        {dark ? <Stars /> : <><Light dark={false} x={318} y={196} /><Cloud x={210} y={240} size={0.8} color="#fff" opacity={0.75} /><Cloud x={70} y={214} size={0.6} color="#fff" opacity={0.6} /></>}
        <Hills dark={dark} hill={hill} far={far}><House x={108} y={424} size={1.12} colors={near} child glow={glow} /></Hills>
      </>}
    </Frame>
  );
}
/** For a computer and, centered, for a tablet. With `home` it shows one house. */
export function WideScene({ dark, label, moon, at = 'A', home, centered }: SceneProps & { moon?: boolean; at?: Slot; home?: readonly boolean[] | undefined; centered?: boolean }) {
  return (
    <Frame dark={dark} label={label} box={[960, 800, 0]} skyHeight={640} className="wide" crop={centered ? 'xMidYMax slice' : 'xMinYMax slice'}>
      {({ hill, glow }) => <>
        {dark ? <><Stars dx={2.4} dy={70} from={420} />{moon && <Light dark x={620} y={190} />}</> : centered ? <><Light dark={false} x={800} y={270} /><Cloud x={530} y={370} size={1} color="#fff" opacity={0.75} /></> : <><Light dark={false} x={640} y={250} /><Cloud x={470} y={300} size={1.3} color="#fff" opacity={0.75} /><Cloud x={790} y={240} size={1} color="#fff" opacity={0.6} /></>}
        <WideHills dark={dark} hill={hill} glow={glow} at={at} home={home} />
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
      <ellipse cx="195" cy="352" rx="190" ry="128" fill={glow} />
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
