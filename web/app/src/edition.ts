// SPDX-License-Identifier: AGPL-3.0-or-later
// What differs between the app and its public demo. Each has an entry of its own and takes only its own parts,
// so what belongs to one is not in the files of the other.
import type { ReactNode } from 'react';
import type { Shared } from './parts.tsx';
import type { Plans } from './waiting.ts';
export interface Edition {
  readonly name: string;
  /** The title of its first page. */
  readonly title: string;
  readonly Start: (props: { s: Shared }) => ReactNode;
  readonly plans: Plans;
  /** Special cases to look at, from the address. The demo has none. */
  readonly options: URLSearchParams;
  /** Above every page but the first. */
  readonly strip?: ReactNode;
  /** Next to everything that can be typed into. */
  readonly note?: string;
}
