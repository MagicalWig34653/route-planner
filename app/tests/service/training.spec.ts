// The training calendar, as somebody without a trainer uses it, and an assistant beside them.
import { assistant } from './assistant';
import { call, expect, invite, onMap, test, type Person, type Service } from './service';
import type { Page } from '@playwright/test';

/** Monday. */
const TODAY = new Date('2027-01-04T09:00:00+01:00');
const dayOf = (page: Page, day: string) => page.getByLabel(day, { exact: true });
const add = (page: Page, day: string) => page.getByRole('button', { name: `Training am ${day} hinzufügen` }).click();
const news = (page: Page) => page.getByRole('status').filter({ hasText: '„' });
const workouts = (page: Page) => page.getByRole('link', { name: /Min|Std/ });

async function openTraining({ page }: Person, service: Service) {
  await page.clock.setFixedTime(TODAY);
  await page.goto(`${service.url}/training`);
  await expect(page.getByRole('heading', { name: '4. bis 10. Januar' })).toBeVisible();
}
const saveRoute = (page: Page, name: string) => call(page, 'POST', '/api/routes', { plan: { name, bike: 'road', avoidBigRoads: true, closed: false, points: [{ id: '1', at: [10.78, 51.84] }, { id: '2', at: [10.8, 51.86] }], legs: [{ id: 'a', kind: 'drawn', held: false }] }, lines: [['a', { coordinates: [[10.78, 51.84, 240], [10.8, 51.86, 250]], sections: [{ start: 0, surface: 'asphalt', bigRoad: false, oneWay: false, steps: false }] }]], climb_m: 10, places: ['Wernigerode'] });

test('somebody without a trainer plans two weeks: ready-made, their own, a route; moves, copies, takes back', async ({ service, mara, person }) => {
  test.slow();
  const tom = await person(), { page } = tom;
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await saveRoute(page, 'Brockenrunde');
  await page.getByRole('button', { name: 'Training', exact: true }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Training' })).toBeVisible();
  await openTraining(tom, service);
  await expect(page.getByText('In dieser Woche ist noch nichts geplant')).toBeVisible();

  // Ready-made.
  const sheet = page.getByRole('dialog');
  await add(page, 'Dienstag, 5. Januar');
  await expect(sheet.getByLabel('Tag')).toHaveValue('2027-01-05');
  await sheet.getByRole('button', { name: /3 × 12 Minuten zügig/ }).click();
  await expect(dayOf(page, 'Dienstag, 5. Januar')).toContainText('1 Std 16 Min');

  // Put together by hand.
  await add(page, 'Donnerstag, 7. Januar');
  await sheet.getByRole('button', { name: 'Selbst zusammenstellen' }).click();
  await page.getByRole('button', { name: 'Einplanen' }).click();
  await expect(page.getByLabel('Name')).toHaveAccessibleDescription(/einen Namen/);
  await page.getByLabel('Name').fill('Kurze Berge');
  const first = page.getByRole('group', { name: 'Schritt 1', exact: true });
  await first.getByRole('textbox').fill('Einfahren');
  await first.getByLabel('Min').fill('20');
  await page.getByRole('button', { name: 'Wiederholung', exact: true }).click();
  const repeated = page.getByRole('group', { name: 'Wiederholung 2', exact: true });
  await repeated.getByRole('spinbutton').first().fill('4');
  await repeated.getByLabel('Min').first().fill('2');
  await repeated.getByLabel('Sek').first().fill('30');
  await repeated.getByLabel('Bereich').first().selectOption('5 · Hart');
  await repeated.getByLabel('Min').last().fill('3');
  await page.getByRole('button', { name: 'Schritt', exact: true }).click();
  await page.getByRole('button', { name: 'Schritt 3 nach oben' }).click();
  await page.getByRole('button', { name: 'Schritt 2 nach unten' }).click();
  await expect(page.getByText('52 Min, Belastung 122')).toBeVisible();
  await page.getByLabel('Notiz').fill('Am Steinberg');

  // What is written waits while the person looks elsewhere.
  await page.getByRole('button', { name: 'Training', exact: true }).click();
  await add(page, 'Donnerstag, 7. Januar');
  await sheet.getByRole('button', { name: 'Selbst zusammenstellen' }).click();
  await expect(page.getByText('Dein Entwurf ist noch da')).toBeVisible();
  await expect(page.getByLabel('Name')).toHaveValue('Kurze Berge');
  await page.getByRole('button', { name: 'Einplanen' }).click();
  await expect(dayOf(page, 'Donnerstag, 7. Januar')).toContainText('Kurze Berge');

  // One of the saved routes.
  await add(page, 'Sonntag, 10. Januar');
  await sheet.getByRole('button', { name: 'Route fahren' }).click();
  await sheet.getByRole('button', { name: /Brockenrunde/ }).click();
  await expect(dayOf(page, 'Sonntag, 10. Januar')).toContainText('Brockenrunde');
  await expect(page.getByText(/^3 Trainings, .* geplant$/)).toBeVisible();

  // Moving, and taking it back.
  await dayOf(page, 'Donnerstag, 7. Januar').getByRole('link').click();
  await expect(page.getByRole('heading', { level: 1, name: 'Kurze Berge' })).toBeVisible();
  await expect(page.getByText('4-mal nacheinander')).toBeVisible();
  await expect(page.getByText('Am Steinberg')).toBeVisible();
  await page.getByRole('button', { name: 'Verschieben' }).click();
  await sheet.getByLabel('Auf welchen Tag?').fill('2027-01-09');
  await sheet.getByRole('button', { name: 'Verschieben' }).click();
  await expect(news(page)).toContainText('„Kurze Berge“ steht jetzt am Sa, 9. Januar.');
  await expect(dayOf(page, 'Samstag, 9. Januar')).toContainText('Kurze Berge');
  await page.getByRole('button', { name: 'Rückgängig' }).click();
  await expect(dayOf(page, 'Donnerstag, 7. Januar')).toContainText('Kurze Berge');
  await expect(dayOf(page, 'Samstag, 9. Januar')).not.toContainText('Kurze Berge');

  // A route for it.
  await dayOf(page, 'Donnerstag, 7. Januar').getByRole('link').click();
  await page.getByRole('button', { name: 'Route anhängen' }).click();
  await sheet.getByRole('button', { name: /Brockenrunde/ }).click();
  await expect(page.getByRole('region', { name: 'Route' })).toContainText('Brockenrunde');
  await page.reload();
  await expect(page.getByRole('region', { name: 'Route' })).toContainText('Brockenrunde');

  // The second week: the whole first one again, and one workout more.
  await page.getByRole('button', { name: 'Kopieren' }).click();
  await sheet.getByLabel('Auf welchen Tag?').fill('2027-01-16');
  await sheet.getByRole('button', { name: 'Kopieren' }).click();
  await expect(page.getByRole('heading', { name: '11. bis 17. Januar' })).toBeVisible();
  await expect(dayOf(page, 'Samstag, 16. Januar')).toContainText('Kurze Berge');
  await page.getByRole('button', { name: 'Vorherige Woche' }).click();
  await page.getByRole('button', { name: 'Woche kopieren' }).click();
  await sheet.getByLabel('Wohin?').selectOption('11. bis 17. Januar');
  await sheet.getByRole('button', { name: 'Kopieren' }).click();
  await expect(page.getByText('3 Trainings in die Woche vom 11. bis 17. Januar kopiert.')).toBeVisible();
  await expect(workouts(page)).toHaveCount(4);

  // The month shows both weeks.
  await page.getByRole('radio', { name: 'Monat' }).check();
  await expect(page.getByRole('heading', { name: 'Januar 2027' })).toBeVisible();
  await expect(page.getByText(/^7 Trainings, /)).toBeVisible();
  // The calendar opens again where it was.
  await page.reload();
  await expect(page.getByRole('heading', { name: 'Januar 2027' })).toBeVisible();
  const { workouts: plan } = await call(page, 'GET', '/api/training?from=2027-01-04&to=2027-01-17');
  expect(plan.map(({ day, name, route }: { day: string; name: string; route: object | null }) => [day, name, !!route])).toEqual([
    ['2027-01-05', '3 × 12 Minuten zügig', false], ['2027-01-07', 'Kurze Berge', true], ['2027-01-10', 'Brockenrunde', true],
    ['2027-01-12', '3 × 12 Minuten zügig', false], ['2027-01-14', 'Kurze Berge', true], ['2027-01-16', 'Kurze Berge', true], ['2027-01-17', 'Brockenrunde', true],
  ]);
});

test('templates: made, kept from a workout, planned, changed, deleted', async ({ service, mara }) => {
  const { page } = mara, sheet = page.getByRole('dialog');
  await openTraining(mara, service);
  await page.getByRole('radio', { name: 'Vorlagen' }).check();
  await expect(page.getByText('Noch keine eigene Vorlage')).toBeVisible();
  await page.getByRole('button', { name: 'Neue Vorlage' }).click();
  await page.getByLabel('Name').fill('Feierabend');
  await page.getByRole('button', { name: 'Vorlage sichern' }).click();
  await page.getByRole('link', { name: /Feierabend/ }).click();
  await page.getByRole('button', { name: 'Einplanen' }).click();
  await sheet.getByLabel('An welchem Tag?').fill('2027-01-06');
  await sheet.getByRole('button', { name: 'Einplanen' }).click();
  await dayOf(page, 'Mittwoch, 6. Januar').getByRole('link').click();

  await page.getByRole('button', { name: 'Bearbeiten' }).click();
  await page.getByLabel('Name').fill('Feierabend lang');
  await page.getByLabel('Min').fill('90');
  await page.getByRole('button', { name: 'Änderungen sichern' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Feierabend lang' })).toBeVisible();
  await page.getByRole('button', { name: 'Als Vorlage sichern' }).click();
  await expect(page.getByRole('button', { name: 'Vorlage gesichert' })).toBeVisible();

  await page.getByRole('button', { name: 'Training löschen' }).click();
  await sheet.getByRole('button', { name: 'Endgültig löschen' }).click();
  await expect(news(page)).toContainText('„Feierabend lang“ ist gelöscht.');
  await expect(workouts(page)).toHaveCount(0);

  // Both templates are still there, also when something is added to a day.
  await add(page, 'Freitag, 8. Januar');
  await sheet.getByRole('list', { name: 'Deine Vorlagen' }).getByRole('button', { name: /Feierabend lang/ }).click();
  await expect(dayOf(page, 'Freitag, 8. Januar')).toContainText('1 Std 30 Min');
  await page.getByRole('radio', { name: 'Vorlagen' }).check();
  await expect(page.getByRole('list', { name: 'Deine Vorlagen' }).getByRole('listitem')).toHaveCount(2);
  await page.getByRole('link', { name: /Feierabend lang/ }).click();
  await page.getByRole('button', { name: 'Vorlage löschen' }).click();
  await expect(sheet).toContainText('Schon geplante Trainings bleiben');
  await sheet.getByRole('button', { name: 'Endgültig löschen' }).click();
  await expect(page.getByRole('list', { name: 'Deine Vorlagen' }).getByRole('listitem')).toHaveCount(1);
});

test('an assistant reads and changes the plan, and the calendar shows it', async ({ service, mara }) => {
  const { page } = mara, claude = await assistant(service, 'Claude');
  await page.goto(claude.page);
  await page.getByRole('radio', { name: /Ansehen und ändern/ }).check();
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByRole('heading', { name: 'Zurück bei der KI' })).toBeVisible();
  await claude.fetchKeys();
  claude.close();
  await page.goto(service.url);
  await onMap(page);
  const { id: route } = await saveRoute(page, 'Brockenrunde');
  const own = await call(page, 'POST', '/api/training/workouts', { day: '2027-01-05', name: 'Lockere Runde', notes: '', steps: [{ name: '', seconds: 3600, zone: 2 }] });

  const ask = async (tool: string, args: object) => {
    const { isError, content } = await claude.use(tool, args);
    expect(isError, content[0].text).toBe(false);
    return JSON.parse(content[0].text);
  };
  const { workouts: read } = await ask('training_read', { from: '2027-01-04', to: '2027-01-10' });
  expect(read.map(({ id, name }: { id: number; name: string }) => [id, name])).toEqual([[own.id, 'Lockere Runde']]);
  await openTraining(mara, service);
  await expect(dayOf(page, 'Dienstag, 5. Januar')).toContainText('Lockere Runde');
  // Opened in the form before the assistant changes the same workout.
  await dayOf(page, 'Dienstag, 5. Januar').getByRole('link').click();
  await page.getByRole('button', { name: 'Bearbeiten' }).click();
  await page.getByLabel('Name').fill('Meine Runde');

  await ask('workout_change', { id: own.id, version: read[0].version, name: 'Runde der KI', day: '2027-01-06' });
  await ask('workout_create', { day: '2027-01-08', name: 'Hügel', steps: [{ times: 4, steps: [{ seconds: 240, zone: 5 }, { seconds: 180, zone: 1 }] }], route_id: route });
  await page.getByRole('button', { name: 'Änderungen sichern' }).click();
  await expect(page.getByRole('alert')).toContainText('Woanders geändert');
  await page.getByRole('button', { name: 'Die andere Fassung nehmen' }).click();
  await expect(page.getByLabel('Name')).toHaveValue('Runde der KI');

  await openTraining(mara, service);
  await expect(dayOf(page, 'Mittwoch, 6. Januar')).toContainText('Runde der KI');
  await expect(dayOf(page, 'Freitag, 8. Januar')).toContainText('28 Min');
  await dayOf(page, 'Freitag, 8. Januar').getByRole('link').click();
  await expect(page.getByRole('region', { name: 'Route' })).toContainText('Brockenrunde');
});

test('with a mouse a workout is dragged to another day; without one the page does the same', async ({ service, mara, isMobile }) => {
  test.skip(isMobile, 'dragging is for a mouse');
  const { page } = mara;
  await call(page, 'POST', '/api/training/workouts', { day: '2027-01-05', name: 'Lockere Runde', notes: '', steps: [{ name: '', seconds: 3600, zone: 2 }] });
  await openTraining(mara, service);
  for (const view of ['Woche', 'Monat']) {
    await page.getByRole('radio', { name: view }).check();
    await page.getByRole('link', { name: /Lockere Runde/ }).dragTo(dayOf(page, 'Samstag, 9. Januar'));
    await expect(dayOf(page, 'Samstag, 9. Januar')).toContainText('Lockere Runde');
    await page.getByRole('button', { name: 'Rückgängig' }).click();
    await expect(dayOf(page, 'Dienstag, 5. Januar')).toContainText('Lockere Runde');
  }
});

test('what is written in the form is still there after loading the page again, until somebody signs out', async ({ service, mara }) => {
  const { page } = mara;
  await openTraining(mara, service);
  await page.goto(`${service.url}/training/edit#day=2027-01-05`);
  await page.getByLabel('Name').fill('Halb fertig');
  await page.getByLabel('Tag').fill('2027-01-08');
  await page.getByRole('button', { name: 'Wiederholung', exact: true }).click();
  await page.reload();
  await expect(page.getByText('Dein Entwurf ist noch da')).toBeVisible();
  await expect(page.getByLabel('Name')).toHaveValue('Halb fertig');
  await expect(page.getByLabel('Tag')).toHaveValue('2027-01-08');
  // The steps can be worked on as before.
  await page.getByRole('button', { name: 'Schritt', exact: true }).click();
  await page.getByRole('button', { name: 'Schritt 1 entfernen' }).click();
  await expect(page.getByRole('group', { name: 'Wiederholung 1', exact: true })).toBeVisible();
  await expect(page.getByRole('group', { name: 'Schritt 2', exact: true })).toBeVisible();
  await page.goto(`${service.url}/account`);
  await page.getByRole('button', { name: 'Abmelden', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Anmelden' })).toBeVisible();
  expect(await page.evaluate(() => JSON.stringify([{ ...localStorage }, { ...sessionStorage }]))).not.toContain('Halb fertig');
});

test('an answer that gets lost: trying again makes the workout once', async ({ service, mara }) => {
  const { page } = mara, sheet = page.getByRole('dialog');
  /** The service does what it is asked, but the next answer never arrives. */
  const loseAnswer = (path: string) => page.route(path, async (route) => { await route.fetch(); await route.abort(); }, { times: 1 });
  const unsure = page.getByText('Vielleicht hat es trotzdem geklappt');
  await openTraining(mara, service);
  await add(page, 'Dienstag, 5. Januar');
  await loseAnswer('**/api/training/workouts');
  await sheet.getByRole('button', { name: /Lange ruhig/ }).click();
  await expect(unsure).toBeVisible();
  await sheet.getByRole('button', { name: /Lange ruhig/ }).click();
  await expect(sheet).toBeHidden();
  await expect(workouts(page)).toHaveCount(1);

  // Written by hand, and changed before trying again: once, as it was last.
  await page.goto(`${service.url}/training/edit#day=2027-01-06`);
  await page.getByLabel('Name').fill('Kurze Berge');
  await loseAnswer('**/api/training/workouts');
  await page.getByRole('button', { name: 'Einplanen' }).click();
  await expect(unsure).toBeVisible();
  await page.getByLabel('Name').fill('Lange Berge');
  await page.getByRole('button', { name: 'Einplanen' }).click();
  await expect(dayOf(page, 'Mittwoch, 6. Januar')).toContainText('Lange Berge');
  await expect(workouts(page)).toHaveCount(2);

  // Changing: the same form saved again is no conflict with itself.
  await dayOf(page, 'Mittwoch, 6. Januar').getByRole('link').click();
  await page.getByRole('button', { name: 'Bearbeiten' }).click();
  await page.getByLabel('Name').fill('Berge');
  await loseAnswer('**/api/training/workouts/*');
  await page.getByRole('button', { name: 'Änderungen sichern' }).click();
  await expect(unsure).toBeVisible();
  await page.getByRole('button', { name: 'Änderungen sichern' }).click();
  await expect(page.getByRole('heading', { level: 1, name: 'Berge' })).toBeVisible();

  await page.goto(`${service.url}/training`);
  await page.getByRole('button', { name: 'Woche kopieren' }).click();
  await loseAnswer('**/api/training/weeks/copy');
  await sheet.getByRole('button', { name: 'Kopieren' }).click();
  await expect(unsure).toBeVisible();
  await sheet.getByRole('button', { name: 'Kopieren' }).click();
  await expect(page.getByRole('heading', { name: '11. bis 17. Januar' })).toBeVisible();
  await expect(workouts(page)).toHaveCount(2);
  // Afterwards the same once more is meant that way.
  await page.getByRole('button', { name: 'Vorherige Woche' }).click();
  await page.getByRole('button', { name: 'Woche kopieren' }).click();
  await sheet.getByRole('button', { name: 'Kopieren' }).click();
  await expect(workouts(page)).toHaveCount(4);
});
