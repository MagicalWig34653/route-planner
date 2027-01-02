// Feedback: an admin connects Todolino, somebody writes, sees what goes along, and it becomes a card there.
import type { Page, Route } from '@playwright/test';
import { look } from './look';
import { openMap } from './planning';
import { expect, invite, onMap, openAccount, test } from './service';
import { openTodolino } from './todolino';

test('feedback becomes a card with what was shown before sending', async ({ service, person, mara }) => {
  test.setTimeout(420_000); // pictures of many states, each waiting for its map
  const todolino = await openTodolino();
  const { page } = mara;
  const button = page.getByRole('button', { name: 'Rückmeldung geben' });
  await expect(button).toBeHidden();

  await openAccount(page);
  await page.getByRole('link', { name: /Server verwalten/ }).click();
  await page.getByRole('link', { name: /Rückmeldungen/ }).click();
  await expect(page.getByText('Noch nicht verbunden')).toBeVisible();
  await look(mara, '60-feedback-server-empty');
  await page.getByLabel('Adresse deines Todolino').fill('nirgends');
  await page.getByRole('button', { name: 'Mit Todolino verbinden' }).click();
  await expect(page.getByText('Trage die Adresse')).toBeVisible();
  await look(mara, '61-feedback-server-wrong-address');
  await page.getByLabel('Adresse deines Todolino').fill(todolino.url);
  await page.getByRole('button', { name: 'Mit Todolino verbinden' }).click();
  await page.getByRole('button', { name: 'Erlauben' }).click();
  await expect(page.getByText('Rückmeldungen sind eingeschaltet')).toBeVisible();
  await look(mara, '62-feedback-server-connected');

  const guest = await person(), tom = guest.page;
  await invite(mara, guest, 'Tom', 'tom@example.org');
  await openMap(tom, service.url);
  await onMap(tom);
  // On the map only the new button is checked: easy to hit and on the screen, on phone and computer.
  const size = tom.viewportSize()!;
  for (const [width, height] of [[320, 640], [390, 844], [1280, 800]]) {
    await tom.setViewportSize({ width, height });
    // The layout changes between phone and computer; the button is drawn anew, so it is asked until it stands.
    await expect.poll(async () => {
      const box = await tom.getByRole('button', { name: 'Rückmeldung geben' }).boundingBox();
      return !!box && Math.min(box.width, box.height) >= 44 && box.x >= 0 && box.x + box.width <= width && box.y + box.height <= height;
    }).toBe(true);
    if (!process.env.SHOTS || test.info().project.name !== 'desktop' || width === 320) continue;
    for (const colorScheme of ['light', 'dark'] as const) {
      await tom.emulateMedia({ colorScheme });
      await tom.waitForTimeout(600); // the map takes its new colours
      await tom.screenshot({ path: `${process.env.SHOTS}/63-feedback-map-${width}-${colorScheme}.png` });
    }
  }
  await tom.setViewportSize(size);
  await tom.emulateMedia({ colorScheme: 'light' });
  await picture(tom, '63-feedback-button');
  await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
  const sheet = tom.getByRole('dialog', { name: 'Rückmeldung' });
  // For review: the panel opened anew in this size and colour, so that what it lists fits the picture.
  const reopened = async (name: string, then = async () => {}) => {
    if (!process.env.SHOTS) return;
    for (const colorScheme of ['dark', 'light'] as const) {
      await tom.keyboard.press('Escape');
      await expect(sheet).toBeHidden();
      await tom.setViewportSize(size);
      await tom.evaluate(() => (document.documentElement.style.fontSize = ''));
      await tom.emulateMedia({ colorScheme });
      await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
      await expect(sheet.getByText('Das wird mitgeschickt')).toBeVisible();
      await then();
      await tom.waitForTimeout(600);
      await tom.screenshot({ path: `${process.env.SHOTS}/${name}-${test.info().project.name}-${colorScheme}.png` });
    }
  };
  await expect(sheet.getByText('Das wird mitgeschickt')).toBeVisible();
  await reopened('64-feedback-empty');
  await look(guest, '64-feedback-empty');
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByText('Schreib kurz')).toBeVisible();
  await sheet.getByLabel('Was möchtest du sagen?').fill('Auf der Karte fehlen mir Wasserstellen.\nAm liebsten mit Öffnungszeiten.');
  await expect(sheet.getByText('Schreib kurz')).toBeHidden();
  await reopened('65-feedback-written');
  await look(guest, '65-feedback-written');

  const listed = await sheet.locator('dl > div').evaluateAll((rows) => rows.map((row) => `- ${row.querySelector('dt')!.textContent}: ${row.querySelector('dd')!.textContent}`));
  expect(listed.map((line) => line.split(':')[0])).toEqual(['- Von', '- Seite', '- Version', '- Gerät', '- Bildschirm']);
  await tom.setViewportSize({ width: size.height, height: size.width }); // turned before sending
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByText('Angekommen. Danke!')).toBeVisible();
  await look(guest, '66-feedback-sent');
  expect(todolino.cards).toEqual([{
    projectID: '11111111-1111-4111-8111-111111111111',
    title: 'Rückmeldung: Auf der Karte fehlen mir Wasserstellen.',
    description: `> Auf der Karte fehlen mir Wasserstellen.\n> Am liebsten mit Öffnungszeiten.\n\n${listed.join('\n')}`,
  }]);
  await sheet.getByRole('button', { name: 'Fertig' }).click();
  await tom.setViewportSize(size);

  // Without the details about the device, from a page; only what is then listed goes along.
  await tom.getByRole('button', { name: 'Deine Routen' }).click();
  await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
  await sheet.getByRole('switch', { name: 'Angaben zum Gerät mitschicken' }).click();
  await expect(sheet.locator('dl > div')).toHaveCount(3);
  await sheet.getByLabel('Was möchtest du sagen?').fill('Die Liste ist schön übersichtlich.');
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByText('Angekommen. Danke!')).toBeVisible();
  expect(todolino.cards[1].description).toMatch(/^> Die Liste ist schön übersichtlich\.\n\n- Von: Tom\n- Seite: Routen\n- Version: [\d.]+$/);

  if (process.env.SHOTS) {
    // The cards in the size of the device they were sent from, cut to what is written.
    const board = await guest.context.newPage(), project = test.info().project.name;
    await board.setViewportSize({ width: project === 'phone' ? 390 : 640, height: 844 });
    for (const colorScheme of ['light', 'dark'] as const) {
      await board.emulateMedia({ colorScheme });
      await board.goto(`${todolino.url}/board`);
      await board.screenshot({ path: `${process.env.SHOTS}/67-feedback-card-${project}-${colorScheme}.png` });
    }
    await board.close();
  }

  // No clear answer from over there: the card may have arrived, and it is said so.
  todolino.fail(true);
  await sheet.getByRole('button', { name: 'Fertig' }).click();
  await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
  await sheet.getByLabel('Was möchtest du sagen?').fill('Noch eine Idee.');
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByRole('alert')).toContainText('Vielleicht ist deine Rückmeldung trotzdem angekommen');
  await reopened('68-feedback-unclear', async () => {
    await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
    await expect(sheet.getByRole('alert')).toBeVisible();
  });
  todolino.fail(false);

  // Ended over there: the text stays, and the admin sees what to do.
  todolino.revoke();
  await tom.reload();
  await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
  await sheet.getByLabel('Was möchtest du sagen?').fill('Noch eine Idee.');
  // The key is still fresh here, so Todolino itself turns the card down.
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByRole('alert')).toContainText('Dein Text bleibt hier stehen');
  await expect(sheet.getByLabel('Was möchtest du sagen?')).toHaveValue('Noch eine Idee.');
  await look(guest, '68-feedback-unreachable');
  await page.goto(`${service.url}/server/feedback`);
  await expect(page.getByText('Todolino nimmt nichts mehr an')).toBeVisible();
  await look(mara, '69-feedback-server-broken');
  await page.getByRole('button', { name: 'Verbindung trennen' }).click();
  await look(mara, '70-feedback-server-disconnect');
  todolino.close();
});

test('nothing typed is lost, and trouble is said where it matters', async ({ service, person, mara }) => {
  test.slow();
  const todolino = await openTodolino();
  const { page } = mara;
  await page.goto(`${service.url}/server/feedback`);
  await page.getByLabel('Adresse deines Todolino').fill(todolino.url);
  await page.getByRole('button', { name: 'Mit Todolino verbinden' }).click();
  await page.getByRole('button', { name: 'Erlauben' }).click();
  await expect(page.getByText('Rückmeldungen sind eingeschaltet')).toBeVisible();

  const guest = await person(), tom = guest.page;
  await invite(mara, guest, 'Tom', 'tom@example.org');
  await openMap(tom, service.url);
  await onMap(tom);
  const button = tom.getByRole('button', { name: 'Rückmeldung geben' });
  const sheet = tom.getByRole('dialog', { name: 'Rückmeldung' });
  const field = sheet.getByLabel('Was möchtest du sagen?');

  // A phone held sideways, with a ride kept on it: every button stays on the screen.
  const size = tom.viewportSize()!;
  await tom.evaluate(() => new Promise<void>((done) => {
    const opening = indexedDB.open('route-planner-offline', 1);
    opening.onsuccess = () => {
      const write = opening.result.transaction('items', 'readwrite');
      write.objectStore('items').put({ key: 'ride:kept', data: {}, tiles: [] });
      write.oncomplete = () => done();
    };
  }));
  await tom.setViewportSize({ width: 844, height: 390 });
  await openMap(tom, service.url);
  await expect(tom.getByRole('button', { name: 'Deine Ausfahrten' })).toBeVisible();
  await expect(button).toBeVisible();
  for (const name of ['Deine Ausfahrten', 'Deine Routen', 'Rückmeldung geben']) {
    const box = (await tom.getByRole('button', { name }).boundingBox())!;
    expect(box.y + box.height, name).toBeLessThanOrEqual(390);
  }
  await picture(tom, '71-feedback-map-sideways');
  await tom.setViewportSize(size);

  // The sign-in ends while somebody writes: the text is kept, also over a reload, and it is said what to do.
  await button.click();
  await field.fill('Ein langer Gedanke, der nicht verloren gehen darf.');
  const cookies = await guest.context.cookies();
  await guest.context.clearCookies();
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByText('Du bist nicht mehr angemeldet')).toBeVisible();
  await expect(sheet.getByRole('button', { name: 'Anmelden' })).toBeVisible();
  await picture(tom, '72-feedback-signed-out');
  await guest.context.addCookies(cookies);
  await tom.evaluate(() => localStorage.setItem('signed-in', 'yes')); // signed in again
  await tom.reload();
  await onMap(tom);
  await button.click();
  await expect(field).toHaveValue('Ein langer Gedanke, der nicht verloren gehen darf.');

  // While it loads, while it is sent, and with a very long text.
  await sheet.getByRole('button', { name: 'Schließen' }).click();
  const slow = async (route: Route) => { await new Promise((later) => setTimeout(later, process.env.SHOTS ? 4000 : 300)); await route.continue(); };
  await tom.route('**/api/feedback**', slow);
  await button.click();
  await picture(tom, '73-feedback-loading');
  await expect(field).toBeVisible();
  await field.fill(`${'Donaudampfschifffahrtsgesellschaftsradweg'.repeat(4)} ${'Und noch ein Satz dazu. '.repeat(40)}`);
  await picture(tom, '74-feedback-long');
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByRole('button', { name: 'Rückmeldung senden' })).toBeDisabled();
  await picture(tom, '75-feedback-sending');
  await expect(sheet.getByText('Angekommen. Danke!')).toBeVisible();
  await tom.unroute('**/api/feedback**', slow);
  await sheet.getByRole('button', { name: 'Fertig' }).click();

  // What one person typed is gone after signing out.
  await button.click();
  await field.fill('Nur für mich.');
  await sheet.getByRole('button', { name: 'Schließen' }).click();
  await openAccount(tom);
  await tom.getByRole('button', { name: 'Abmelden' }).click();
  await expect(tom.getByRole('button', { name: 'Anmelden' })).toBeVisible();
  expect(await tom.evaluate(() => sessionStorage.getItem('feedback-draft'))).toBeNull();

  // Todolino does not answer: the admin reads that, not that all is well.
  todolino.fail(true);
  await page.reload();
  await expect(page.getByText('Todolino antwortet gerade nicht')).toBeVisible();
  await expect(page.getByText('Rückmeldungen sind eingeschaltet')).toBeHidden();
  await picture(page, '76-feedback-server-unreachable');
  todolino.fail(false);
  await page.getByRole('button', { name: 'Erneut prüfen' }).click();
  await expect(page.getByText('Rückmeldungen sind eingeschaltet')).toBeVisible();

  // Ended over there: seen on the first page of the administration.
  todolino.revoke();
  await page.goto(`${service.url}/server`);
  await expect(page.getByRole('alert')).toContainText('Niemand kann gerade Rückmeldung senden');
  await picture(page, '77-feedback-overview-broken');
  todolino.close();
});

/** For review: the screen as it is, light and dark, in the size of this device. The panel is not opened anew. */
async function picture(page: Page, name: string) {
  if (!process.env.SHOTS) return;
  for (const colorScheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme });
    await page.waitForTimeout(1500); // the map takes its new colours
    await page.screenshot({ path: `${process.env.SHOTS}/${name}-${test.info().project.name}-${colorScheme}.png` });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}
