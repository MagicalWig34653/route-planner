// Feedback: an admin connects Todolino, somebody writes, sees what goes along, and it becomes a card there.
import { look } from './look';
import { openMap } from './planning';
import { expect, invite, onMap, openAccount, test } from './service';
import { openTodolino } from './todolino';

test('feedback becomes a card with what was shown before sending', async ({ service, person, mara }) => {
  test.slow();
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
    // The layout changes between phone and computer; the button is drawn anew.
    await expect(tom.getByRole('button', { name: 'Rückmeldung geben' })).toBeVisible();
    const box = (await tom.getByRole('button', { name: 'Rückmeldung geben' }).boundingBox())!;
    expect(Math.min(box.width, box.height)).toBeGreaterThanOrEqual(44);
    expect(box.x >= 0 && box.x + box.width <= width && box.y + box.height <= height).toBe(true);
    if (!process.env.SHOTS || test.info().project.name !== 'desktop' || width === 320) continue;
    for (const colorScheme of ['light', 'dark'] as const) {
      await tom.emulateMedia({ colorScheme });
      await tom.waitForTimeout(600); // the map takes its new colours
      await tom.screenshot({ path: `${process.env.SHOTS}/63-feedback-map-${width}-${colorScheme}.png` });
    }
  }
  await tom.setViewportSize(size);
  await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
  const sheet = tom.getByRole('dialog', { name: 'Rückmeldung' });
  await expect(sheet.getByText('Das wird mitgeschickt')).toBeVisible();
  await look(guest, '64-feedback-empty');
  await sheet.getByRole('button', { name: 'Rückmeldung senden' }).click();
  await expect(sheet.getByText('Schreib kurz')).toBeVisible();
  await sheet.getByLabel('Was möchtest du sagen?').fill('Auf der Karte fehlen mir Wasserstellen.\nAm liebsten mit Öffnungszeiten.');
  await expect(sheet.getByText('Schreib kurz')).toBeHidden();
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
  expect(todolino.cards[1].description).toMatch(/^> Die Liste ist schön übersichtlich\.\n\n- Von: Tom\n- Seite: Deine Routen\n- Version: [\d.]+$/);

  if (process.env.SHOTS && test.info().project.name === 'desktop') {
    const board = await guest.context.newPage();
    for (const [width, height] of [[390, 844], [1280, 800]]) {
      for (const colorScheme of ['light', 'dark'] as const) {
        await board.emulateMedia({ colorScheme });
        await board.setViewportSize({ width, height });
        await board.goto(`${todolino.url}/board`);
        await board.screenshot({ path: `${process.env.SHOTS}/67-feedback-card-${width}-${colorScheme}.png` });
      }
    }
    await board.close();
  }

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
