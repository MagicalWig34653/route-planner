// Riding together by link without an account, two lengths, planning at the same time, and opening it all without network.
import type { Page, TestInfo } from '@playwright/test';
import { call, expect, invite, onMap, test, type Person, type Service } from './service';
import { finished, openMap, plan, RAILWAY, REDDEBER, SILSTEDT } from './planning';

type Place = [number, number];
const figure = (page: Page) => page.getByRole('group', { name: 'Deine Strecke' }).locator('strong').first();

/** Plans these places and saves the route under this name. */
async function savedRoute(mara: Person, service: Service, name: string, ...places: Place[]) {
  const { page } = mara;
  await openMap(page, service.url);
  await plan(page, ...places);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  const sheet = page.getByRole('dialog', { name: 'Route sichern' });
  await sheet.getByLabel('Name').fill(name);
  await sheet.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
}

/** A second saved route, made from the start of the page again. */
async function anotherRoute(mara: Person, name: string, ...places: Place[]) {
  const { page } = mara;
  const made = await call(page, 'GET', '/api/routes');
  await page.evaluate(() => { indexedDB.deleteDatabase('route-planner'); localStorage.removeItem('saved-route'); });
  await page.reload();
  await expect(page.locator('[data-map=ready] canvas[aria-label*="setzt einen Punkt"]')).toBeAttached({ timeout: 30_000 });
  await plan(page, ...places);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  const sheet = page.getByRole('dialog', { name: 'Route sichern' });
  await sheet.getByLabel('Name').fill(name);
  await sheet.getByRole('button', { name: 'Sichern' }).click();
  await expect.poll(async () => (await call(page, 'GET', '/api/routes')).routes.length).toBe(made.routes.length + 1);
}

/** Arranges a ride along the route on the map; returns its link. */
async function arrange(mara: Person, name: string, short?: string) {
  const { page } = mara;
  await page.getByRole('button', { name: 'Einladen', exact: true }).click();
  await page.getByRole('button', { name: 'Zur Ausfahrt einladen' }).click();
  const sheet = page.getByRole('dialog', { name: 'Zur Ausfahrt einladen' });
  await sheet.getByLabel('Name der Ausfahrt').fill(name);
  await sheet.getByLabel('Uhrzeit').fill('09:00');
  if (short) await sheet.getByLabel('Zweite, kürzere Länge').selectOption({ label: await sheet.getByRole('option', { name: new RegExp(short) }).innerText() });
  await sheet.getByRole('button', { name: 'Ausfahrt anlegen' }).click();
  await expect(page).toHaveURL(/\/ride#id=\d+$/);
  await expect(page.getByRole('dialog')).toHaveCount(0);
  return page.getByLabel('Link').inputValue();
}

/** Somebody without an account who noted down everything sent to the server and received from it. */
async function guest(person: (options?: object) => Promise<Person>, options = {}) {
  const one = await person(options), sent: string[] = [], received: string[] = [];
  one.page.on('request', (request) => sent.push(`${request.url()} ${request.postData() ?? ''}`));
  one.page.on('response', (response) => {
    if (new URL(response.url()).pathname.startsWith('/api/')) void response.text().then((text) => received.push(text)).catch(() => {});
  });
  return { ...one, sent, received };
}

/** Opens the link, says who and where from, and takes the first meeting point offered. */
async function join(page: Page, link: string, name: string, start: string, length?: 'Kurz') {
  await page.goto(link);
  await expect(page.getByRole('heading', { name: 'Mara nimmt dich mit' })).toBeVisible();
  await expect(page.getByText('Du brauchst kein Konto.')).toBeVisible();
  if (length) await page.getByRole('radio', { name: /Kurz/ }).check({ force: true });
  await page.getByLabel('Dein Name').fill(name);
  // Whom the name goes to is a tap away, and the name is still there afterwards.
  await page.getByText('Alle mit diesem Link sehen deinen Namen').getByRole('link', { name: 'Betreiber und Datenschutz' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Betreiber und Datenschutz' })).toBeVisible();
  await page.getByRole('button', { name: 'Ausfahrt', exact: true }).click();
  await expect(page.getByLabel('Dein Name')).toHaveValue(name);
  await page.getByRole('searchbox').fill(start);
  await page.getByRole('region', { name: 'Suchergebnisse' }).getByRole('button').first().click();
  await page.getByRole('button', { name: 'Treffpunkt finden' }).click();
  await expect(page.getByRole('group', { name: 'Dein Treffpunkt' })).toBeVisible({ timeout: 30_000 });
  await page.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(page.getByRole('region', { name: 'Dein Treffpunkt' })).toBeVisible();
}

/** For whoever reviews the change: kept with the review pictures where those are asked for. */
const picture = (info: TestInfo, name: string) => (process.env.SHOTS ? `${process.env.SHOTS}/${name}-${info.project.name}.png` : info.outputPath(`${name}.png`));

/** A guest on the page behind the link who has a meeting point in front of them and has not agreed yet. */
async function aboutToJoin(person: (options?: object) => Promise<Person>, link: string) {
  const jonas = await person();
  await jonas.page.goto(link);
  await jonas.page.getByLabel('Dein Name').fill('Jonas');
  await jonas.page.getByRole('searchbox').fill('Silstedt');
  await jonas.page.getByRole('region', { name: 'Suchergebnisse' }).getByRole('button').first().click();
  await jonas.page.getByRole('button', { name: 'Treffpunkt finden' }).click();
  await expect(jonas.page.getByRole('group', { name: 'Dein Treffpunkt' })).toBeVisible({ timeout: 30_000 });
  await jonas.page.getByText('Alle mit diesem Link sehen').scrollIntoViewIfNeeded();
  await jonas.page.screenshot({ path: picture(test.info(), '83-ride-who-sees-it') });
  return jonas.page;
}

/** Everybody on the list of the ride, as the organizer sees it. */
async function riders(mara: Person) {
  await mara.page.reload();
  const list = mara.page.getByRole('list', { name: 'Wer mitfährt' });
  await expect(list).toBeVisible();
  return list.getByRole('listitem').filter({ hasText: 'Jonas' });
}

test('a join that arrived shows as joined although the network drops right after it', async ({ service, mara, person }, info) => {
  test.slow();
  await savedRoute(mara, service, 'Sonntagsrunde', RAILWAY, REDDEBER, SILSTEDT);
  const page = await aboutToJoin(person, await arrange(mara, 'Sonntag ins Grüne'));
  // The join gets through; everything the page asks afterwards does not.
  await page.route('**/api/ride/open', (route) => route.abort());
  await page.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(page.getByRole('region', { name: 'Dein Treffpunkt' })).toBeVisible();
  await page.screenshot({ path: picture(info, 'joined-network-gone') });
  await expect(await riders(mara)).toHaveCount(1);
});

test('a join whose answer is lost is found again and nobody is listed twice', async ({ service, mara, person }, info) => {
  test.slow();
  await savedRoute(mara, service, 'Sonntagsrunde', RAILWAY, REDDEBER, SILSTEDT);
  const page = await aboutToJoin(person, await arrange(mara, 'Sonntag ins Grüne'));
  // The server takes the join, the answer never arrives, and the network stays away.
  const lose = async () => {
    await page.route('**/api/ride/join', async (route) => { await route.fetch(); await route.abort(); });
    await page.route('**/api/ride/open', (route) => route.abort());
  };
  await lose();
  await page.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(page.getByRole('alert')).toContainText('Du stehst nie doppelt in der Liste');
  await page.getByRole('alert').scrollIntoViewIfNeeded();
  await page.screenshot({ path: picture(info, 'join-unconfirmed') });
  // Trying again, also in vain first: still one Jonas.
  await page.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(page.getByRole('alert')).toContainText('Du stehst nie doppelt in der Liste');
  await page.unroute('**/api/ride/join');
  await page.unroute('**/api/ride/open');
  await page.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(page.getByRole('region', { name: 'Dein Treffpunkt' })).toContainText('Losfahren um');
  await expect(await riders(mara)).toHaveCount(1);
});

test('after a lost answer the page finds the join by itself once the network is back, also after a reload', async ({ service, mara, person }, info) => {
  test.slow();
  await savedRoute(mara, service, 'Sonntagsrunde', RAILWAY, REDDEBER, SILSTEDT);
  const page = await aboutToJoin(person, await arrange(mara, 'Sonntag ins Grüne'));
  await page.route('**/api/ride/join', async (route) => { await route.fetch(); await route.abort(); });
  await page.route('**/api/ride/open', (route) => route.abort());
  await page.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(page.getByRole('alert')).toContainText('Du stehst nie doppelt in der Liste');
  await page.unroute('**/api/ride/open');
  await page.reload();
  // The way to the meeting point, worked out before, is still there.
  await expect(page.getByRole('region', { name: 'Dein Treffpunkt' })).toContainText('Losfahren um');
  await expect(page.getByRole('button', { name: 'Ich komme nicht mit' })).toBeVisible();
  await page.screenshot({ path: picture(info, 'joined-after-reload') });
  await expect(await riders(mara)).toHaveCount(1);
});

test('an invitation that does not load can be tried again on the page', async ({ service, mara, person }, info) => {
  test.slow();
  await savedRoute(mara, service, 'Sonntagsrunde', RAILWAY, REDDEBER, SILSTEDT);
  const link = await arrange(mara, 'Sonntag ins Grüne');
  const { page } = await person();
  let failures = 0;
  await page.route('**/api/ride/open', (route) => (failures++ ? route.abort() : route.fulfill({ status: 500, body: '' })));
  await page.goto(link);
  const again = page.getByRole('button', { name: 'Erneut versuchen' });
  await expect(page.getByRole('alert')).toContainText('Der Server antwortet gerade nicht');
  await page.screenshot({ path: picture(info, 'invitation-failed') });
  await again.click();
  await expect(page.getByRole('alert')).toContainText('Keine Verbindung');
  await page.unroute('**/api/ride/open');
  await again.click();
  await expect(page.getByRole('heading', { name: 'Mara nimmt dich mit' })).toBeVisible();
});

test('a ride with many people stays readable', async ({ service, mara }, info) => {
  test.slow();
  await savedRoute(mara, service, 'Sonntagsrunde', RAILWAY, REDDEBER, SILSTEDT);
  const link = await arrange(mara, 'Sonntag ins Grüne');
  const names = ['Jonas', 'Kim', 'Alex', 'Ben', 'Carla', 'Deniz', 'Emil', 'Finja', 'Greta', 'Hannes', 'Ida', 'Juri', 'Lena', 'Mats', 'Nora', 'Ole', 'Paula', 'Quirin', 'Rosa', 'Sami', 'Tilda', 'Ute', 'Vincent', 'Wiebke Annemarie von der Heidenreich'];
  const token = link.split('#')[1];
  for (const [i, name] of names.entries()) await call(mara.page, 'POST', '/api/ride/join', { token, name, length: 'long', at_m: 200 + i * 150 });
  await mara.page.reload();
  const list = mara.page.getByRole('list', { name: 'Wer mitfährt' });
  await expect(list.getByRole('listitem')).toHaveCount(names.length + 1);
  await expect(mara.page.locator('[data-map=ready]').first()).toBeAttached({ timeout: 30_000 });
  // With so many, the map shows where people meet without a pile of names; the list below has those.
  await expect(mara.page.locator('.ride-mark.dot')).toHaveCount(names.length);
  await expect(mara.page.locator('.ride-mark:not(.dot)')).toHaveText(['9:00 Mara']);
  await mara.page.screenshot({ path: picture(info, 'many-people') });
  await list.scrollIntoViewIfNeeded();
  await list.getByRole('listitem').last().scrollIntoViewIfNeeded();
  await mara.page.screenshot({ path: picture(info, 'many-people-end') });
  // Nothing sticks out to the side.
  expect(await mara.page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth)).toBe(true);
});

/** What a device remembers as its own start, to check that nobody else gets to see it. */
const ownStart = (page: Page) => page.evaluate(() => new Promise<Place>((resolve, reject) => {
  const open = indexedDB.open('route-planner-offline');
  open.onsuccess = () => {
    const all = open.result.transaction('items').objectStore('items').getAll();
    all.onsuccess = () => resolve((all.result as { data: { start: Place } }[])[0].data.start);
    all.onerror = () => reject(all.error);
  };
}));

/** Places as they could show up in a text, to about 100 m. */
const traces = ([lon, lat]: Place) => [String(lon).slice(0, 6), String(lat).slice(0, 6)];

test('three people arrange to ride by link; each gets a meeting point and nobody a foreign start', async ({ service, mara, person }, info) => {
  test.slow();
  await savedRoute(mara, service, 'Sonntagsrunde', RAILWAY, REDDEBER, SILSTEDT);
  const link = await arrange(mara, 'Sonntag ins Grüne');
  const riders = [['Jonas', 'Benzingerode'], ['Kim', 'Darlingerode'], ['Alex', 'Heudeber']] as const;
  const guests = [];
  for (const [name, from] of riders) {
    const one = await guest(person);
    await join(one.page, link, name, from);
    await one.page.screenshot({ path: info.outputPath(`meeting-point-${name}.png`) });
    guests.push(one);
  }
  const starts = await Promise.all(guests.map(({ page }) => ownStart(page)));
  expect(new Set(starts.map(String)).size).toBe(3);

  await guests[0].page.reload();
  const list = guests[0].page.getByRole('list', { name: 'Wer mitfährt' });
  await expect(list.getByRole('listitem')).toHaveCount(4);
  for (const [name] of riders) await expect(list).toContainText(name);

  await mara.page.reload();
  await expect(mara.page.getByRole('list', { name: 'Wer mitfährt' }).getByRole('listitem')).toHaveCount(4);
  await expect(mara.page.getByText('Du siehst nur Treffpunkte, nie die Starts der anderen.')).toBeVisible();
  const seenByMara = JSON.stringify(await call(mara.page, 'GET', `/api/rides/${mara.page.url().split('id=')[1]}`));

  for (const [i, { sent, received }] of guests.entries()) {
    // Nothing that left the device says where its owner starts.
    const toServer = sent.filter((line) => line.startsWith(`${service.url}/api/`));
    expect(toServer.some((line) => line.includes('/api/ride/join'))).toBe(true);
    for (const trace of traces(starts[i])) expect(toServer.join('\n')).not.toContain(trace);
    // And nobody else was told.
    for (const [j, start] of starts.entries()) {
      if (i === j) continue;
      for (const text of [...received, seenByMara]) expect(text).not.toContain(`[${start[0]},${start[1]}]`);
    }
  }
});

test('two lengths: both arrive together, the short one starts later', async ({ service, mara, person }) => {
  test.slow();
  await savedRoute(mara, service, 'Kurze Runde', RAILWAY, REDDEBER);
  await anotherRoute(mara, 'Lange Runde', SILSTEDT, RAILWAY, REDDEBER);
  const link = await arrange(mara, 'Zwei Längen', 'Kurze Runde');
  const jonas = await guest(person);
  await jonas.page.goto(link);
  await expect(jonas.page.getByText(/Beide kommen um \d+:\d\d an\. Lang ab 9:00, kurz ab \d+:\d\d\./)).toBeVisible();
  await join(jonas.page, link, 'Jonas', 'Reddeber', 'Kurz');
  await mara.page.reload();
  await expect(mara.page.getByRole('list', { name: 'Wer mitfährt' }).getByRole('listitem').filter({ hasText: 'Jonas' })).toContainText('kurze Runde');
  await expect(mara.page.getByText(/kurz .* gemeinsam an um/)).toBeVisible();
});

test('two people plan one route at the same time and see each other', async ({ service, mara, person }) => {
  test.slow();
  await savedRoute(mara, service, 'Gemeinsam', RAILWAY, REDDEBER);
  const jonas = await person();
  await invite(mara, jonas, 'Jonas', 'jonas@example.org');
  // Where wide fonts wrap the buttons of a saved route, the panel covers most of a phone: a taller one, so that both
  // can still tap the places.
  for (const { page } of [mara, jonas]) {
    const size = page.viewportSize()!;
    if (size.width < 600) await page.setViewportSize({ width: size.width, height: 1300 });
  }
  await openMap(mara.page, service.url);
  await finished(mara.page);
  await mara.page.getByRole('button', { name: 'Einladen', exact: true }).click();
  await mara.page.getByRole('button', { name: 'Zusammen planen' }).click();
  await mara.page.getByRole('button', { name: 'Link zum Mitplanen erzeugen' }).click();
  const link = await mara.page.getByLabel('Link').inputValue();
  await mara.page.getByRole('button', { name: 'Schließen' }).click();

  await jonas.page.addInitScript(() => localStorage.getItem('map-view') ?? localStorage.setItem('map-view', '[10.79,51.835,11]'));
  await jonas.page.goto(link);
  // Nothing happens to the account before the person says so.
  await expect(jonas.page.getByText('Was du änderst, sehen die anderen')).toBeVisible();
  await jonas.page.getByRole('button', { name: 'Mitplanen' }).click();
  await finished(jonas.page);
  await expect(jonas.page.locator('.route-point')).toHaveCount(2);
  await expect(jonas.page.getByRole('status').filter({ hasText: 'Mara plant mit' })).toBeVisible();
  await expect(mara.page.getByRole('status').filter({ hasText: 'Jonas plant mit' })).toBeVisible();

  // Both change it from the same state: what Jonas does stays on the way while Mara's change is already there.
  await jonas.page.route('**/api/routes/**', (route) => route.abort());
  // The route opened zoomed to fit; back to the view in which the test knows where places are.
  await jonas.page.evaluate(() => localStorage.setItem('map-view', '[10.79,51.835,11]'));
  await jonas.page.reload();
  // The figures are back before the map takes taps.
  await expect(jonas.page.locator('[data-map=ready] canvas[aria-label*="setzt einen Punkt"]')).toBeAttached({ timeout: 30_000 });
  await finished(jonas.page);
  await plan(jonas.page, SILSTEDT);
  await plan(mara.page, [10.77, 51.855]);
  await expect(mara.page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
  await expect(jonas.page.locator('.route-point')).toHaveCount(3);
  await jonas.page.unroute('**/api/routes/**');
  for (const { page } of [mara, jonas]) await expect(page.locator('.route-point')).toHaveCount(4, { timeout: 20_000 });
  await expect.poll(async () => await figure(jonas.page).innerText(), { timeout: 20_000 }).toBe(await figure(mara.page).innerText());

  // Mara ends it: the copy on Jonas's device goes too.
  await onDevice(jonas.page);
  const { routes } = await call(mara.page, 'GET', '/api/routes');
  await call(mara.page, 'DELETE', `/api/routes/${routes[0].id}/share`);
  await expect.poll(() => kept(jonas.page), { timeout: 20_000 }).toBe(0);

  // Signed out elsewhere: the app stops asking.
  await mara.page.getByRole('button', { name: 'Einladen', exact: true }).click();
  await mara.page.getByRole('button', { name: 'Zusammen planen' }).click();
  await mara.page.getByRole('button', { name: 'Link zum Mitplanen erzeugen' }).click();
  await mara.page.getByRole('button', { name: 'Schließen' }).click();
  let asked = 0;
  mara.page.on('request', (request) => { if (request.url().endsWith('/live')) asked++; });
  await expect.poll(() => asked, { timeout: 20_000 }).toBeGreaterThan(0);
  await mara.context.clearCookies();
  await expect(async () => {
    const before = asked;
    await mara.page.waitForTimeout(5_000);
    expect(asked).toBe(before);
  }).toPass({ timeout: 30_000 });
});

/** How many saved routes and rides this device keeps. */
const kept = (page: Page) => page.evaluate(() => new Promise<number>((resolve) => {
  const open = indexedDB.open('route-planner-offline');
  open.onsuccess = () => {
    const all = open.result.transaction('items').objectStore('items').count();
    all.onsuccess = () => resolve(all.result);
  };
}));

test('a saved route and a joined ride open without network, with line, figures and map', async ({ service, person }, info) => {
  test.slow();
  const mara = await person({ serviceWorkers: 'allow' });
  const { joinWithPasskey } = await import('./service');
  await joinWithPasskey(mara.page, service.adminLink(), 'Mara', 'mara@example.org');
  await mara.page.getByRole('button', { name: 'Später' }).click();
  await onMap(mara.page);
  await savedRoute(mara, service, 'Für unterwegs', RAILWAY, REDDEBER);
  const link = await arrange(mara, 'Unterwegs');
  const jonas = await guest(person, { serviceWorkers: 'allow' });
  await join(jonas.page, link, 'Jonas', 'Silstedt');

  await mara.page.goto(`${service.url}/routes`);
  await expect(mara.page.getByRole('listitem').filter({ hasText: 'Für unterwegs' })).toContainText('Auch ohne Netz', { timeout: 30_000 });
  await onDevice(jonas.page);
  const length = await mara.page.getByRole('listitem').filter({ hasText: 'Für unterwegs' }).locator('small').first().innerText();

  await service.halt();
  for (const { context } of [mara, jonas]) await context.setOffline(true);

  await mara.page.goto(`${service.url}/`);
  await mara.page.getByRole('button', { name: 'Deine Routen' }).click();
  await expect(mara.page.getByText('Ohne Netz', { exact: true })).toBeVisible();
  await mara.page.getByRole('button', { name: /Für unterwegs/ }).click();
  await expect(figure(mara.page)).toHaveText(length.split(', ')[0]);
  await expect(mara.page.getByRole('group', { name: 'Deine Strecke' })).toContainText('bergauf');
  await expect(mara.page.locator('.route-point')).toHaveCount(2);
  await mapDrawn(mara.page);
  await lineDrawn(mara.page);
  await mara.page.screenshot({ path: info.outputPath('saved-route-offline.png') });

  // A fresh start of the app, as after closing it on the way.
  await jonas.page.goto('about:blank');
  await jonas.page.goto(link);
  await expect(jonas.page.getByText('Ohne Netz: Das ist der Stand')).toBeVisible();
  await expect(jonas.page.getByRole('region', { name: 'Dein Treffpunkt' })).toContainText('Losfahren um');
  await mapDrawn(jonas.page);
  await lineDrawn(jonas.page);
  await jonas.page.screenshot({ path: info.outputPath('ride-offline.png') });
});

test('signing out leaves neither routes nor rides on the device', async ({ service, person }) => {
  test.slow();
  const mara = await person();
  const { joinWithPasskey, openAccount } = await import('./service');
  await joinWithPasskey(mara.page, service.adminLink(), 'Mara', 'mara@example.org');
  await mara.page.getByRole('button', { name: 'Später' }).click();
  await onMap(mara.page);
  await savedRoute(mara, service, 'Von zu Hause', RAILWAY, REDDEBER);
  const link = await arrange(mara, 'Unterwegs');
  await join(mara.page, link, 'Zweitname', 'Silstedt').catch(async () => {
    // Signed in, the page behind the link reads the same.
    throw new Error('the guest flow must work for somebody signed in too');
  });
  await onDevice(mara.page);
  await mara.page.goto(`${service.url}/`);
  await openAccount(mara.page);
  await mara.page.getByRole('button', { name: 'Abmelden', exact: true }).click();
  await expect(mara.page.getByRole('button', { name: 'Anmelden', exact: true })).toBeVisible();
  await expect.poll(() => mara.page.evaluate(() => new Promise<number>((resolve) => {
    const open = indexedDB.open('route-planner-offline');
    open.onsuccess = () => {
      const all = open.result.transaction('items').objectStore('items').count();
      all.onsuccess = () => resolve(all.result);
    };
  }))).toBe(0);
  expect(await mara.page.evaluate(() => localStorage.getItem('saved-route'))).toBeNull();
});

/** Until the things kept on this device have their map. */
const onDevice = (page: Page) => expect.poll(() => page.evaluate(() => new Promise<boolean>((resolve) => {
  const open = indexedDB.open('route-planner-offline');
  open.onsuccess = () => {
    const all = open.result.transaction('items').objectStore('items').getAll();
    all.onsuccess = () => resolve(all.result.length > 0 && (all.result as { tiles: string[] }[]).every(({ tiles }) => tiles.length > 0));
  };
})), { timeout: 30_000 }).toBe(true);

/** The map shows streets and land, not an empty sheet: a picture of it with one colour would pack very small. */
async function mapDrawn(page: Page) {
  const map = page.locator('[data-map=ready]').first();
  await expect(map).toBeAttached({ timeout: 30_000 });
  await expect.poll(async () => (await map.screenshot({ type: 'jpeg', quality: 60 })).length / ((await map.boundingBox())!.width * (await map.boundingBox())!.height), { timeout: 30_000 }).toBeGreaterThan(0.04);
}

/**
 * The route itself is on the map, not only its points: the canvas alone (points and panels hidden) holds a long run of
 * the line's red. Nothing else on the map comes near it.
 */
async function lineDrawn(page: Page) {
  const map = page.locator('[data-map=ready]').first();
  await expect.poll(async () => {
    const picture = await page.screenshot({ clip: (await map.boundingBox())!, style: 'body * { visibility: hidden !important; } .maplibregl-canvas { visibility: visible !important; }' });
    return page.evaluate(async (data) => {
      // An image element, not fetch: the policy of the app allows data: for pictures only.
      const image = new Image();
      image.src = data;
      await image.decode();
      const context = new OffscreenCanvas(image.width, image.height).getContext('2d')!;
      context.drawImage(image, 0, 0);
      const { data: pixels } = context.getImageData(0, 0, image.width, image.height);
      let red = 0;
      for (let i = 0; i < pixels.length; i += 4) {
        if (Math.abs(pixels[i] - 0xc9) < 16 && Math.abs(pixels[i + 1] - 0x38) < 16 && Math.abs(pixels[i + 2] - 0x1c) < 16) red++;
      }
      // Line pixels for each pixel of the longer side: a line across the view has at least one.
      return red / Math.max(image.width, image.height);
    }, `data:image/png;base64,${picture.toString('base64')}`);
  }, { timeout: 30_000 }).toBeGreaterThan(1);
}

test('the list of map data is on the device as soon as the app is', async ({ service, person }) => {
  const { page } = await person({ serviceWorkers: 'allow' });
  await page.goto(service.url);
  // The first visit asks for it before anything of the app can keep it.
  await expect.poll(() => page.evaluate(async () => {
    await navigator.serviceWorker.ready;
    return Boolean(await caches.match('/data/manifest.json', { ignoreVary: true }));
  }), { timeout: 30_000 }).toBe(true);
});
