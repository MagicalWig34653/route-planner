import { readFileSync } from 'node:fs';
import { JSDOM } from 'jsdom';
import { beforeAll, describe, expect, test } from 'vitest';
import { validateXML } from 'xmllint-wasm';
import { exportGpx, NoTrack, readGpx } from '../../src/planner/gpx';
import { addPoint, emptyPlan, holdLeg, movePoint, removePoint, reversePlan, splitLeg } from '../../src/planner/plan';
import { distance } from '../../src/planner/heights';
import { joinRoute } from '../../src/planner/route';
import type { Line } from '../../src/planner/types';

const schema = readFileSync(new URL('gpx-1.1.xsd', import.meta.url), 'utf8');
const text = (bytes: Uint8Array) => new TextDecoder().decode(bytes);
const bytes = (gpx: string) => new TextEncoder().encode(gpx);

beforeAll(() => { globalThis.DOMParser = new JSDOM().window.DOMParser; });

async function expectValid(gpx: string) {
  const { errors } = await validateXML({ xml: { fileName: 'route.gpx', contents: gpx }, schema: { fileName: 'gpx.xsd', contents: schema } });
  expect(errors.map((error) => error.message)).toEqual([]);
}
/** What a bike computer sees: the places in order. */
const track = (gpx: string) => [...new JSDOM(gpx, { contentType: 'text/xml' }).window.document.querySelectorAll('trkpt')]
  .map((point) => [point.getAttribute('lat'), point.getAttribute('lon'), point.querySelector('ele')?.textContent ?? null]);

const places = Array.from({ length: 40 }, (_, i) => [`51.${800000 + i * 2100}`, `10.7${10000 + i * 910}`, `${(230 + Math.sin(i) * 9).toFixed(3)}`]);
const FILE = `<?xml version="1.0" encoding="UTF-8"?>
<gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1" creator="Some &quot;Editor&quot;">
  <metadata><name>Sunday &amp; coffee</name><time>2026-05-01T08:00:00Z</time></metadata>
  <wpt lat="51.8410" lon="10.7200"><ele>240</ele><name>Café &lt;Nord&gt;</name><sym>Food</sym></wpt>
  <trk><name>Sunday</name><trkseg>
${places.map(([lat, lon, ele]) => `    <trkpt lat="${lat}" lon="${lon}"><ele>${ele}</ele><time>2026-05-01T08:00:00Z</time></trkpt>`).join('\n')}
  </trkseg></trk>
</gpx>
`;

function opened(gpx = FILE) {
  const { plan, lines } = readGpx(bytes(gpx), 'sunday.gpx');
  return { plan, lines: new Map(lines) };
}

describe('an opened file', () => {
  test('comes out unchanged, byte for byte', () => {
    for (const gpx of [FILE, FILE.replaceAll('\n', '\r\n'), `\ufeff${FILE}`]) {
      const { plan, lines } = opened(gpx);
      expect(exportGpx(plan, lines)).toEqual(bytes(gpx));
    }
  });

  test('is still the same after undoing everything or only holding it', () => {
    const { plan, lines } = opened();
    expect(exportGpx(holdLeg(plan, 0, false), lines)).toEqual(bytes(FILE));
    const longer = addPoint(plan, [10.8, 51.9]);
    expect(exportGpx(removePoint(longer, 2), lines)).toEqual(bytes(FILE));
  });

  test('keeps its name, starts as one held leg', () => {
    const { plan } = opened();
    expect(plan.name).toBe('Sunday & coffee');
    expect(plan.legs).toMatchObject([{ kind: 'imported', held: true }]);
    expect(plan.points).toHaveLength(2);
  });

  test('stays the same point for point when the route goes on', async () => {
    const { plan, lines } = opened();
    const longer = addPoint(plan, [10.8, 51.9]);
    lines.set(longer.legs[1].id, routedLine);
    const gpx = text(exportGpx(longer, lines));
    expect(track(gpx).slice(0, places.length)).toEqual(places);
    expect(track(gpx).length).toBeGreaterThan(places.length);
    expect(gpx).toContain('<name>Café &lt;Nord&gt;</name>');
    await expectValid(gpx);
  });

  test('stays the same point for point when it is split or turned', async () => {
    const { plan, lines } = opened();
    const at = joinRoute(plan, lines).coordinates[7];
    const change = splitLeg(plan, lines, 0, { after: 7, at: [(at[0] + 10.7) / 2, at[1], 200] });
    change.lines.forEach(([id, line]) => lines.set(id, line));
    const split = track(text(exportGpx(change.plan, lines)));
    expect(split.toSpliced(8, 1)).toEqual(places);
    const back = reversePlan(plan, lines);
    back.lines.forEach(([id, line]) => lines.set(id, line));
    const gpx = text(exportGpx(back.plan, lines));
    expect(track(gpx)).toEqual(places.toReversed());
    await expectValid(gpx);
  });

  test('only follows the roads again when it was released and a point moved', () => {
    const { plan } = opened();
    expect(() => movePoint(plan, 0, [10, 51])).toThrow();
    expect(movePoint(holdLeg(plan, 0, false), 0, [10, 51]).legs[0].kind).toBe('routed');
  });

  test('with gaps gets straight legs in between', () => {
    const { plan, lines } = opened(FILE.replace(/(<\/trkpt>)\n(\s+<trkpt lat="51.821000")/, '$1</trkseg><trkseg>$2'));
    expect(plan.legs.map((leg) => leg.kind)).toEqual(['imported', 'drawn', 'imported']);
    expect(track(text(exportGpx({ ...plan, name: 'x' }, lines)))).toEqual(places);
  });

  test('may be a planned route or an old version of the format', async () => {
    const route = FILE.replace('<trkseg>', '').replace('</trkseg>', '').replaceAll('trkpt', 'rtept').replaceAll('trk>', 'rte>');
    const old = FILE.replace('GPX/1/1', 'GPX/1/0').replace('version="1.1"', 'version="1.0"');
    for (const gpx of [route, old]) {
      const { plan, lines } = opened(gpx);
      const out = text(exportGpx({ ...plan, name: 'New name' }, lines));
      expect(track(out)).toEqual(places);
      await expectValid(out);
    }
  });

  test('without a track says so', () => {
    for (const gpx of ['', 'no xml', '<gpx/>', '<html/>', FILE.replace(/<trk>.*<\/trk>/s, ''), FILE.replace('lat="51.800000"', 'lat="nowhere"'), FILE.replace('lat="51.800000"', 'lat="91"')])
      expect(() => readGpx(bytes(gpx), 'x.gpx'), gpx.slice(0, 40)).toThrow(NoTrack);
  });
});

const routedLine: Line = {
  coordinates: [[10.745491, 51.8819, 231.25], [10.77, 51.89, null], [10.8, 51.9, 260]],
  sections: [{ start: 0, surface: 'asphalt', bigRoad: false, oneWay: false, steps: false }],
};

describe('a planned route', () => {
  const plan = { ...addPoint(addPoint(emptyPlan(), [10.745, 51.88]), [10.8, 51.9]), name: 'Harz & <Brocken> \u0001"' };
  const lines = new Map([[plan.legs[0].id, routedLine]]);

  test('is valid GPX 1.1 with every special character', async () => {
    const gpx = text(exportGpx(plan, lines));
    expect(track(gpx)).toEqual([['51.8819', '10.745491', '231.3'], ['51.89', '10.77', null], ['51.9', '10.8', '260']]);
    await expectValid(gpx);
  });

  test('the check itself notices a wrong file', async () => {
    await expect(expectValid(text(exportGpx(plan, lines)).replace('<trkseg>', '<oops/><trkseg>'))).rejects.toThrow();
  });

  test('can hide start and finish, 500 m each', async () => {
    const gpx = text(exportGpx(plan, lines, { hideEnds: true }));
    const seen = track(gpx).map(([lat, lon]): [number, number] => [Number(lon), Number(lat)]);
    expect(distance(seen[0], [10.745491, 51.8819])).toBeCloseTo(500, -1);
    expect(distance(seen.at(-1)!, [10.8, 51.9])).toBeCloseTo(500, -1);
    await expectValid(gpx);
  });

  test('an opened file with hidden ends drops places near them, too', () => {
    const { plan: file, lines: known } = opened(FILE.replace('lat="51.8410" lon="10.7200"', 'lat="51.8001" lon="10.7100"'));
    const gpx = text(exportGpx(file, known, { hideEnds: true }));
    expect(gpx).not.toContain('Café');
    expect(track(gpx).length).toBeLessThan(places.length);
  });
});
