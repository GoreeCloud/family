// SPDX-License-Identifier: AGPL-3.0-or-later
// Keeps asking for the plans until they are here.
import { useCallback, useEffect, useRef, useState } from 'react';
import { CHECK, failed, HERE, PATIENCE, trying, WAITING, within, type Arrival, type Plans } from './waiting.ts';

export interface Arriving { readonly now: Arrival; /** They came a moment ago, after a wait. */ readonly fresh: boolean; readonly tryNow: () => void }
export function useArrival(plans: Plans, offline: boolean): Arriving {
  const [now, setNow] = useState<Arrival>(() => (plans.ready ? HERE : WAITING));
  const [before, setBefore] = useState(now.is);
  const [fresh, setFresh] = useState(false);
  if (before !== now.is) { setBefore(now.is); setFresh(now.is === 'here'); }
  useEffect(() => { if (!fresh) return; const t = setTimeout(() => setFresh(false), 2_000); return () => clearTimeout(t); }, [fresh]);
  const turn = useRef(0);
  const open = useRef(false);
  const ask = useCallback(async () => {
    const mine = (turn.current += 1);
    setNow(trying);
    try {
      const answer = plans.load();
      // An answer that comes too late still counts.
      answer.then(() => { if (open.current) setNow(HERE); }, () => undefined);
      await within(answer, PATIENCE);
    } catch {
      const works = await within(plans.reach(), CHECK).catch(() => false);
      if (mine === turn.current) setNow((n) => failed(n, Date.now(), works));
    }
  }, [plans]);
  // Once at the start, and again when a connection comes back. Without one, nothing is asked.
  useEffect(() => {
    if (offline) return;
    open.current = true;
    void ask();
    return () => { open.current = false; turn.current += 1; };
  }, [ask, offline]);
  const next = now.is === 'silent' && !now.trying && !offline ? now.next : null;
  useEffect(() => {
    if (next === null) return;
    const t = setTimeout(() => void ask(), Math.max(0, next - Date.now()));
    return () => clearTimeout(t);
  }, [next, ask]);
  return { now, fresh, tryNow: () => void ask() };
}
