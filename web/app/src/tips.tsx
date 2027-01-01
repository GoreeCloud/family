// SPDX-License-Identifier: AGPL-3.0-or-later
// Tips next to the thing they are about. Everything stays usable; one tap ends them all.
import { useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { type Shared, type View } from './parts.tsx';
import { of } from './words.ts';

interface Tip { readonly view: View; readonly beside: string; readonly title: string; readonly text: string }
export function tipsFor({ family }: Shared): readonly Tip[] {
  const { child, names, homes } = family;
  return [
    { view: 'today', beside: '.over', title: 'The light says who is home', text: homes === 2 ? `The bright window is where ${child.name} sleeps tonight. The path leads to the next home.` : 'A bright window means that somebody is home.' },
    homes === 2
      ? { view: 'calendar', beside: '.keys', title: 'Every night has a home', text: `Peach nights are at ${of(names.A)}, violet ones at ${of(names.B)}. Try it: tap any night to see what is planned.` }
      : { view: 'calendar', beside: '.month-head', title: 'A dot means a plan', text: 'Try it: tap any day to see what is planned.' },
    { view: 'child', beside: '.alert', title: 'For when it matters', text: `What everyone should know about ${child.name}, and who to call. It works without a connection.` },
    { view: 'to-do', beside: '.add, .todo .pill', title: 'Something new?', text: homes === 2 ? 'This is where you add an event or ask for nights.' : 'This is where you add an event.' },
  ];
}
interface Spot { left: number; top: number; width: number; arrow: number; above: boolean }
export function TipBubble({ s, tip, at, next, stop, frame }: { s: Shared; tip: Tip; at: number; next: () => void; stop: () => void; frame: RefObject<HTMLDivElement | null> }) {
  const box = useRef<HTMLElement>(null);
  const [spot, setSpot] = useState<Spot | null>(null);
  const total = tipsFor(s).length;
  useLayoutEffect(() => {
    const place = () => {
      const thing = [...(frame.current?.querySelectorAll<HTMLElement>(tip.beside) ?? [])].find((e) => e.offsetWidth > 0);
      if (!thing || !frame.current || !box.current) { setSpot(null); return; }
      const t = thing.getBoundingClientRect();
      const f = frame.current.getBoundingClientRect();
      const width = Math.min(f.width - 32, 23 * parseFloat(getComputedStyle(document.documentElement).fontSize));
      const middle = Math.min(t.left + Math.min(t.width / 2, 60), t.right);
      const left = Math.max(16, Math.min(t.left - 8, f.width - width - 16));
      const height = box.current.offsetHeight;
      const above = t.bottom + height + 24 > innerHeight && t.top - height - 24 > 0;
      setSpot({ left, width, arrow: Math.max(22, Math.min(middle - left - 11, width - 44)), above, top: (above ? t.top - height - 16 : t.bottom + 16) - f.top });
    };
    place();
    const watch = new ResizeObserver(place);
    if (frame.current) watch.observe(frame.current);
    if (box.current) watch.observe(box.current);
    addEventListener('scroll', place, { passive: true });
    return () => { watch.disconnect(); removeEventListener('scroll', place); };
  }, [tip.beside, tip.text, frame]);
  return (
    <aside ref={box} className={`tip${spot?.above ? ' above' : ''}`} aria-label={`Tip ${at + 1} of ${total}`} style={spot ? { left: spot.left, top: spot.top, width: spot.width } : { left: 16, top: 0, visibility: 'hidden' }}>
      <i aria-hidden="true" style={{ left: spot?.arrow ?? 22 }} />
      <strong>{tip.title}</strong><p>{tip.text}</p>
      <div><span>{at + 1} of {total}</span><span>{at + 1 < total && <button type="button" onClick={stop}>No more tips</button>}<button type="button" className="next" onClick={at + 1 < total ? next : stop}>{at + 1 < total ? 'Next' : 'Good'}</button></span></div>
    </aside>
  );
}
