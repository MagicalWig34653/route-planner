// Groups: somebody proposes a route from a meeting point, a leader approves it, then the group sees it. Never the way
// from home.
import type { Page, TestInfo } from '@playwright/test';
import { openMap, plan, RAILWAY, REDDEBER, SILSTEDT } from './planning';
import { call, expect, invite, test, type Person, type Service } from './service';

/** For whoever reviews the change: kept with the review pictures where those are asked for. */
const picture = (info: TestInfo, name: string) => (process.env.SHOTS ? `${process.env.SHOTS}/${name}-${info.project.name}.png` : info.outputPath(`${name}.png`));
const shot = async (page: Page, info: TestInfo, name: string) => void (await page.screenshot({ path: picture(info, name), animations: 'disabled' }));

/** Metres between two places, near enough for this test. */
const metres = (a: number[], b: number[]) => Math.hypot((a[0] - b[0]) * 68_700, (a[1] - b[1]) * 111_320);

const tours = (page: Page) => page.getByRole('region', { name: 'Touren der Gruppe' });

/** Plans a way from the station and saves it, as somebody who lives there would. */
async function savedRoute(one: Person, service: Service, name: string) {
  const { page } = one;
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  const sheet = page.getByRole('dialog', { name: 'Route sichern' });
  await sheet.getByLabel('Name').fill(name);
  await sheet.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
}

async function newGroup(mara: Person, service: Service, name: string, way: RegExp) {
  const { page } = mara;
  await page.goto(`${service.url}/groups`);
  await page.getByRole('button', { name: 'Neue Gruppe' }).click();
  const sheet = page.getByRole('dialog', { name: 'Neue Gruppe' });
  await sheet.getByLabel('Name').fill(name);
  await sheet.getByLabel('Beschreibung').fill('Dienstags um sechs, gemütlich.');
  await sheet.getByRole('radio', { name: way }).check();
  await sheet.getByRole('button', { name: 'Gruppe anlegen' }).click();
  await expect(page.getByRole('heading', { level: 1, name })).toBeVisible();
  return page.url();
}

test('a member proposes a tour, a leader approves it, then everybody in the group sees it and never the start', async ({ service, mara, person }, info) => {
  test.slow();
  const tom = await person(), eve = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await invite(mara, eve, 'Eve', 'eve@example.org');
  const group = await newGroup(mara, service, 'Feierabendrunde', /Sofort/);

  // Both find the group under "Gruppen" from their routes, see only what outsiders see, and join.
  for (const one of [tom, eve]) {
    await one.page.getByRole('button', { name: 'Deine Routen' }).click();
    await one.page.getByRole('button', { name: 'Gruppen' }).click();
    await one.page.getByRole('link', { name: /Feierabendrunde/ }).click();
    await expect(one.page.getByText('Dienstags um sechs, gemütlich.')).toBeVisible();
    await expect(one.page.getByRole('list', { name: 'Mitglieder' })).toHaveCount(0);
    if (one === tom) await shot(one.page, info, 'group-outsider');
    await one.page.getByRole('button', { name: 'Beitreten' }).click();
    await expect(one.page.getByRole('list', { name: 'Mitglieder' })).toBeVisible();
  }

  await savedRoute(tom, service, 'Zur Mühle');
  await tom.page.goto(group);
  await tom.page.getByRole('button', { name: 'Tour vorschlagen' }).click();
  const sheet = tom.page.getByRole('dialog', { name: 'Tour vorschlagen' });
  await sheet.getByLabel('Deine Route').selectOption({ label: 'Zur Mühle' });
  const meeting = sheet.getByRole('group', { name: 'Treffpunkt' });
  await expect(meeting.getByRole('radio').first()).toBeAttached({ timeout: 30_000 });
  await meeting.getByRole('radio').first().check();
  // The name of a route may hold the street it starts in: the tour is named anew.
  await expect(sheet.getByLabel('Name der Tour')).toHaveValue('');
  await sheet.getByLabel('Name der Tour').fill('Zur Mühle');
  await shot(tom.page, info, 'group-propose');
  await sheet.getByRole('button', { name: 'Vorschlagen' }).click();
  await expect(tom.page.getByRole('region', { name: 'Deine Vorschläge' })).toContainText('Wartet auf Freigabe');
  await shot(tom.page, info, 'group-waiting');

  // Before the approval: nobody else.
  await eve.page.reload();
  await expect(eve.page.getByRole('list', { name: 'Mitglieder' })).toBeVisible();
  await expect(eve.page.getByText('Zur Mühle')).toHaveCount(0);

  await mara.page.reload();
  const waiting = mara.page.getByRole('region', { name: 'Wartet auf dich' });
  await waiting.getByRole('link', { name: /Zur Mühle/ }).click();
  await expect(mara.page.locator('.ride-mark')).toBeVisible({ timeout: 30_000 });
  await mara.page.waitForTimeout(2500); // the map draws
  await shot(mara.page, info, 'tour-to-approve');
  await mara.page.getByRole('button', { name: 'Freigeben' }).click();
  await mara.page.getByRole('dialog', { name: 'Tour freigeben' }).getByRole('button', { name: 'Freigeben' }).click();
  await expect(mara.page.getByText('Alle in der Gruppe sehen diese Tour.')).toBeVisible();

  await eve.page.reload();
  await expect(tours(eve.page)).toContainText('Zur Mühle');
  await shot(eve.page, info, 'group-approved');
  await tours(eve.page).getByRole('link', { name: /Zur Mühle/ }).click();
  await expect(eve.page.getByRole('heading', { level: 1, name: 'Zur Mühle' })).toBeVisible();
  await expect(eve.page.locator('.ride-mark')).toBeVisible({ timeout: 30_000 });
  await eve.page.waitForTimeout(1500); // the map draws
  await shot(eve.page, info, 'tour-approved');
  const id = Number(/tour=(\d+)/.exec(eve.page.url())![1]);
  const { course, meeting_point } = await call(eve.page, 'GET', `/api/tours/${id}`);
  // How far the meeting point is from where the route starts is nobody's business either.
  expect(meeting_point).not.toMatch(/km/);
  expect(Math.min(...course.map((at: number[]) => metres(at, RAILWAY)))).toBeGreaterThan(500);
  const download = eve.page.waitForEvent('download');
  await eve.page.getByRole('button', { name: 'Als GPX laden' }).click();
  expect((await download).suggestedFilename()).toBe('zur-muehle.gpx');
});

test('a tour is returned with a reason, sorted into a folder and removed', async ({ service, mara, person }, info) => {
  test.slow();
  const tom = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  const group = await newGroup(mara, service, 'Feierabendrunde', /Sofort/);
  const id = Number(/id=(\d+)/.exec(group)![1]);
  await call(tom.page, 'POST', `/api/groups/${id}/join`, {});
  await savedRoute(tom, service, 'Zur Mühle');
  const [route] = (await call(tom.page, 'GET', '/api/routes')).routes;
  const propose = () => call(tom.page, 'POST', `/api/groups/${id}/tours`, { route_id: route.id, name: 'Zur Mühle', meeting_point: 'Ortsmitte Reddeber', at: REDDEBER });
  await propose();

  await mara.page.reload();
  await mara.page.getByRole('region', { name: 'Wartet auf dich' }).getByRole('link', { name: /Zur Mühle/ }).click();
  await mara.page.getByRole('button', { name: 'Zurückgeben' }).click();
  const back = mara.page.getByRole('dialog', { name: 'Tour zurückgeben' });
  await back.getByRole('button', { name: 'Zurückgeben' }).click();
  await expect(back.getByText('Schreib kurz, warum.')).toBeVisible();
  await back.getByLabel('Grund').fill('Die Brücke ist gesperrt.');
  await back.getByRole('button', { name: 'Zurückgeben' }).click();
  await expect(mara.page.getByText('Zurückgegeben: Die Brücke ist gesperrt.')).toBeVisible();

  await tom.page.goto(group);
  await expect(tom.page.getByRole('region', { name: 'Deine Vorschläge' })).toContainText('Die Brücke ist gesperrt.');
  await shot(tom.page, info, 'group-returned');

  // Again, this time approved into a new folder.
  await propose();
  await mara.page.goto(group);
  await mara.page.getByRole('button', { name: 'Gruppe verwalten' }).click();
  const manage = mara.page.getByRole('dialog', { name: 'Gruppe verwalten' });
  await manage.getByRole('button', { name: 'Neuer Ordner' }).click();
  const folder = mara.page.getByRole('dialog', { name: 'Neuer Ordner' });
  await folder.getByLabel('Name').fill('Sommer');
  await folder.getByRole('button', { name: 'Anlegen' }).click();
  await expect(mara.page.getByRole('dialog')).toHaveCount(0);
  await mara.page.getByRole('region', { name: 'Wartet auf dich' }).getByRole('link', { name: /Zur Mühle/ }).click();
  await mara.page.getByRole('button', { name: 'Freigeben' }).click();
  const approve = mara.page.getByRole('dialog', { name: 'Tour freigeben' });
  await approve.getByLabel('Ordner').selectOption({ label: 'Sommer' });
  await approve.getByRole('button', { name: 'Freigeben' }).click();
  await expect(mara.page.getByText('Alle in der Gruppe sehen diese Tour.')).toBeVisible();

  await tom.page.goto(group);
  await tom.page.reload();
  await tours(tom.page).getByRole('button', { name: 'Sommer' }).click();
  await expect(tours(tom.page)).toContainText('Zur Mühle');
  await shot(tom.page, info, 'group-folder');

  await tours(tom.page).getByRole('link', { name: /Zur Mühle/ }).click();
  await expect(tom.page.getByRole('heading', { level: 1, name: 'Zur Mühle' })).toBeVisible();
  await tom.page.getByRole('button', { name: 'Tour löschen' }).click();
  await tom.page.getByRole('dialog', { name: 'Tour löschen' }).getByRole('button', { name: 'Löschen' }).click();
  await expect(tom.page.getByRole('heading', { level: 1, name: 'Feierabendrunde' })).toBeVisible();
  await expect(tours(tom.page)).not.toContainText('Zur Mühle');
});

test('asking to join, the invitation link and the last leader', async ({ service, mara, person }, info) => {
  test.slow();
  const tom = await person(), eve = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await invite(mara, eve, 'Eve', 'eve@example.org');
  const asking = await newGroup(mara, service, 'Auf Anfrage', /Auf Anfrage/);
  await tom.page.goto(asking);
  await tom.page.getByRole('button', { name: 'Anfrage senden' }).click();
  await expect(tom.page.getByText('Deine Anfrage wartet')).toBeVisible();
  await mara.page.reload();
  const waiting = mara.page.getByRole('region', { name: 'Wartet auf dich' });
  await expect(waiting).toContainText('Tom möchte beitreten');
  await shot(mara.page, info, 'group-request');
  await waiting.getByRole('button', { name: 'Aufnehmen' }).click();
  await expect(mara.page.getByRole('list', { name: 'Mitglieder' })).toContainText('Tom');

  const closed = await newGroup(mara, service, 'Nur mit Link', /Nur mit Einladungslink/);
  await eve.page.goto(closed);
  await expect(eve.page.getByText('Beitreten geht hier nur mit einem Einladungslink')).toBeVisible();
  await expect(eve.page.getByRole('button', { name: 'Beitreten' })).toHaveCount(0);
  await mara.page.getByRole('button', { name: 'Gruppe verwalten' }).click();
  await mara.page.getByRole('dialog').getByRole('button', { name: 'Einladungslink erstellen' }).click();
  const link = await mara.page.getByRole('dialog').getByLabel('Link', { exact: true }).inputValue();
  await shot(mara.page, info, 'group-manage');
  await eve.page.goto('about:blank');
  await eve.page.goto(link);
  await eve.page.getByRole('button', { name: 'Beitreten' }).click();
  await expect(eve.page.getByRole('list', { name: 'Mitglieder' })).toContainText('Eve');

  // The only leader cannot just go.
  // Eve has joined meanwhile; without her the only leader could only delete the group.
  await mara.page.reload();
  await mara.page.getByRole('button', { name: 'Gruppe verlassen' }).click();
  const leaving = mara.page.getByRole('dialog', { name: 'Gruppe verlassen' });
  await leaving.getByRole('button', { name: 'Verlassen' }).click();
  await expect(leaving.getByRole('alert')).toContainText('Gib zuerst jemand anderem die Verantwortung');
  await shot(mara.page, info, 'group-last-leader');
  await mara.page.keyboard.press('Escape');
  await mara.page.getByRole('list', { name: 'Mitglieder' }).getByRole('button', { name: /Eve/ }).click();
  await mara.page.getByRole('dialog', { name: 'Eve' }).getByRole('button', { name: 'Verantwortung geben' }).click();
  await expect(mara.page.getByRole('list', { name: 'Mitglieder' }).getByRole('button', { name: /Eve.*Verantwortlich/ })).toBeVisible();
  await mara.page.getByRole('button', { name: 'Gruppe verlassen' }).click();
  await leaving.getByRole('button', { name: 'Verlassen' }).click();
  await expect(mara.page.getByRole('button', { name: 'Neue Gruppe' })).toBeVisible();
});

test('requests are declined or taken back, people and folders are changed and removed, the group is deleted', async ({ service, mara, person }, info) => {
  test.slow();
  const tom = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  const group = await newGroup(mara, service, 'Auf Anfrage', /Auf Anfrage/);
  const requests = mara.page.getByRole('region', { name: 'Wartet auf dich' });
  const people = mara.page.getByRole('list', { name: 'Mitglieder' });
  const sheet = (name: string) => mara.page.getByRole('dialog', { name, exact: true });
  const manage = async () => {
    await mara.page.getByRole('button', { name: 'Gruppe verwalten' }).click();
    return sheet('Gruppe verwalten');
  };
  const ask = () => tom.page.getByRole('button', { name: 'Anfrage senden' }).click();

  await tom.page.goto(group);
  await ask();
  await tom.page.getByRole('button', { name: 'Anfrage zurückziehen' }).click();
  await expect(tom.page.getByRole('button', { name: 'Anfrage senden' })).toBeVisible();
  await ask();
  await mara.page.reload();
  await requests.getByRole('button', { name: 'Ablehnen' }).click();
  await expect(requests).toHaveCount(0);
  await expect(people).not.toContainText('Tom');
  await tom.page.reload();
  await ask();
  await expect(tom.page.getByText('Deine Anfrage wartet')).toBeVisible();
  await mara.page.reload();
  await requests.getByRole('button', { name: 'Aufnehmen' }).click();

  // Responsibility is given and taken again, then Tom is removed.
  const open = () => people.getByRole('button', { name: /Tom/ }).click();
  await open();
  await sheet('Tom').getByRole('button', { name: 'Verantwortung geben' }).click();
  await expect(people.getByRole('button', { name: /Tom.*Verantwortlich/ })).toBeVisible();
  await open();
  await sheet('Tom').getByRole('button', { name: 'Verantwortung nehmen' }).click();
  await expect(people.getByRole('button', { name: /Tom.*Verantwortlich/ })).toHaveCount(0);
  await open();
  await sheet('Tom').getByRole('button', { name: 'Aus der Gruppe entfernen' }).click();
  await sheet('Tom').getByRole('button', { name: 'Entfernen', exact: true }).click();
  await expect(people).not.toContainText('Tom');
  await tom.page.reload();
  await expect(tom.page.getByRole('button', { name: 'Anfrage senden' })).toBeVisible();

  // The group itself.
  let dialog = await manage();
  await dialog.getByLabel('Name').fill('Sonntagsrunde');
  await dialog.getByRole('button', { name: 'Sichern' }).click();
  await expect(mara.page.getByRole('heading', { level: 1, name: 'Sonntagsrunde' })).toBeVisible();

  // An ended link lets nobody in.
  dialog = await manage();
  await dialog.getByRole('button', { name: 'Einladungslink erstellen' }).click();
  const link = await dialog.getByLabel('Link', { exact: true }).inputValue();
  await dialog.getByRole('button', { name: 'Link beenden' }).click();
  await sheet('Link beenden').getByRole('button', { name: 'Link beenden' }).click();
  await expect(mara.page.getByRole('dialog')).toHaveCount(0);
  await tom.page.goto('about:blank');
  await tom.page.goto(link);
  await expect(tom.page.getByRole('alert')).toBeVisible();
  await expect(tom.page.getByRole('button', { name: 'Beitreten' })).toHaveCount(0);

  // A folder is made, renamed and removed.
  const folders = mara.page.getByRole('group', { name: 'Ordner' });
  dialog = await manage();
  await dialog.getByRole('button', { name: 'Neuer Ordner' }).click();
  await sheet('Neuer Ordner').getByLabel('Name').fill('Sommer');
  await sheet('Neuer Ordner').getByRole('button', { name: 'Anlegen' }).click();
  await expect(folders).toContainText('Sommer');
  dialog = await manage();
  await dialog.getByRole('button', { name: 'Sommer' }).click();
  await sheet('Ordner ändern').getByLabel('Name').fill('Winter');
  await sheet('Ordner ändern').getByRole('button', { name: 'Sichern' }).click();
  await expect(folders).toContainText('Winter');
  dialog = await manage();
  await dialog.getByRole('button', { name: 'Winter' }).click();
  await sheet('Ordner ändern').getByRole('button', { name: 'Ordner löschen' }).click();
  await sheet('Ordner löschen').getByRole('button', { name: 'Ordner löschen' }).click();
  await expect(folders).toHaveCount(0);
  await shot(mara.page, info, 'group-changed');

  dialog = await manage();
  await dialog.getByRole('button', { name: 'Gruppe löschen' }).click();
  await sheet('Gruppe löschen').getByRole('button', { name: 'Gruppe löschen' }).click();
  await expect(mara.page.getByRole('button', { name: 'Neue Gruppe' })).toBeVisible();
  await expect(mara.page.getByRole('link', { name: /Sonntagsrunde/ })).toHaveCount(0);
});

test('from a group the data protection page says what groups keep, and leads back to the group', async ({ service, mara }, info) => {
  const group = await newGroup(mara, service, 'Feierabendrunde', /Sofort/);
  const { page } = mara;
  await page.getByRole('link', { name: 'Betreiber und Datenschutz' }).last().click();
  const groups = page.getByRole('region', { name: 'Gruppen' });
  await expect(groups).toContainText('Jedes Konto auf diesem Server sieht von jeder Gruppe Name, Beschreibung, Mitgliederzahl');
  await expect(groups).toContainText('eine Kopie deiner Strecke ab dem Treffpunkt');
  await expect(page.getByText('Freigegebene Touren bleiben in der Gruppe')).toBeVisible();
  await groups.scrollIntoViewIfNeeded();
  await shot(page, info, 'group-privacy');
  await page.getByRole('button', { name: 'Gruppe', exact: true }).last().click(); // the way back keeps the name of the view
  await expect(page.getByRole('heading', { level: 1, name: 'Feierabendrunde' })).toBeVisible();
  expect(page.url()).toBe(group);
});
