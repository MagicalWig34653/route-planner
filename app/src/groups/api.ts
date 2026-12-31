// Groups as the service hands them out.
import type { LonLat } from '../planner/types';

export type Joining = 'open' | 'request' | 'invite';
export type Role = 'leader' | 'member';
export type State = 'proposed' | 'approved' | 'returned';

/** What everybody with an account may know of a group. */
export interface Public { id: number; name: string; description: string; join: Joining; members: number }
export type Own = Public & { role: Role; waiting: number };
export type Other = Public & { requested: boolean };
export interface Groups { mine: Own[]; others: Other[] }

export interface Folder { id: number; name: string }
export interface Member { id: number; name: string; role: Role; is_you: boolean }
export interface Tour { id: number; folder_id: number | null; name: string; by: string; is_yours: boolean; meeting_point: string; state: State; reason: string | null; bike: 'road' | 'gravel'; length_m: number; climb_m: number | null; minutes: number }
export type FullTour = Tour & { group_id: number; group: string; is_leader: boolean; folders: Folder[]; course: LonLat[] };

/** A group as its members see it, and as everybody else does: then without the lists. */
export type Group = Public & { role: Role | null; requested?: boolean; people?: Member[]; requests?: { id: number; name: string }[]; has_link?: boolean; folders?: Folder[]; tours?: Tour[] };

export const WAYS_IN: { value: Joining; text: string; hint: string }[] = [
  { value: 'open', text: 'Sofort', hint: 'Wer will, ist gleich dabei.' },
  { value: 'request', text: 'Auf Anfrage', hint: 'Wer verantwortlich ist, nimmt auf.' },
  { value: 'invite', text: 'Nur mit Einladungslink', hint: 'Nur wer den Link bekommt.' },
];
