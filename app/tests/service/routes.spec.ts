// Keeping routes: saved on one device, found on another, put into folders, changed on both.
import { call, expect, onMap, openAccount, test, type Person, type Service } from './service';
import { finished, openMap, plan, RAILWAY, REDDEBER, SILSTEDT } from './planning';

/** The same person on a second device: signed in with the cookie of the first one. */
async function secondDevice(service: Service, first: Person, person: (options?: object) => Promise<Person>, options = {}) {
  const other = await person(options);
  await other.context.addCookies(await first.context.cookies());
  await other.page.addInitScript(() => localStorage.setItem('signed-in', 'yes'));
  await openMap(other.page, service.url);
  await onMap(other.page);
  return other;
}
const saved = (person: Person) => expect(person.page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
const figure = (person: Person) => person.page.getByRole('group', { name: 'Deine Strecke' }).locator('strong').innerText();

test('a route saved on one device is found on another, in its folder, with a picture', async ({ service, mara, person }) => {
  const { page } = mara;
  await call(page, 'POST', '/api/folders', { name: 'Nach der Arbeit' });
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  const sheet = page.getByRole('dialog', { name: 'Route sichern' });
  await expect(sheet.getByLabel('Name')).toHaveValue(/Wernigerode/);
  await sheet.getByLabel('Name').fill('');
  await sheet.getByRole('button', { name: 'Sichern' }).click();
  await expect(sheet.getByLabel('Name')).toHaveAccessibleDescription(/einen Namen/);
  await sheet.getByLabel('Name').fill('Feierabendrunde');
  await sheet.getByLabel('Ordner').selectOption('Nach der Arbeit');
  await sheet.getByRole('button', { name: 'Sichern' }).click();
  await saved(mara);

  const other = await secondDevice(service, mara, person, { viewport: { width: 1280, height: 800 }, isMobile: false, hasTouch: false }), desk = other.page;
  await desk.getByRole('button', { name: 'Deine Routen' }).click();
  await desk.getByRole('button', { name: /Nach der Arbeit/ }).click();
  const tile = desk.getByRole('region', { name: 'Nach der Arbeit' }).getByRole('listitem');
  await expect(tile).toContainText('Feierabendrunde');
  // The picture follows a moment later.
  await expect.poll(async () => (await call(desk, 'GET', '/api/routes')).routes[0].picture, { timeout: 25_000 }).not.toBeNull();
  await desk.reload();
  await expect.poll(() => desk.locator('.routes img').evaluate((image: HTMLImageElement) => image.naturalWidth)).toBe(480);
  await desk.getByRole('button', { name: /Feierabendrunde/ }).click();
  await finished(desk);
  expect(await figure(other)).toBe(await figure(mara));
  await saved(other);
});

test('changes are saved with one tap, and two devices do not overwrite each other', async ({ service, mara, person }) => {
  const { page } = mara;
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await saved(mara);
  const other = await secondDevice(service, mara, person), { page: second } = other;
  await second.getByRole('button', { name: 'Deine Routen' }).click();
  await second.getByRole('button', { name: /Wernigerode/ }).click();
  await finished(second);
  await saved(other);

  // Also after closing the page the plan still knows its saved copy.
  await openMap(page, service.url);
  await finished(page);
  await saved(mara);
  await page.getByRole('radio', { name: 'Gravel' }).check();
  await finished(page);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await saved(mara);

  await second.getByRole('radio', { name: 'Gravel' }).check();
  await finished(second);
  await second.getByRole('button', { name: 'Sichern', exact: true }).click();
  const sheet = second.getByRole('dialog', { name: 'Woanders geändert' });
  await sheet.getByLabel('Name').fill('Meine Fassung');
  await sheet.getByRole('button', { name: 'Als eigene Route sichern' }).click();
  await saved(other);
  const { routes } = await call(page, 'GET', '/api/routes');
  expect(routes.map((route: { name: string; version: number }) => [route.name === 'Meine Fassung', route.version])).toEqual([[true, 1], [false, 2]]);
});

test('a new route never replaces the one that was open before', async ({ service, mara }) => {
  const { page } = mara;
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await page.getByLabel('Name').fill('Die erste');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await saved(mara);
  await page.getByRole('button', { name: 'Deine Routen' }).click();
  await page.getByRole('button', { name: 'Neue Route' }).click();
  await expect(page.locator('.route-point')).toHaveCount(0);
  await page.waitForTimeout(600); // the browser keeps the empty plan
  // The map still shows the first route; the taps below are meant for this view.
  await page.evaluate(() => localStorage.setItem('map-view', '[10.79,51.835,11]'));
  await openMap(page, service.url);
  await plan(page, RAILWAY, SILSTEDT);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await page.getByLabel('Name').fill('Die zweite');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await saved(mara);
  const { routes } = await call(page, 'GET', '/api/routes');
  expect(routes.map((route: { name: string }) => route.name).sort()).toEqual(['Die erste', 'Die zweite']);
});

test('without an account saving says what it is for, and the plan waits', async ({ service, person }) => {
  const { page } = await person();
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await expect(page.getByRole('dialog')).toContainText('Mit einem Konto');
  await page.getByRole('dialog').getByRole('button', { name: 'Anmelden' }).click();
  await expect(page.getByRole('heading', { name: 'Anmelden' })).toBeVisible();
  await page.getByRole('button', { name: 'Karte' }).click();
  await finished(page);
});

test('looking through routes: search, folders, several at once', async ({ service, mara }) => {
  const { page } = mara;
  const line = (id: string, from: number[], to: number[]) => [id, { coordinates: [[...from, 240], [...to, 250]], sections: [{ start: 0, surface: 'asphalt', bigRoad: false, oneWay: false, steps: false }] }];
  for (const [name, place] of [['Brockenrunde', 'Schierke'], ['Flach nach Heudeber', 'Heudeber'], ['Neujahrsrunde', 'Wernigerode']]) {
    await call(page, 'POST', '/api/routes', { plan: { name, bike: 'road', avoidBigRoads: true, closed: false, points: [{ id: `${name[0]}1`, at: [10.78, 51.84] }, { id: `${name[0]}2`, at: [10.8, 51.86] }], legs: [{ id: name[0], kind: 'drawn', held: false }] }, lines: [line(name[0], [10.78, 51.84], [10.8, 51.86])], climb_m: 10, places: [place] });
  }
  await openAccount(page);
  await page.goto(`${service.url}/routes`);
  const routes = page.locator('.routes').getByRole('listitem');
  await expect(routes).toHaveCount(3);
  await page.getByRole('searchbox').fill('schierke');
  await expect(routes).toHaveCount(1);
  await page.getByRole('searchbox').fill('nirgendwo');
  await expect(page.getByText('Nichts gefunden')).toBeVisible();
  await page.getByRole('searchbox').fill('');

  await page.getByRole('button', { name: 'Auswählen' }).click();
  await page.getByRole('button', { name: /Brockenrunde/ }).click();
  await page.getByRole('button', { name: /Neujahrsrunde/ }).click();
  await expect(page.getByRole('status')).toContainText('2 Routen ausgewählt');
  await page.getByRole('button', { name: 'In Ordner legen' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Neuer Ordner' }).click();
  await page.getByLabel('Name').fill('Harz');
  await page.getByRole('button', { name: 'Anlegen' }).click();
  // The selection goes straight into the folder that was made for it.
  await expect(page.getByRole('region', { name: 'Harz' }).locator('.routes').getByRole('listitem')).toHaveCount(2);

  await page.getByRole('button', { name: 'Ordner ändern' }).click();
  await page.getByLabel('Name').fill('Oberharz');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('region', { name: 'Oberharz' })).toBeVisible();
  await page.getByRole('button', { name: 'Als Liste zeigen' }).click();
  await page.getByRole('button', { name: 'Auswählen' }).click();
  await page.getByRole('button', { name: /Brockenrunde/ }).click();
  await page.getByRole('button', { name: 'Umbenennen' }).click();
  await page.getByLabel('Name').fill('Brocken');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('button', { name: /^Brocken\b/ })).toBeVisible();
  await page.getByRole('button', { name: 'Ordner ändern' }).click();
  await page.getByRole('button', { name: 'Ordner löschen' }).click();
  await expect(page.getByRole('dialog')).toContainText('Die Routen darin bleiben');
  await page.getByRole('button', { name: 'Ordner löschen' }).click();
  await expect(routes).toHaveCount(3);
  await page.getByRole('button', { name: 'Auswählen' }).click();
  await page.getByRole('button', { name: /Heudeber/ }).click();
  await page.getByRole('button', { name: 'Löschen' }).click();
  await page.getByRole('button', { name: 'Endgültig löschen' }).click();
  await expect(routes).toHaveCount(2);
  await page.reload();
  await expect(page.getByRole('button', { name: 'Als Kacheln zeigen' })).toBeVisible();
});
