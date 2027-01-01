// Workouts, and the words and numbers for them. Days are texts like "2027-01-04".
import type { Route } from '../routes/kept.svelte';

export type Zone = 1 | 2 | 3 | 4 | 5;
export interface Step { name: string; seconds: number; zone: Zone }
/** A step, or steps that are repeated. */
export type Part = Step | { times: number; steps: Step[] };
export interface Content { name: string; notes: string; steps: Part[] }
/** Something ready to plan that is not in the account yet. */
export interface Starter extends Content { minutes: number; load: number }
/** day null: a template. minutes null: nobody knows, the route is gone. */
export interface Workout extends Content { id: number; day: string | null; minutes: number | null; load: number | null; route: Route | null; version: number }
export interface Templates { own: Workout[]; starters: Starter[] }

export const ZONES: { zone: Zone; text: string; hint: string }[] = [
  { zone: 1, text: 'Ganz locker', hint: 'Zum Erholen, die Beine drehen fast von selbst' },
  { zone: 2, text: 'Locker', hint: 'Du kannst dich dabei gut unterhalten' },
  { zone: 3, text: 'Mittel', hint: 'Reden geht noch, aber nur in kurzen Sätzen' },
  { zone: 4, text: 'Zügig', hint: 'Nur noch einzelne Worte' },
  { zone: 5, text: 'Hart', hint: 'So schnell, dass es nur wenige Minuten geht' },
];
export const zoneText = (zone: Zone) => ZONES[zone - 1].text;
export const isRepeated = (part: Part): part is { times: number; steps: Step[] } => 'times' in part;

// ---- days ----

const at = (day: string) => new Date(`${day}T00:00:00Z`);
const text = (date: Date) => date.toISOString().slice(0, 10);
export const addDays = (day: string, days: number) => text(new Date(at(day).getTime() + days * 864e5));
/** The day where the person is. */
export function today(now = new Date()) {
  return text(new Date(Date.UTC(now.getFullYear(), now.getMonth(), now.getDate())));
}
export const mondayOf = (day: string) => addDays(day, -((at(day).getUTCDay() + 6) % 7));
export const weekOf = (day: string) => Array.from({ length: 7 }, (_, i) => addDays(mondayOf(day), i));
/** The weeks that have a day of this month. */
export function monthWeeks(day: string) {
  const month = day.slice(0, 7), weeks: string[][] = [];
  for (let monday = mondayOf(`${month}-01`); monday.slice(0, 7) <= month; monday = addDays(monday, 7)) weeks.push(weekOf(monday));
  return weeks;
}
export function addMonths(day: string, months: number) {
  const date = at(`${day.slice(0, 7)}-01`);
  date.setUTCMonth(date.getUTCMonth() + months);
  return text(date);
}

const format = (options: Intl.DateTimeFormatOptions) => {
  const formatter = new Intl.DateTimeFormat('de-DE', { ...options, timeZone: 'UTC' });
  return (day: string) => formatter.format(at(day));
};
/** "Di, 5. Januar" */
export const shortDay = (day: string) => `${weekday(day)}, ${dayAndMonth(day)}`;
/** "Dienstag, 5. Januar" */
export const longDay = format({ weekday: 'long', day: 'numeric', month: 'long' });
/** "Di" */
export const weekday = (day: string) => shortWeekday(day).replace('.', '');
const shortWeekday = format({ weekday: 'short' }), dayAndMonth = format({ day: 'numeric', month: 'long' });
export const monthText = format({ month: 'long', year: 'numeric' });
export const dayNumber = (day: string) => String(Number(day.slice(8)));
/** "4. bis 10. Januar" */
export function span(monday: string) {
  const last = addDays(monday, 6);
  return `${monday.slice(0, 7) === last.slice(0, 7) ? `${dayNumber(monday)}.` : dayAndMonth(monday)} bis ${dayAndMonth(last)}`;
}

// ---- lengths ----

/** "1 Std 15 Min", "12 Min", "30 Sek" */
export function timeText(seconds: number) {
  const parts = [[Math.floor(seconds / 3600), 'Std'], [Math.floor(seconds / 60) % 60, 'Min'], [seconds % 60, 'Sek']] as const;
  return parts.filter(([n]) => n > 0).map(([n, unit]) => `${n} ${unit}`).join(' ') || '0 Min';
}
export const minutesText = (minutes: number | null) => (minutes === null ? 'Dauer offen' : timeText(minutes * 60));
export const planned = (workouts: Workout[]) => workouts.reduce((sum, { minutes }) => sum + (minutes ?? 0), 0);

const stepsOf = (part: Part) => (isRepeated(part) ? { times: part.times, steps: part.steps } : { times: 1, steps: [part] });
/** Load: minutes times zone, as on the service. */
export function partTotals(parts: Part[]) {
  let seconds = 0, load = 0;
  for (const { times, steps } of parts.map(stepsOf)) {
    for (const step of steps) {
      seconds += times * step.seconds;
      load += times * step.seconds * step.zone;
    }
  }
  return { seconds, load: Math.round(load / 60) };
}
/** Every step in the order it is ridden, for the picture. */
export const bars = (parts: Part[]) => parts.map(stepsOf).flatMap(({ times, steps }) => Array.from({ length: Math.min(times, 50) || 0 }, () => steps).flat());

// ---- the form ----

/** A field that was emptied is null. */
export interface FormStep { key: number; name: string; minutes: number | null; seconds: number | null; zone: Zone }
/** times: these steps are repeated. */
export interface FormPart { key: number; times?: number | null; steps: FormStep[] }
let keys = 0;
export const newKey = () => ++keys;
export const blankStep = (minutes = 10, zone: Zone = 2, name = ''): FormStep => ({ key: newKey(), name, minutes, seconds: 0, zone });
const formStep = ({ name, seconds, zone }: Step): FormStep => ({ key: newKey(), name, minutes: Math.floor(seconds / 60), seconds: seconds % 60, zone });
export const fromParts = (parts: Part[]): FormPart[] => parts.map((part) => ({ key: newKey(), ...(isRepeated(part) && { times: part.times }), steps: stepsOf(part).steps.map(formStep) }));
const plainStep = ({ name, minutes, seconds, zone }: FormStep): Step => ({ name: name.trim(), seconds: Math.max(0, Math.round((minutes ?? 0) * 60 + (seconds ?? 0))), zone });
export const toParts = (parts: FormPart[]): Part[] => parts.map(({ times, steps }) => (times === undefined ? plainStep(steps[0]) : { times: Math.round(times ?? 0), steps: steps.map(plainStep) }));
