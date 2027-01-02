// SPDX-License-Identifier: AGPL-3.0-or-later
// The menu for selected words: a bar next to them on a touch screen, and the right-click menu with a mouse or keyboard.
// The keys and menus of the device keep working, and Shift with a right click opens the one of the browser.
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode, type RefObject } from 'react';
import { clean, give, isWords, linesOf, mayChange, put, short, take, type Words } from './clipboard.ts';
import { AllIcon, CopyIcon, CutIcon, LineIcon, PasteIcon } from './icons.tsx';

interface Found { readonly text: string; readonly lines: readonly string[]; readonly field: Words | null; readonly from: number; readonly to: number }
interface Open extends Found { readonly how: 'bar' | 'list'; readonly x: number; readonly y: number }
type Act = 'copy' | 'line' | 'cut' | 'paste' | 'all';
const NAMES: Readonly<Record<Act, { label: string; icon: ReactNode; key?: string }>> = {
  copy: { label: 'Copy', icon: <CopyIcon />, key: 'C' }, line: { label: 'Copy line', icon: <LineIcon /> }, cut: { label: 'Cut', icon: <CutIcon />, key: 'X' }, paste: { label: 'Paste', icon: <PasteIcon />, key: 'V' }, all: { label: 'Select all', icon: <AllIcon />, key: 'A' },
};
const APPLE = /mac|iphone|ipad/i.test(navigator.platform);
const keyName = (key: string) => (APPLE ? `⌘${key}` : `Ctrl ${key}`);
/** Room for the handles that a touch screen hangs below selected words. */
const HANDLES = 36;
const EDGE = 16;

function find(page: Element | null, target: EventTarget | null = document.activeElement): Found | null {
  if (!page) return null;
  if (isWords(target)) { const from = target.selectionStart ?? 0; const to = target.selectionEnd ?? 0; return { field: target, from, to, text: target.value.slice(from, to), lines: [] }; }
  const selection = getSelection();
  if (!selection || selection.isCollapsed || !selection.rangeCount) return null;
  const range = selection.getRangeAt(0);
  const text = selection.toString().trim();
  if (!text || !range.intersectsNode(page)) return null;
  return { field: null, from: 0, to: 0, text, lines: linesOf(range, page) };
}
const actsFor = (f: Found): Act[] => (f.field
  ? [...(f.text ? ['copy', ...(mayChange(f.field) ? ['cut'] : [])] as Act[] : []), ...(mayChange(f.field) ? ['paste'] as Act[] : []), ...(f.field.value ? ['all'] as Act[] : [])]
  : ['copy', ...(f.lines.length ? ['line'] as Act[] : []), 'all']);
/** Where the selected words are: the middle of them, and how far up and down they go. */
function placeOf(f: Found): { x: number; /** The middle of the first line, for a menu above. */ first: number; top: number; bottom: number } | null {
  if (f.field) {
    const box = f.field.getBoundingClientRect();
    const style = getComputedStyle(f.field);
    const pen = document.createElement('canvas').getContext('2d');
    let x = box.left + box.width / 2;
    if (pen) { pen.font = `${style.fontWeight} ${style.fontSize} ${style.fontFamily}`; const w = (n: number) => pen.measureText(f.field?.value.slice(0, n) ?? '').width; x = box.left + parseFloat(style.paddingLeft) + (w(f.from) + w(f.to)) / 2 - f.field.scrollLeft; }
    x = Math.max(box.left, Math.min(x, box.right));
    return { x, first: x, top: box.top, bottom: box.bottom };
  }
  const selection = getSelection();
  const boxes = selection?.rangeCount ? [...selection.getRangeAt(0).getClientRects()].filter((b) => b.width > 0) : [];
  if (!boxes.length) return null;
  const bottom = Math.max(...boxes.map((b) => b.bottom));
  const top = Math.min(...boxes.map((b) => b.top));
  const middle = (line: readonly DOMRect[]) => (Math.min(...line.map((b) => b.left)) + Math.max(...line.map((b) => b.right))) / 2;
  return { x: middle(boxes.filter((b) => b.bottom > bottom - 4)), first: middle(boxes.filter((b) => b.top < top + 4)), top, bottom };
}

export function SelectionMenu({ frame, say }: { frame: RefObject<HTMLDivElement | null>; say: (text: string, done?: boolean) => void }) {
  const [open, setOpen] = useState<Open | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const touch = useRef(false);
  const page = useCallback(() => frame.current?.querySelector('main') ?? null, [frame]);
  const close = useCallback(() => setOpen(null), []);

  useEffect(() => {
    let wait: ReturnType<typeof setTimeout> | undefined;
    const inside = (e: Event) => e.target instanceof Node && box.current?.contains(e.target);
    const down = (e: PointerEvent) => { if (inside(e)) return; touch.current = e.pointerType !== 'mouse'; close(); };
    // While somebody is still choosing the words, nothing stands in the way.
    const changed = () => {
      clearTimeout(wait);
      if (!touch.current) return;
      wait = setTimeout(() => { const found = find(page()); setOpen(found?.text ? { ...found, how: 'bar', x: 0, y: 0 } : null); }, 250);
    };
    const menu = (e: MouseEvent) => {
      if (inside(e)) { e.preventDefault(); return; }
      if (!(e.target instanceof Node) || !frame.current?.contains(e.target)) return;
      const field = isWords(e.target) ? e.target : null;
      const found = find(page(), field ?? undefined);
      if (!found || (found.field !== field)) return;
      if (touch.current && e.button !== 2 && (e as PointerEvent).pointerType !== '') { if (field && !found.text) setOpen({ ...found, how: 'bar', x: 0, y: 0 }); return; }
      if (e.shiftKey && e.button === 2) return;
      if (actsFor(found).length === 0) return;
      e.preventDefault();
      const at = placeOf(found);
      const keys = e.button !== 2 && at;
      setOpen({ ...found, how: 'list', x: keys ? at.x : e.clientX, y: keys ? at.bottom : e.clientY });
    };
    document.addEventListener('pointerdown', down, true);
    document.addEventListener('selectionchange', changed);
    document.addEventListener('contextmenu', menu);
    addEventListener('hashchange', close);
    addEventListener('blur', close);
    return () => { clearTimeout(wait); document.removeEventListener('pointerdown', down, true); document.removeEventListener('selectionchange', changed); document.removeEventListener('contextmenu', menu); removeEventListener('hashchange', close); removeEventListener('blur', close); };
  }, [close, frame, page]);

  useLayoutEffect(() => {
    const e = box.current;
    if (!open || !e) return;
    const place = () => {
      const width = e.offsetWidth; const height = e.offsetHeight;
      if (open.how === 'list') {
        e.style.left = `${Math.max(8, Math.min(open.x + 10, innerWidth - width - 8))}px`;
        e.style.top = `${Math.max(8, open.y + 20 + height > innerHeight ? open.y - height - 8 : open.y + 20)}px`;
        return;
      }
      const at = placeOf(open);
      if (!at || at.bottom < 0 || at.top > innerHeight) { e.style.visibility = 'hidden'; return; }
      e.style.visibility = '';
      const gap = open.field ? 14 : HANDLES;
      const above = at.bottom + gap + height > innerHeight - 8 && at.top - 20 - height > 0;
      const x = above ? at.first : at.x;
      const left = Math.max(EDGE, Math.min(x - width / 2, innerWidth - width - EDGE));
      e.classList.toggle('above', above);
      e.style.left = `${left}px`;
      e.style.top = `${above ? at.top - 20 - height : Math.min(at.bottom + gap, innerHeight - height - 8)}px`;
      e.style.setProperty('--roof', `${Math.max(24, Math.min(x - left - 22, width - 68))}px`);
    };
    place();
    if (open.how === 'list') e.querySelector<HTMLElement>('button')?.focus({ preventScroll: true });
    const moved = () => (open.how === 'list' ? close() : place());
    addEventListener('scroll', moved, { passive: true, capture: true });
    addEventListener('resize', moved);
    return () => { removeEventListener('scroll', moved, { capture: true }); removeEventListener('resize', moved); };
  }, [open, close]);

  if (!open) return null;
  const acts = actsFor(open);
  const back = () => { if (open.field) { open.field.focus({ preventScroll: true }); open.field.setSelectionRange(open.from, open.to); } };
  const copy = async (text: string) => {
    const done = await give(text);
    say(done ? `Copied ${short(text)}` : 'This browser does not let Family copy. The keys of your device still work', done);
    return done;
  };
  const run = async (act: Act) => {
    const { field, from, to, text, lines } = open;
    if (act === 'all') {
      if (field) { field.focus({ preventScroll: true }); field.select(); setOpen({ ...open, from: 0, to: field.value.length, text: field.value }); } else {
        const all = page(); if (!all) return;
        getSelection()?.selectAllChildren(all);
        const found = find(page(), null); if (found) setOpen({ ...open, ...found });
      }
      return;
    }
    if (field) back();
    setOpen(null);
    if (act === 'paste') {
      const taken = await take();
      if (!field) return;
      const room = (field.maxLength < 0 ? 10_000 : field.maxLength) - (field.value.length - (to - from));
      const ready = clean(taken ?? '', room);
      if (ready) put(field, from, to, ready); else say(taken === null ? `This browser pastes only with ${keyName('V')} or its own menu` : taken.trim() ? 'There is no room for it here' : 'There are no words to paste');
      return;
    }
    const done = await copy(act === 'line' ? lines.join('\n') : text);
    if (act === 'cut' && field && done) { put(field, from, to, ''); say(`Cut ${short(text)}`, true); }
    if (act !== 'cut' && done) { if (field) field.setSelectionRange(to, to); else getSelection()?.removeAllRanges(); }
  };
  const keys = (e: KeyboardEvent) => {
    const all = [...(box.current?.querySelectorAll('button') ?? [])];
    const at = all.indexOf(document.activeElement as HTMLButtonElement);
    const to = { ArrowDown: at + 1, ArrowUp: at - 1, Home: 0, End: all.length - 1 }[e.key];
    if (to !== undefined) { e.preventDefault(); all[(to + all.length) % all.length]?.focus(); return; }
    if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); back(); close(); return; }
    const act = (e.ctrlKey || e.metaKey) && acts.find((a) => NAMES[a].key === e.key.toUpperCase());
    if (act) { e.preventDefault(); void run(act); }
  };
  const list = open.how === 'list';
  return (
    <div ref={box} className={`selection ${open.how}`} role={list ? 'menu' : 'toolbar'} aria-label="Selected words" onKeyDown={keys} onPointerDown={(e) => e.preventDefault()} onMouseDown={(e) => e.preventDefault()}>
      {acts.map((act) => <button key={act} type="button" role={list ? 'menuitem' : undefined} tabIndex={list ? -1 : undefined} onClick={() => void run(act)}>{NAMES[act].icon}<span>{act === 'line' && open.lines.length > 1 ? 'Copy lines' : NAMES[act].label}</span>{list && NAMES[act].key && <kbd aria-hidden="true">{keyName(NAMES[act].key)}</kbd>}</button>)}
      {!list && <svg className="roof" aria-hidden="true" width="44" height="20" viewBox="0 0 44 20"><path d="M0 20L18.500 4.500a5.500 5.500 0 0 1 7 0L44 20z" /></svg>}
    </div>
  );
}
