// Numbers and messages the way the reader sees them.
import type { Planner, Trouble } from './planner.svelte';
import type { Bike, Surface } from './types';

const number = (digits: number) => new Intl.NumberFormat('de-DE', { minimumFractionDigits: digits, maximumFractionDigits: digits });
const whole = number(0), tenth = number(1);

/** "850 m", "4,3 km", "62 km" */
export const length = (metres: number) => (metres < 995 ? `${whole.format(Math.round(metres / 10) * 10)} m` : metres < 19950 ? `${tenth.format(metres / 1000)} km` : `${whole.format(metres / 1000)} km`);
export const kilometres = (metres: number) => tenth.format(metres / 1000);
export const metres = (value: number) => `${whole.format(value)} m`;
export function duration(minutes: number) {
  const rounded = Math.max(1, Math.round(minutes)), hours = Math.floor(rounded / 60);
  return hours ? `${hours} Std ${rounded % 60} Min` : `${rounded} Min`;
}

/** Shown for the own position, never part of a route: its name may be passed on. */
export const HERE = 'Dein Standort';

/** A name for a route that has none, from the towns along the way. */
export function suggestedName({ plan, nameOf }: Planner) {
  const names = plan.points.map(({ at }) => nameOf(at)).filter((name) => name !== undefined);
  const last = names.findLast((name) => name !== names[0]);
  return plan.closed || !last ? `Runde ${names[0] ?? ''}`.trim() : `${names[0]} – ${last}`;
}

export const SURFACES: { surface: Surface; text: string }[] = [
  { surface: 'asphalt', text: 'Asphalt' }, { surface: 'rough', text: 'Rau, Pflaster' }, { surface: 'gravel', text: 'Schotter' }, { surface: 'unknown', text: 'unbekannt' },
];
export const BIKES: { value: Bike; text: string }[] = [{ value: 'road', text: 'Rennrad' }, { value: 'gravel', text: 'Gravel' }];

export const TROUBLES: Record<Trouble, { text: string; again: boolean }> = {
  offline: { text: 'Die Wege laden nicht. Prüfe deine Internetverbindung.', again: true },
  'no-way': { text: 'Hier kennt die Karte keinen Weg für dein Rad.', again: false },
  'no-route': { text: 'Zwischen diesen Punkten gibt es keinen Weg für dein Rad.', again: false },
  'too-long': { text: 'Der Abschnitt ist zu lang. Setze einen Punkt dazwischen.', again: false },
  failed: { text: 'Der Weg lässt sich gerade nicht berechnen.', again: true },
};

/** Same order as KINDS in tools/search/build_index.py. */
export const PLACE_KINDS = ['Stadt', 'Stadt', 'Ort', 'Ortsteil', 'Ortsteil', 'Gipfel', 'Pass', 'Bahnhof', 'Trinkwasser', 'Café', 'Radladen', 'Radreparatur', 'Aussicht', 'Campingplatz', 'Hostel', 'Straße'];
