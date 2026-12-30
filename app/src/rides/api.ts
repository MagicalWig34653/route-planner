import type { LonLat } from '../planner/types';
import type { Bike } from '../planner/types';

export type Length = 'long' | 'short';
export interface Way { bike: Bike; length_m: number; climb_m: number | null; minutes: number; starts_at: string; arrives_at: string; course: LonLat[] }
export interface Person { id: number; name: string; length: Length; at_m: number; at: LonLat; time: string; is_you: boolean; is_organizer: boolean }
export interface RideView { ride: { name: string; organizer: string; starts_at: string; long: Way; short: Way | null }; participants: Person[]; you: number | null }
export type OwnRide = RideView & { id: number; link: string };
export interface RideList { rides: { id: number; name: string; starts_at: string; people: number }[] }

export const wayOf = ({ ride }: RideView, length: Length) => (length === 'short' && ride.short) || ride.long;
