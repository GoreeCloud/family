// SPDX-License-Identifier: AGPL-3.0-or-later
import type { ReactNode } from 'react';
function Line({ d, children, size = 22, weight = 2.2 }: { d: string; children?: ReactNode; size?: number; weight?: number }) {
  return (
    <svg aria-hidden="true" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={weight} strokeLinecap="round" strokeLinejoin="round">
      {children}<path d={d} />
    </svg>
  );
}
export const TodayIcon = () => <Line d="M5 7h14M5 12h14M5 17h9" />;
export const CalendarIcon = () => <Line d="M8 3v4M16 3v4M4 11h16"><rect x="3.5" y="5" width="17" height="15.5" rx="4.5" /></Line>;
export const ChildIcon = () => <Line d="M5 20.500a7 6.500 0 0 1 14 0"><circle cx="12" cy="8.5" r="4" /></Line>;
export const TodoIcon = () => <Line d="M4 7l1.700 1.700L9 5.500M4 16.500l1.700 1.700L9 15M13 7.500h7M13 17h7" />;
export const RequestsIcon = () => <Line d="M4 8h14l-3.500-3.500M20 16H6l3.500 3.500" />;
export const SettingsIcon = () => <Line d="M4 7h9M19 7h1M4 17h1M11 17h9"><circle cx="16" cy="7" r="2.6" /><circle cx="8" cy="17" r="2.6" /></Line>;
export const AddIcon = ({ size = 26, weight = 2.6 }: { size?: number; weight?: number }) => <Line d="M12 5v14M5 12h14" size={size} weight={weight} />;
export const BackIcon = () => <Line d="M14.500 5L7.500 12l7 7" />;
export const NextIcon = ({ size = 22 }: { size?: number }) => <Line d="M9.500 5l7 7l-7 7" size={size} />;
export const CloseIcon = () => <Line d="M6 6l12 12M18 6L6 18" />;
export const SearchIcon = () => <Line d="M16 16l4.500 4.500" size={20}><circle cx="11" cy="11" r="6.5" /></Line>;
export const PhoneIcon = () => <Line d="M6 4h3.500l1.500 4.500-2 1.500a11 11 0 0 0 5 5l1.500-2 4.500 1.500V18a2 2 0 0 1-2 2A15.500 15.500 0 0 1 4 6a2 2 0 0 1 2-2z" />;
export const NoCloudIcon = () => <Line d="M7 18h10a4 4 0 0 0 1-7.900A6 6 0 0 0 7.500 8.500M5.500 10.500A4 4 0 0 0 7 18M4 4l16 16" weight={2.1} />;
export function Choice({ on }: { on: boolean }) {
  return <svg className={on ? 'choice on' : 'choice'} aria-hidden="true" width="26" height="26" viewBox="0 0 26 26"><circle cx="13" cy="13" r="11.5" />{on && <circle className="mark" cx="13" cy="13" r="6" />}</svg>;
}
export function CheckCircle({ done }: { done: boolean }) {
  return (
    <svg className={done ? 'check done' : 'check'} aria-hidden="true" width="28" height="28" viewBox="0 0 28 28">
      <circle cx="14" cy="14" r={done ? 14 : 12.5} />
      {done && <path d="M8.500 14.500l4 4l7-8.500" fill="none" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" />}
    </svg>
  );
}
