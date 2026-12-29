import { readFile } from 'node:fs/promises';
import type { Locator, Page } from '@playwright/test';
import { validateXML } from 'xmllint-wasm';
import { expect, mapReady, test } from './app';

type Place = [lon: number, lat: number];
/** Chosen so that all places are on a phone's map, clear of the buttons and the panel. */
const VIEW: [number, number, number] = [10.79, 51.829, 11];
const RAILWAY: Place = [10.7905, 51.8425], REDDEBER: Place = [10.7825, 51.876], SILSTEDT: Place = [10.83, 51.86], CHARLOTTENLUST: Place = [10.752, 51.868];

/** Where a place is on the screen, from the view the app remembers. */
async function onScreen(page: Page, [lon, lat]: Place) {
  const [west, north, zoom] = await page.evaluate(() => JSON.parse(localStorage.getItem('map-view')!) as [number, number, number]);
  const size = 512 * 2 ** zoom, box = (await page.locator('[data-map]').boundingBox())!;
  const mercator = (a: number) => (1 - Math.asinh(Math.tan((a * Math.PI) / 180)) / Math.PI) / 2;
  return { x: box.x + box.width / 2 + ((lon - west) / 360) * size, y: box.y + box.height / 2 + (mercator(lat) - mercator(north)) * size };
}
async function tap(page: Page, place: Place) {
  const { x, y } = await onScreen(page, place);
  await page.mouse.click(x, y);
}
const point = (page: Page, number: number) => page.locator('.route-point').nth(number - 1);
/** Taps points one after the other and waits for the finished route. */
async function plan(page: Page, ...places: Place[]) {
  for (const [i, place] of places.entries()) {
    await tap(page, place);
    await expect(point(page, i + 1)).toBeVisible();
  }
  if (places.length > 1) await finished(page);
}
/** The figures of the route before stay visible while a new one is planned, only the button says that all of it is ready. */
async function finished(page: Page) {
  await expect(page.getByRole('group', { name: 'Deine Strecke' })).toContainText('bergauf', { timeout: 20_000 });
  await expect(page.getByRole('button', { name: 'Herunterladen' })).toBeEnabled({ timeout: 20_000 });
}
/** Waits until the panel has risen to its new height: the route is finished, its buttons are in view and the profile no longer moves. */
async function settled(page: Page) {
  await finished(page);
  await expect(page.getByRole('button', { name: 'Herunterladen' })).toBeInViewport({ ratio: 1 });
  const what = page.getByRole('figure', { name: 'Höhenprofil' });
  let last = -1;
  await expect.poll(async () => { const { y } = (await what.boundingBox())!, still = y === last; last = y; return still; }, { intervals: [250] }).toBe(true);
}
const total = async (page: Page) => (await page.getByRole('group', { name: 'Deine Strecke' }).locator('strong').innerText()).trim();
async function openDetails(page: Page) {
  const more = page.getByRole('button', { name: 'Mehr anzeigen' });
  if (await more.isVisible()) await more.click();
}
async function closeDetails(page: Page) {
  const less = page.getByRole('button', { name: 'Weniger anzeigen' });
  if (await less.isVisible()) await less.click();
  await page.waitForTimeout(300); // the panel slides down
}
async function legs(page: Page) {
  await openDetails(page);
  const texts = await page.getByRole('button', { name: /^Abschnitt/ }).allInnerTexts();
  await closeDetails(page);
  return texts.map((text) => text.trim());
}
async function download(page: Page) {
  const sheet = page.getByRole('dialog', { name: 'Herunterladen' });
  if (!(await sheet.isVisible())) await page.getByRole('button', { name: 'Herunterladen' }).click();
  const [file] = await Promise.all([page.waitForEvent('download'), sheet.getByRole('button', { name: 'Datei laden (GPX)' }).click()]);
  return { name: file.suggestedFilename(), text: await readFile(await file.path(), 'utf8') };
}
const track = (gpx: string) => [...gpx.matchAll(/<trkpt lat="([^"]+)" lon="([^"]+)">/g)].map(([, lat, lon]): Place => [Number(lon), Number(lat)]);
const FILE = `<?xml version="1.0"?>\n<gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1" creator="me">\n <trk><name>Alte Runde</name><trkseg>\n${Array.from({ length: 30 }, (_, i) => `  <trkpt lat="51.8${50 + i}0" lon="10.7${60 + i}5"><ele>${240 + (i % 7)}.25</ele></trkpt>`).join('\n')}\n </trkseg></trk>\n</gpx>\n`;
async function openFile(page: Page, text = FILE) {
  await openDetails(page);
  await page.getByLabel('GPX-Datei').setInputFiles({ name: 'alt.gpx', mimeType: 'application/gpx+xml', buffer: Buffer.from(text) });
}

test('tapping the map plans a route with surface, climbing and time', async ({ page, open }) => {
  await open({ view: VIEW });
  await expect(page.getByText('Tippe auf die Karte, um deinen Start zu setzen.')).toBeVisible();
  await plan(page, RAILWAY, REDDEBER);
  expect(parseFloat((await total(page)).replace(',', '.'))).toBeGreaterThan(3.6);
  await expect(page.getByRole('group', { name: 'Deine Strecke' })).toContainText(/\d+ m bergauf\s*etwa \d+ Min/);
  const surfaces = await page.locator('dl[aria-label="Belag in Kilometern"]').innerText();
  expect(surfaces).toMatch(/Asphalt\s+\d+,\d/);
  await expect(page.getByRole('figure', { name: 'Höhenprofil' })).toBeVisible();
  await expect(point(page, 1)).toHaveAccessibleName(/^Punkt 1, Wernigerode/);
});

test('quick taps at different places all count, a double tap only zooms', async ({ page, open }) => {
  await open({ view: VIEW });
  const spots = await Promise.all([RAILWAY, REDDEBER, SILSTEDT].map((place) => onScreen(page, place)));
  for (const { x, y } of spots) await page.mouse.click(x, y);
  await expect(page.locator('.route-point')).toHaveCount(3);
  await finished(page);
  const { x, y } = await onScreen(page, CHARLOTTENLUST);
  await page.mouse.dblclick(x, y);
  await page.waitForTimeout(600);
  await expect(page.locator('.route-point')).toHaveCount(3);
});

test('undo and redo bring back exactly the same route', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER);
  const before = await total(page);
  await tap(page, SILSTEDT);
  await expect(point(page, 3)).toBeVisible();
  await finished(page);
  const longer = await total(page);
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(page.locator('.route-point')).toHaveCount(2);
  expect(await total(page)).toBe(before);
  await page.getByRole('button', { name: 'Wiederholen' }).click();
  await expect(page.locator('.route-point')).toHaveCount(3);
  expect(await total(page)).toBe(longer);
  await expect(page.getByRole('button', { name: 'Wiederholen' })).toBeDisabled();
});

test('moving or deleting a point leaves the other legs alone', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, CHARLOTTENLUST, REDDEBER, SILSTEDT);
  const before = track((await download(page)).text);
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toHaveCount(0);
  const marker = (await point(page, 4).boundingBox())!, from = { x: marker.x + marker.width / 2, y: marker.y + marker.height / 2 };
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(from.x - 20, from.y - 40, { steps: 5 });
  await page.mouse.up();
  await finished(page);
  const after = track((await download(page)).text);
  const same = before.findIndex((place, i) => place.join() !== after[i]?.join());
  const [lon, lat] = before[same - 1];
  // the first difference comes no earlier than point 3
  expect(Math.hypot((lon - REDDEBER[0]) * 0.62, lat - REDDEBER[1])).toBeLessThan(0.03);
  expect(same).toBeGreaterThan(before.length / 3);
  await page.keyboard.press('Escape');

  const lengths = await legs(page);
  await point(page, 4).click();
  await page.getByRole('button', { name: 'Punkt löschen' }).click();
  await expect(page.locator('.route-point')).toHaveCount(3);
  expect(await legs(page)).toEqual(lengths.slice(0, 2));
});

test('a leg can be held, turned, drawn straight and split', async ({ page, open }) => {
  await open({ view: [10.8, 51.815, 11] }); // point 1 is tapped after the panel has risen, which goes higher with wide fonts
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  const lengths = await legs(page);
  const chooseLeg = async (number: number) => { await openDetails(page); await page.getByRole('button', { name: new RegExp(`^Abschnitt ${number},`) }).click(); };
  await chooseLeg(1);
  await page.getByRole('button', { name: 'Festhalten' }).click();
  await expect(page.getByText('Diese Strecke bleibt genau so')).toBeVisible();
  await page.getByRole('button', { name: 'Schließen' }).click();
  await page.getByRole('radio', { name: 'Gravel' }).check();
  await finished(page);
  expect((await legs(page))[0]).toBe(lengths[0]);

  await point(page, 1).click();
  await page.getByRole('button', { name: 'Punkt löschen' }).click();
  await expect(page.getByText('Der Abschnitt daneben ist festgehalten.')).toBeVisible();
  await page.getByRole('button', { name: 'Lösen' }).click();
  await expect(page.getByText('Der Abschnitt daneben ist festgehalten.')).toHaveCount(0);
  await page.keyboard.press('Escape');

  await chooseLeg(2);
  await page.getByRole('button', { name: 'Gerade Linie' }).click();
  await finished(page);
  const straight = await legs(page);
  expect(straight[0]).toBe(lengths[0]);
  expect(parseFloat(straight[1].replace(',', '.'))).toBeLessThan(parseFloat(lengths[1].replace(',', '.')));

  await chooseLeg(1);
  const whole = await total(page);
  await page.getByRole('button', { name: 'Punkt einfügen' }).click();
  await expect(page.locator('.route-point')).toHaveCount(4);
  await finished(page);
  expect(await total(page)).toBe(whole);
});

test('points can be joined by hand where the map knows no way', async ({ page, open }) => {
  await open({ view: VIEW });
  await page.getByRole('switch', { name: 'Von Hand zeichnen' }).click();
  await plan(page, RAILWAY, REDDEBER);
  await expect(page.getByText('Du zeichnest von Hand')).toBeVisible();
  expect(track((await download(page)).text)).toHaveLength(2);
  await page.keyboard.press('Escape');
  await page.getByRole('button', { name: 'Fertig' }).click();
  await expect(page.getByText('Du zeichnest von Hand')).toHaveCount(0);
  await tap(page, SILSTEDT);
  await expect(point(page, 3)).toBeVisible();
  await finished(page);
  expect(track((await download(page)).text).length).toBeGreaterThan(20);
});

test('goes back to the start and turns around', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await openDetails(page);
  await page.getByRole('switch', { name: 'Zurück zum Start' }).check();
  await expect(page.getByRole('button', { name: /^Abschnitt/ })).toHaveCount(3);
  await finished(page);
  await page.getByRole('button', { name: 'Umkehren' }).click();
  await finished(page);
  await expect(page.getByRole('list', { name: 'Punkte und Abschnitte' }).getByRole('listitem').nth(1)).toContainText('Minsleben');
});

test('big roads are avoided, and marked and listed when somebody allows them', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, [10.762, 51.836], [10.84, 51.846]);
  await openDetails(page);
  const list = page.getByRole('region', { name: 'Große Straßen auf deiner Strecke' });
  await expect(list).toHaveCount(0);
  await page.getByRole('switch', { name: 'Große Straßen meiden' }).uncheck();
  await finished(page);
  await expect(list.getByRole('button').first()).toContainText(/km \d+,\d bis \d+,\d/);
});

test('shows ways out at a place in the profile', async ({ page, open, hasTouch }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await settled(page);
  const profile = page.getByRole('figure', { name: 'Höhenprofil' }).getByRole('presentation'), { width } = (await profile.boundingBox())!;
  const place = { position: { x: width / 2, y: 25 } };
  await (hasTouch ? profile.tap(place) : profile.click(place));
  const exits = page.getByRole('region', { name: 'Abkürzen' });
  await expect(exits).toContainText(/Abkürzen bei \d+,\d km/);
  await expect(exits).toContainText(/zurück zum Start\s*\d/, { timeout: 15_000 });
  await expect(exits).toContainText(/Bahnhof \S+.*\d/);
  // the start and the chosen place stay on the part of the map that is not covered
  const covering = page.viewportSize()!.width < 760 ? page.locator('.sheet') : page.locator('.strip');
  await expect.poll(async () => {
    const top = (await covering.boundingBox())!.y;
    return Promise.all([point(page, 1), page.locator('.route-marked')].map(async (dot) => { const box = (await dot.boundingBox())!; return box.y + box.height < top; }));
  }).toEqual([true, true]);
  await exits.getByRole('button', { name: 'Abkürzen schließen' }).click();
  await expect(exits).toBeEmpty();
  await expect(page.locator('.route-marked')).toHaveCount(0);
});

test('the profile stays under the finger until it is lifted', async ({ page, open }) => {
  await page.emulateMedia({ reducedMotion: 'reduce' }); // on a slow machine a rising panel would put a button under the press
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await settled(page);
  const profile = page.getByRole('figure', { name: 'Höhenprofil' }).getByRole('presentation'), exits = page.getByRole('region', { name: 'Abkürzen' });
  const { y, width } = (await profile.boundingBox())!;
  await profile.hover({ position: { x: width / 3, y: 25 } });
  await page.mouse.down();
  await expect(page.locator('.route-marked')).toBeVisible();
  await profile.hover({ position: { x: width / 2, y: 25 } });
  await expect(exits).toBeEmpty();
  expect((await profile.boundingBox())!.y).toBeCloseTo(y, 0);
  await page.mouse.up();
  await expect(exits).toContainText(/zurück zum Start/);
});

test('a panel opens with its heading focused, not with a ring around the close button', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Herunterladen' }).click();
  await expect(page.getByRole('dialog').getByRole('heading', { name: 'Herunterladen' })).toBeFocused();
});

test('search looks at the visible map first and sets the hit as a point', async ({ page, open }) => {
  await open({ view: VIEW });
  await page.getByRole('searchbox', { name: 'Ort oder Straße suchen' }).fill('redd');
  const hits = page.getByRole('region', { name: 'Suchergebnisse' });
  await expect(hits.getByRole('heading').first()).toHaveText('Im Kartenausschnitt');
  await hits.getByRole('button', { name: /^Reddeber/ }).first().click();
  await page.getByRole('button', { name: 'Hier starten' }).click();
  await expect(point(page, 1)).toHaveAccessibleName('Punkt 1, Reddeber');
});

test('the downloaded file is valid GPX', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Herunterladen' }).click();
  await page.getByLabel('Name').fill('Harz & Heide');
  const { name, text } = await download(page);
  expect(name).toMatch(/^Harz[ _]&[ _]Heide\.gpx$/); // WebKit on Linux replaces spaces
  expect(text).toContain('<name>Harz &amp; Heide</name>');
  const whole = track(text);
  expect(whole.length).toBeGreaterThan(20);
  const schema = await readFile(new URL('../unit/gpx-1.1.xsd', import.meta.url), 'utf8');
  expect((await validateXML({ xml: { fileName: 'r.gpx', contents: text }, schema: { fileName: 'gpx.xsd', contents: schema } })).errors).toEqual([]);
  await page.getByRole('switch', { name: 'Start und Ziel weglassen' }).check();
  expect(track((await download(page)).text).length).toBeLessThan(whole.length);
});

test('an opened file comes out unchanged, also after closing the page', async ({ page, open }) => {
  await open({ view: VIEW });
  await openFile(page);
  await expect(page.getByText('Die Strecke bleibt genau so, wie sie ist.')).toBeVisible();
  await finished(page);
  expect(await download(page)).toEqual({ name: expect.stringMatching(/^Alte[ _]Runde\.gpx$/), text: FILE });
  await page.waitForTimeout(500);
  await page.reload();
  await mapReady(page);
  await finished(page);
  expect((await download(page)).text).toBe(FILE);
});

test('an opened file is in view as a whole and ends drawing by hand', async ({ page, open }) => {
  await open({ view: VIEW });
  await page.getByRole('switch', { name: 'Von Hand zeichnen' }).click();
  // from north to south, so that it reaches from the message to the panel
  const file = `<gpx xmlns="http://www.topografix.com/GPX/1/1" version="1.1" creator="me"><trk><trkseg>${Array.from({ length: 30 }, (_, i) => `<trkpt lat="${(51.85 + i / 1000).toFixed(4)}" lon="10.79"/>`).join('')}</trkseg></trk></gpx>`;
  await openFile(page, file);
  await expect(page.getByText('Die Strecke bleibt genau so, wie sie ist.')).toBeVisible();
  await settled(page);
  await expect(page.getByRole('switch', { name: 'Von Hand zeichnen' })).not.toBeChecked();
  // the map has moved there and stands still
  let last = '';
  await expect.poll(async () => { const view = await page.evaluate(() => localStorage.getItem('map-view')!), still = view === last && view !== JSON.stringify(VIEW); last = view; return still; }, { intervals: [900] }).toBe(true);
  await expect.poll(async () => {
    const line = await Promise.all(track(file).map((place) => onScreen(page, place)));
    return page.evaluate((line) => {
      const covers = [...document.querySelectorAll('.sheet, aside, .strip, .notice')].map((e) => e.getBoundingClientRect()).filter(({ height }) => height);
      const points = [...document.querySelectorAll('.route-point')].map((e) => e.getBoundingClientRect());
      const boxes = [...points, ...line.map(({ x, y }) => new DOMRect(x, y, 0, 0))];
      return boxes.filter((p) => covers.some((q) => p.left < q.right && q.left < p.right && p.top < q.bottom && q.top < p.bottom)).length;
    }, line);
  }).toBe(0);
});

test('says so when a file holds no route', async ({ page, open }) => {
  await open({ view: VIEW });
  await openFile(page, 'hello');
  await expect(page.getByText('In dieser Datei ist keine Strecke.')).toBeVisible();
});

test('the link for the bike computer is the first thing that leaves the browser', async ({ page, open, requests, server }) => {
  await open({ view: VIEW });
  await page.getByRole('searchbox').fill('silst');
  await expect(page.getByRole('region', { name: 'Suchergebnisse' }).getByRole('button').first()).toBeVisible();
  await page.keyboard.press('Escape');
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await point(page, 2).click();
  await page.getByRole('button', { name: 'Punkt löschen' }).click();
  await finished(page);
  const file = await download(page);
  // Planning asked for nothing but files, and told the server nothing about the route.
  const own = requests.filter(({ url }) => url.protocol.startsWith('http'));
  expect(own.length).toBeGreaterThan(20);
  for (const { method, url, body } of own) {
    expect(`${method} ${url.pathname}`).toMatch(/^GET \/($|data\/|assets\/|fonts\/|[\w-]+\.(svg|png|webmanifest)$)/);
    expect(url.host).toBe(`127.0.0.1:${server.port}`);
    expect(body).toBeNull();
    expect(url.search).toMatch(/^(\?v=[\w.-]+)?$/);
  }

  await page.getByRole('button', { name: 'Link für den Radcomputer' }).click();
  const link = await page.getByRole('textbox', { name: 'Link' }).inputValue();
  expect(link).toMatch(/\/l\/[\w-]+\.gpx$/);
  expect(await (await page.request.get(link)).text()).toBe(file.text);
  expect(requests.filter(({ method }) => method !== 'GET').map(({ url }) => url.pathname)).toEqual(['/api/shared-links']);
});

test('keeps the plan and helps when the network is gone', async ({ page, server }) => {
  let broken = false;
  await page.route('**/data/roads/**', (route) => (broken ? route.abort() : route.continue()));
  await page.addInitScript((view) => localStorage.setItem('map-view', JSON.stringify(view)), VIEW);
  await page.goto(`http://127.0.0.1:${server.port}/`);
  await page.getByRole('radio', { name: 'Gravel' }).check();
  broken = true;
  await mapReady(page);
  await tap(page, CHARLOTTENLUST);
  await expect(point(page, 1)).toBeVisible();
  await tap(page, SILSTEDT);
  await expect(page.getByText('Prüfe deine Internetverbindung.')).toBeVisible({ timeout: 20_000 });
  broken = false;
  await page.getByRole('button', { name: 'Erneut versuchen' }).click();
  await finished(page);
});

test('text twice as large stays readable and leaves the map usable', async ({ page, open, isMobile }) => {
  await page.addInitScript(() => document.addEventListener('DOMContentLoaded', () => document.head.insertAdjacentHTML('beforeend', '<style>html { font-size: 200% !important }</style>')));
  await open({ view: isMobile ? [10.82, 51.789, 10.5] : VIEW }); // both places in the part that the large panel and buttons leave free
  await plan(page, RAILWAY, REDDEBER);
  const problems = () => page.evaluate(() => {
    const box = (e: Element) => e.getBoundingClientRect(), name = (e: Element) => e.getAttribute('aria-label') ?? e.textContent!.trim();
    const hit = (a: Element, b: Element) => { const p = box(a), q = box(b); return p.left < q.right - 1 && q.left < p.right - 1 && p.top < q.bottom - 1 && q.top < p.bottom - 1; };
    const all = (what: string) => [...(document.querySelector('dialog[open]') ?? document).querySelectorAll(what)], found: string[] = [];
    /** The width a text really needs, not the box it was given. */
    const text = (e: Element) => { const range = document.createRange(); e.matches('dd') ? range.selectNode(e.firstChild!) : range.selectNodeContents(e); return { getBoundingClientRect: () => range.getBoundingClientRect(), getAttribute: () => null, textContent: e.textContent } as unknown as Element; };
    const parts = all('h2, header button, .figures > *, dt, dd, .scroll h3, .scroll .main, .notice p, .notice button').filter((e) => e.checkVisibility() && !e.closest('.visually-hidden')).map(text);
    parts.forEach((a, i) => parts.slice(i + 1).forEach((b) => hit(a, b) && found.push(`${name(a)} over ${name(b)}`)));
    const tools = all('button.floating');
    for (const panel of all('.sheet:not(.high), aside')) for (const tool of tools) if (hit(tool, panel)) found.push(`${name(tool)} over the panel`);
    for (const e of all('section[aria-label=Abkürzen] b').map(text)) if (box(e).right > box(document.querySelector('section[aria-label=Abkürzen]')!).right + 1) found.push(`${name(e)} sticks out`);
    for (const e of all('.sheet button, aside button, .figures > *, dd, button.floating')) if (box(e).right > innerWidth + 1) found.push(`${name(e)} sticks out`);
    return found;
  });
  expect(await problems()).toEqual([]);
  await page.getByRole('slider', { name: 'Stelle auf der Strecke' }).press('ArrowRight');
  await expect(page.getByRole('region', { name: 'Abkürzen' })).toContainText(/zurück zum Start/);
  expect(await problems()).toEqual([]);
  await openDetails(page);
  await page.getByRole('button', { name: 'Herunterladen' }).click();
  expect(await problems()).toEqual([]);
});

test('no word on a button is broken on phones of any width', async ({ page, open, isMobile }) => {
  test.skip(!isMobile, 'phones only');
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER);
  /** Buttons with a word that goes over two lines. */
  const broken = () => page.evaluate(() => [...(document.querySelector('dialog[open]') ?? document).querySelectorAll('button')].filter((button) => {
    if (!button.checkVisibility()) return false;
    const texts = document.createTreeWalker(button, NodeFilter.SHOW_TEXT);
    while (texts.nextNode()) for (const word of texts.currentNode.nodeValue!.matchAll(/\p{L}+/gu)) {
      const range = document.createRange();
      range.setStart(texts.currentNode, word.index);
      range.setEnd(texts.currentNode, word.index + word[0].length);
      if (new Set([...range.getClientRects()].map(({ top }) => Math.round(top))).size > 1) return true;
    }
    return false;
  }).map((button) => `${button.textContent!.trim()} at ${innerWidth}`));
  const found: string[] = [];
  for (const width of [320, 360, 375, 390, 393, 402, 412, 430, 440]) {
    await page.setViewportSize({ width, height: 844 });
    found.push(...await broken());
  }
  await page.getByRole('button', { name: 'Herunterladen' }).click();
  found.push(...await broken());
  expect(found).toEqual([]);
});

test('closing the round, drawing and opening a file are in view with words, without opening the panel', async ({ page, open }) => {
  await open({ view: VIEW });
  const inView = async (role: 'button' | 'switch', name: string, words: string) => {
    const control = page.getByRole(role, { name, exact: true });
    await expect(control).toHaveCount(1);
    await expect(control).toBeInViewport({ ratio: 0.99 });
    await expect(control).toContainText(words);
    return control;
  };
  await inView('button', 'GPX öffnen', 'GPX öffnen');
  await inView('switch', 'Von Hand zeichnen', 'Zeichnen');
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await settled(page);
  const oneWay = await total(page), back = await inView('switch', 'Zurück zum Start', 'Zurück zum Start');
  await inView('switch', 'Von Hand zeichnen', 'Zeichnen');
  await back.click();
  await expect(back).toBeChecked();
  await expect.poll(() => total(page)).not.toBe(oneWay);
  await finished(page);
  const places = track((await download(page)).text);
  expect(places.at(-1)).toEqual(places[0]);
});

test('the handle of the panel says what it does', async ({ page, open, isMobile }) => {
  test.skip(!isMobile, 'phones only');
  await open({ view: VIEW });
  await expect(page.getByRole('button', { name: 'Mehr anzeigen' })).toHaveText('Mehr anzeigen');
  await page.getByRole('button', { name: 'Mehr anzeigen' }).click();
  await expect(page.getByRole('button', { name: 'Weniger anzeigen' })).toHaveText('Weniger anzeigen');
});

/** How much a control stands out from the panel, or its words from the control. Waits for colours that still change. */
const contrast = (control: Locator, what: 'panel' | 'words') => control.evaluate(async (e, what) => {
  for (let i = 0; i < 2; i++) await new Promise(requestAnimationFrame);
  await Promise.all(e.getAnimations().map(({ finished }) => finished));
  const context = document.createElement('canvas').getContext('2d', { willReadFrequently: true })!;
  const brightness = (colour: string) => {
    context.fillStyle = colour;
    context.fillRect(0, 0, 1, 1);
    const [r, g, b] = [...context.getImageData(0, 0, 1, 1).data].map((part) => (part / 255 <= 0.04045 ? part / 255 / 12.92 : ((part / 255 + 0.055) / 1.055) ** 2.4));
    return 0.2126 * r + 0.7152 * g + 0.0722 * b;
  };
  const own = getComputedStyle(e), other = what === 'words' ? own.color : getComputedStyle(e.closest('.sheet, aside')!).backgroundColor;
  const [dark, light] = [own.backgroundColor, other].map(brightness).sort((a, b) => a - b);
  return (light + 0.05) / (dark + 0.05);
}, what);

for (const colorScheme of ['light', 'dark'] as const) {
  test(`a switch that is off stands out from the panel, ${colorScheme}`, async ({ page, open }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
    await open({ view: VIEW });
    await openDetails(page);
    const control = page.getByRole('switch', { name: /^Große Straßen meiden/ });
    await control.uncheck();
    expect(await contrast(control, 'panel')).toBeGreaterThanOrEqual(3);
  });

  test(`a button that is on stays readable under the pointer, ${colorScheme}`, async ({ page, open }) => {
    await page.emulateMedia({ colorScheme, reducedMotion: 'reduce' });
    await open({ view: VIEW });
    const draw = page.getByRole('switch', { name: 'Von Hand zeichnen' });
    await draw.click();
    await expect(draw).toBeChecked();
    await draw.hover();
    expect(await contrast(draw, 'words')).toBeGreaterThanOrEqual(4.5);
  });
}

test('a round can be planned and downloaded by names alone, the way a screen reader does it', async ({ page, open }) => {
  await open({ view: VIEW });
  const button = (name: string | RegExp) => page.getByRole('button', { name });
  const choose = async (what: string) => {
    await page.getByRole('searchbox', { name: 'Ort oder Straße suchen' }).fill(what);
    await page.getByRole('region', { name: 'Suchergebnisse' }).getByRole('button', { name: new RegExp(`^${what}`) }).first().press('Enter');
    await expect(page.getByRole('heading', { name: what, level: 2 })).toBeFocused();
  };
  await choose('Wernigerode');
  await button('Hier starten').press('Enter');
  await choose('Reddeber');
  await button('Als Punkt setzen').press('Enter');
  // the result is read out by itself
  await expect(page.locator('[aria-live=polite]').filter({ hasText: /\d km.*bergauf.*etwa \d+ Min/ })).toHaveCount(1, { timeout: 20_000 });
  await page.getByRole('switch', { name: 'Zurück zum Start' }).press('Space');
  await expect(page.getByRole('switch', { name: 'Zurück zum Start' })).toBeChecked();
  await finished(page);
  await button('Herunterladen').press('Enter');
  await expect(page.getByRole('heading', { name: 'Herunterladen' })).toBeFocused();
  const [file] = await Promise.all([page.waitForEvent('download'), button('Datei laden (GPX)').press('Enter')]);
  const places = track(await readFile(await file.path(), 'utf8'));
  expect(places.length).toBeGreaterThan(20);
  expect(places.at(-1)).toEqual(places[0]);
});

test('a route from the own position is not named after it', async ({ page, open, context }) => {
  await context.grantPermissions(['geolocation']);
  await context.setGeolocation({ longitude: RAILWAY[0], latitude: RAILWAY[1] });
  await open({ view: VIEW });
  await page.getByRole('button', { name: 'Mein Standort' }).click();
  await page.getByRole('button', { name: 'Hier starten' }).click();
  await page.waitForTimeout(1000); // the map moves there
  const start = (await point(page, 1).boundingBox())!;
  await page.mouse.click(start.x + 20, start.y - 100);
  await expect(point(page, 2)).toBeVisible();
  await finished(page);
  expect((await download(page)).name).not.toContain('Standort');
});

test('scale and sources do not overlap', async ({ page, open }) => {
  await open({ view: VIEW });
  await plan(page, RAILWAY, REDDEBER);
  await settled(page);
  const [scale, sources] = await Promise.all(['.maplibregl-ctrl-scale', '.maplibregl-ctrl-attrib'].map(async (what) => (await page.locator(what).boundingBox())!));
  expect(scale.x + scale.width <= sources.x || scale.y + scale.height <= sources.y).toBe(true);
});
