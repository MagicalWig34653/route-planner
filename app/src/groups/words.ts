// What groups say to people.
import { count } from '../account/format';
import { length, metres } from '../planner/words';
import type { Tour } from './api';

export const members = (n: number) => count(n, 'Mitglied', 'Mitglieder');
export const figures = ({ length_m, climb_m }: Tour) => `${length(length_m)}${climb_m === null ? '' : `, ${metres(climb_m)} bergauf`}`;

/** A name every computer accepts, for a downloaded file. */
export const fileName = (name: string) =>
  `${name.toLocaleLowerCase('de').replace(/[äöüß]/g, (c) => ({ ä: 'ae', ö: 'oe', ü: 'ue', ß: 'ss' })[c]!).replace(/[^\p{L}\p{N}]+/gu, '-').replace(/^-|-$/g, '') || 'tour'}.gpx`;
