// SPDX-License-Identifier: AGPL-3.0-or-later
// Copying, cutting and pasting. The clipboard of the device is read only when somebody presses “Paste”,
// and Family keeps none of its own.
/** What is pasted into one line: no control characters, no line breaks, and never longer than there is room for. */
export function clean(text: string, room: number): string {
  const line = text.replace(/[\r\n\t\u2028\u2029]+/g, ' ').replace(/[\u0000-\u001f\u007f-\u009f\u200e\u200f\u202a-\u202e\u2066-\u2069]/g, '');
  return [...line].reduce((all, c) => (all.length + c.length <= room ? all + c : all), '');
}
const SHOWN = 24;
/** What a short message repeats of it. */
export function short(text: string): string {
  const line = text.replace(/\s+/g, ' ').trim();
  const all = [...line];
  return `“${all.length > SHOWN ? `${all.slice(0, SHOWN).join('').replace(/[\s,;:.]+$/, '')}…` : line}”`;
}
/** The words of one entry, with a comma between its parts. */
export const join = (parts: readonly string[]): string => parts.map((p) => p.replace(/\s+/g, ' ').trim()).filter(Boolean).join(', ').replace(/(?:\s*,)+\s*/g, ', ').replace(/^, |, $/g, '');

export type Words = HTMLInputElement;
/** A field for words. Times, dates and secrets keep only the menu of the device. */
export const isWords = (e: unknown): e is Words => e instanceof HTMLInputElement && ['text', 'search'].includes(e.type) && !e.disabled;
export const mayChange = (e: Words): boolean => !e.readOnly;

const ENTRY = 'li, tr';
const LINE = `${ENTRY}, h1, h2, h3, p, label, dt, dd`;
function wordsOf(e: Element): string {
  const walk = document.createTreeWalker(e, NodeFilter.SHOW_ELEMENT | NodeFilter.SHOW_TEXT, (n) => (n instanceof Element ? (n.matches('[aria-hidden="true"], svg') ? NodeFilter.FILTER_REJECT : NodeFilter.FILTER_SKIP) : NodeFilter.FILTER_ACCEPT));
  const parts: { of: Node | null; text: string }[] = [];
  while (walk.nextNode()) {
    const { parentNode, nodeValue } = walk.currentNode;
    const before = parts[parts.length - 1];
    if (before && before.of === parentNode) before.text += nodeValue ?? ''; else parts.push({ of: parentNode, text: nodeValue ?? '' });
  }
  return e.matches(ENTRY) ? join(parts.map((p) => p.text)) : parts.map((p) => p.text).join('').replace(/\s+/g, ' ').trim();
}
/** Every whole line that a selection touches, each one once. */
export function linesOf(range: Range, page: Element): string[] {
  const from = range.startContainer instanceof Element ? range.startContainer : range.startContainer.parentElement;
  const near = from?.closest(ENTRY) ?? from?.closest(LINE);
  const inside = [...page.querySelectorAll(LINE)].filter((e) => {
    if (!range.intersectsNode(e) || e.parentElement?.closest(ENTRY)) return false;
    const own = document.createRange();
    own.selectNodeContents(e);
    if (range.compareBoundaryPoints(Range.START_TO_START, own) > 0) own.setStart(range.startContainer, range.startOffset);
    if (range.compareBoundaryPoints(Range.END_TO_END, own) < 0) own.setEnd(range.endContainer, range.endOffset);
    return own.toString().trim() !== '';
  });
  const lines = inside.length ? inside : near ? [near] : [];
  return lines.map(wordsOf).filter(Boolean);
}
/** Gives text to the clipboard of the device. False when the browser does not allow it. */
export async function give(text: string): Promise<boolean> {
  try { await navigator.clipboard.writeText(text); return true; } catch {
    const fill = (e: ClipboardEvent) => { e.clipboardData?.setData('text/plain', text); e.preventDefault(); e.stopPropagation(); };
    document.addEventListener('copy', fill, { capture: true, once: true });
    try { return document.execCommand('copy'); } catch { return false; } finally { document.removeEventListener('copy', fill, { capture: true }); }
  }
}
/** Null when the browser does not allow it. */
export async function take(): Promise<string | null> {
  try { return await navigator.clipboard.readText(); } catch { return null; }
}
/** Changes a field the way typing does, so that undo takes it back. */
export function put(field: Words, from: number, to: number, text: string): void {
  field.focus({ preventScroll: true });
  field.setSelectionRange(from, to);
  let done = false;
  try { done = text ? document.execCommand('insertText', false, text) : document.execCommand('delete'); } catch { done = false; }
  if (done) return;
  field.setRangeText(text, from, to, 'end');
  field.dispatchEvent(new InputEvent('input', { bubbles: true, inputType: text ? 'insertFromPaste' : 'deleteByCut', data: text || null }));
}
