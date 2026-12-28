// GPX files in and out.
import { distance } from './heights';
import { newId, newLeg, straight, writtenPlace } from './plan';
import { joinRoute, placeAt } from './route';
import type { Change, Coordinate, Leg, Line, Lines, LonLat, Plan, Point, Waypoint } from './types';

/** The file holds nothing that could be ridden. */
export class NoTrack extends Error {
  constructor(reason: string) {
    super(reason);
    this.name = 'NoTrack';
  }
}

/** Parts of a named place that every GPX program knows, in the order the format wants them. */
const WAYPOINT_FIELDS = ['ele', 'name', 'cmt', 'desc', 'sym', 'type'];
const DECIMAL = /^[+-]?(\d+(\.\d*)?|\.\d+)$/;
/** Hidden at each end, so the file does not show where somebody lives. */
const HIDDEN_M = 500;

function decode(bytes: Uint8Array): string {
  const start = String.fromCharCode(...bytes.subarray(0, 200));
  const named = /^\xff\xfe/.test(start) ? 'utf-16le' : /^\xfe\xff/.test(start) ? 'utf-16be' : /encoding=["']([\w-]+)["']/.exec(start)?.[1];
  try {
    return new TextDecoder(named).decode(bytes);
  } catch {
    return new TextDecoder().decode(bytes);
  }
}

const all = (parent: Document | Element, tag: string) => [...parent.getElementsByTagNameNS('*', tag)];
const child = (parent: Element | undefined, tag: string) => (parent && [...parent.children].find((element) => element.localName === tag)?.textContent?.trim()) || '';

function place(element: Element): { at: Coordinate; written: string } {
  const [lat, lon] = ['lat', 'lon'].map((name) => element.getAttribute(name)?.trim() ?? ''), height = child(element, 'ele');
  const at: Coordinate = [Number(lon || NaN), Number(lat || NaN), DECIMAL.test(height) ? Number(height) : null];
  if (!(Math.abs(at[0]) <= 180 && Math.abs(at[1]) <= 90)) throw new NoTrack(`no place on earth: ${lat} ${lon}`);
  return { at, written: DECIMAL.test(lat) && DECIMAL.test(lon) ? `${lat} ${lon} ${at[2] === null ? '' : height}` : writtenPlace(at) };
}

export function readGpx(bytes: Uint8Array<ArrayBuffer>, fileName: string): Change {
  const xml = new DOMParser().parseFromString(decode(bytes), 'text/xml');
  if (xml.documentElement?.localName !== 'gpx' || all(xml, 'parsererror').length) throw new NoTrack('not a GPX file');
  const tracks = all(xml, 'trkseg').map((segment) => all(segment, 'trkpt'));
  const parts = (tracks.some((track) => track.length > 1) ? tracks : all(xml, 'rte').map((route) => all(route, 'rtept'))).filter((part) => part.length > 1);
  if (!parts.length) throw new NoTrack('no track inside');

  const points: Point[] = [], legs: Leg[] = [], lines: [string, Line][] = [];
  const add = (leg: Leg, line: Line) => {
    legs.push(leg);
    lines.push([leg.id, line]);
  };
  const addPoint = ([lon, lat]: Coordinate) => points.push({ id: newId(), at: [lon, lat] });
  let end: ReturnType<typeof place> | undefined;
  for (const part of parts) {
    const places = part.map(place), start = places[0];
    if (!end) addPoint(start.at);
    else if (distance(end.at, start.at) > 0) {
      add(newLeg('drawn'), { ...straight(end.at, start.at), verbatim: [end.written, start.written] });
      addPoint(start.at);
    }
    end = places.at(-1)!;
    add({ ...newLeg('imported'), held: true }, { ...straight(start.at, end.at), coordinates: places.map(({ at }) => at), verbatim: places.map(({ written }) => written) });
    addPoint(end.at);
  }

  const top = (tag: string) => [...xml.documentElement.children].find((element) => element.localName === tag);
  const name = child(top('metadata'), 'name') || child(xml.documentElement, 'name') || child(top('trk') ?? top('rte'), 'name') || fileName.replace(/\.[^.]*$/, '');
  const waypoints = [...xml.documentElement.children].filter((element) => element.localName === 'wpt').flatMap((element): Waypoint[] => {
    try {
      const { at, written } = place(element), [lat, lon] = written.split(' ');
      return [{ at: [at[0], at[1]], lat, lon, fields: WAYPOINT_FIELDS.flatMap((tag): [string, string][] => {
        const text = child(element, tag);
        return text && (tag !== 'ele' || DECIMAL.test(text)) ? [[tag, text]] : [];
      }) }];
    } catch {
      return []; // a place without a position is no loss
    }
  });
  return { plan: { name, bike: 'road', avoidBigRoads: true, points, legs, closed: false, original: { bytes, name, legs: legs.map((leg) => leg.id), waypoints } }, lines };
}

const escape = (text: string) => text.replace(/[^\t\n\r\x20-\ud7ff\ue000-\ufffd\u{10000}-\u{10ffff}]/gu, '').replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' })[c]!);

/** Every place as "lat lon height", opened files with exactly their own digits. */
function writtenRoute(plan: Plan, lines: Lines): string[] {
  const written: string[] = [];
  let previous: Coordinate | undefined;
  for (const leg of plan.legs) {
    const line = lines.get(leg.id);
    if (!line) throw new Error('the route is not finished yet');
    const [first] = line.coordinates, shared = previous?.[0] === first[0] && previous[1] === first[1];
    for (let i = shared ? 1 : 0; i < line.coordinates.length; i++) written.push(line.verbatim?.[i] ?? writtenPlace(line.coordinates[i]));
    previous = line.coordinates.at(-1);
  }
  return written;
}

/** The file for the bike computer. An opened file that was not changed comes out as it went in. */
export function exportGpx(plan: Plan, lines: Lines, { hideEnds = false } = {}): Uint8Array<ArrayBuffer> {
  const { original } = plan;
  if (original && !hideEnds && plan.name === original.name && plan.legs.length === original.legs.length && plan.legs.every((leg, i) => leg.id === original.legs[i])) return original.bytes;

  let written = writtenRoute(plan, lines), waypoints = original?.waypoints ?? [];
  if (hideEnds) {
    const route = joinRoute(plan, lines), cut = Math.min(HIDDEN_M, route.length / 3);
    const inside = written.filter((_, i) => route.along[i] > cut && route.along[i] < route.length - cut);
    written = [writtenPlace(placeAt(route, cut)), ...inside, writtenPlace(placeAt(route, route.length - cut))];
    const ends = [route.coordinates[0], route.coordinates.at(-1)!];
    waypoints = waypoints.filter(({ at }) => ends.every((end) => distance(at as LonLat, end) > HIDDEN_M));
  }
  const name = escape(plan.name);
  return new TextEncoder().encode(`<?xml version="1.0" encoding="UTF-8"?>
<gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1" creator="route-planner">
<metadata><name>${name}</name></metadata>
${waypoints.map(({ lat, lon, fields }) => `<wpt lat="${lat}" lon="${lon}">${fields.map(([tag, text]) => `<${tag}>${escape(text)}</${tag}>`).join('')}</wpt>\n`).join('')}<trk><name>${name}</name><trkseg>
${written.map((place) => {
    const [lat, lon, height] = place.split(' ');
    return `<trkpt lat="${lat}" lon="${lon}">${height ? `<ele>${height}</ele>` : ''}</trkpt>`;
  }).join('\n')}
</trkseg></trk>
</gpx>
`);
}
