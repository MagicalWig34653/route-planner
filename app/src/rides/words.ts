// What a ride says to people.
import type { LonLat } from '../planner/types';
import type { Person } from './api';
import type { Spot } from './meeting';

const day = new Intl.DateTimeFormat('de-DE', { weekday: 'long', day: 'numeric', month: 'long' });

/** Times are the clock at the meeting place, without time zone: "2027-01-03T09:00". */
export const clock = (time: string) => time.slice(11).replace(/^0/, '');
export const dayOf = (time: string) => day.format(new Date(time));
export const when = (time: string) => `${dayOf(time)}, ${clock(time)} Uhr`;

const km = (metres: number) => (metres / 1000).toLocaleString('de-DE', { maximumFractionDigits: 1 });

export function spotName(spot: Spot | undefined, at_m: number) {
  if (at_m === 0 && !spot?.name) return 'Start der Runde';
  if (spot?.kind === 'station') return /bahnhof|hbf/i.test(spot.name) ? spot.name : `Bahnhof ${spot.name}`;
  if (spot?.kind === 'town') return `Ortsmitte ${spot.name}`;
  return `An der Strecke, km ${km(at_m)}`;
}
/** The known place at this distance, for the meeting point of somebody else. */
export const spotAt = (spots: Spot[], at_m: number) => spots.find((spot) => Math.abs(spot.at_m - at_m) < 30);

const list = new Intl.ListFormat('de-DE');
/** Who is on the bike already when somebody gets there, and who joins later. */
export function company(people: Person[], you: Person) {
  const same = people.filter((p) => p.id !== you.id && p.length === you.length);
  const before = same.filter((p) => p.time <= you.time).map((p) => p.name);
  const after = same.filter((p) => p.time > you.time);
  return [
    ...(before.length ? [`${list.format(before)} ${before.length === 1 ? 'ist' : 'sind'} dann schon dabei.`] : []),
    ...after.map((p) => `${p.name} kommt um ${clock(p.time)} dazu.`),
  ];
}

/** Riding to the meeting point at an easy 18 km/h, and two minutes to spare. */
export function leaveAt(time: string, metres: number) {
  const at = new Date(time);
  at.setMinutes(at.getMinutes() - Math.ceil(metres / 300) - 2);
  return `${at.getHours()}:${String(at.getMinutes()).padStart(2, '0')}`;
}

function download(name: string, type: string, content: string) {
  const link = document.createElement('a');
  link.href = URL.createObjectURL(new Blob([content], { type }));
  link.download = name;
  link.click();
  setTimeout(() => URL.revokeObjectURL(link.href), 10_000);
}

const xml = (text: string) => text.replace(/[<>&"]/g, (c) => `&#${c.charCodeAt(0)};`);

export function downloadWay(name: string, way: LonLat[], file = 'weg-zum-treffpunkt.gpx') {
  download(file, 'application/gpx+xml', `<?xml version="1.0" encoding="UTF-8"?>
<gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1" creator="route-planner"><trk><name>${xml(name)}</name><trkseg>
${way.map(([lon, lat]) => `<trkpt lat="${lat}" lon="${lon}"/>`).join('\n')}
</trkseg></trk></gpx>
`);
}

export function downloadCalendar(title: string, time: string, minutes: number, place: string) {
  const stamp = (date: Date) => `${date.getFullYear()}${[date.getMonth() + 1, date.getDate()].map((n) => String(n).padStart(2, '0')).join('')}T${[date.getHours(), date.getMinutes(), 0].map((n) => String(n).padStart(2, '0')).join('')}`;
  const text = (value: string) => value.replace(/[\\;,]/g, (c) => `\\${c}`).replace(/\n/g, ' ');
  const from = new Date(time), to = new Date(from.getTime() + minutes * 60_000);
  download('ausfahrt.ics', 'text/calendar', ['BEGIN:VCALENDAR', 'VERSION:2.0', 'PRODID:route-planner', 'BEGIN:VEVENT', `UID:${crypto.randomUUID()}`, `DTSTAMP:${stamp(new Date())}`, `DTSTART:${stamp(from)}`, `DTEND:${stamp(to)}`, `SUMMARY:${text(title)}`, `LOCATION:${text(place)}`, 'END:VEVENT', 'END:VCALENDAR', ''].join('\r\n'));
}
