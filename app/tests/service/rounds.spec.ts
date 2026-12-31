// "Runde finden": a wish becomes a round that can be ridden, and one tap takes it over.
import { expect, onMap, test } from './service';
import { openMap } from './planning';
import type { Page } from '@playwright/test';

/** Pictures for review, light and dark, when SHOTS names a folder. */
async function shot(page: Page, name: string) {
  if (!process.env.SHOTS) return;
  for (const colorScheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme });
    await page.waitForTimeout(700); // colours pass from element to element, the map follows
    await page.screenshot({ path: `${process.env.SHOTS}/${name}-${test.info().project.name}-${colorScheme}.png`, animations: 'disabled' });
  }
  await page.emulateMedia({ colorScheme: 'light' });
}

const km = (text: string) => Number(/([\d,]+) km/.exec(text)![1].replace(',', '.'));
const sheet = (page: Page) => page.getByRole('dialog', { name: 'Runde finden' });
const proposals = (page: Page) => page.getByRole('region', { name: 'Vorschläge' });
/** The round shown on the map, with its figures. */
const chosen = (page: Page) => proposals(page).getByRole('group', { name: 'Gewählte Runde' });
const arrived = (page: Page) => expect(chosen(page)).toBeVisible({ timeout: 60_000 });

async function wishFor(page: Page, words: string) {
  await page.getByRole('button', { name: 'Runde finden' }).click();
  // Without this the start is the middle of the map, which has moved along with the last proposals.
  await sheet(page).getByRole('button', { name: 'Mein Standort' }).click();
  await expect(sheet(page)).toContainText('Dein Standort');
  await sheet(page).getByLabel('Dein Wunsch').fill(words);
  await sheet(page).getByRole('button', { name: 'Vorschlagen' }).click();
}

test('"2 Stunden mit Kaffee" becomes a round that is taken over into the planning', async ({ service, mara }) => {
  test.setTimeout(150_000);
  const { page } = mara;
  await openMap(page, service.url);
  await onMap(page);
  await page.getByRole('button', { name: 'Runde finden' }).click();
  await sheet(page).getByLabel('Dein Wunsch').fill('2 Stunden mit Kaffee');
  await shot(page, '1-wunsch');
  await sheet(page).getByRole('button', { name: 'Vorschlagen' }).click();
  await arrived(page);
  const round = chosen(page);
  await expect(round).toContainText('bergauf');
  await expect(round).toContainText(/etwa (1 Std [45]\d|2 Std \d{1,2}) Min/);
  await expect(round).toContainText('Café');
  await expect(round).toContainText(/Öffnungszeit unbekannt|Geöffnet laut OpenStreetMap/);
  const proposed = km(await round.innerText());
  await shot(page, '2-vorschlag');
  await proposals(page).getByRole('button', { name: 'Verwerfen' }).click({ trial: true }); // nothing lies over it
  await proposals(page).getByRole('button', { name: 'Übernehmen' }).click();

  await expect(proposals(page)).toBeHidden();
  const route = page.getByRole('group', { name: 'Deine Strecke' });
  await expect(route).toContainText('bergauf');
  expect(km(await route.innerText())).toBe(proposed);
  expect(await page.locator('.route-point').count()).toBeGreaterThanOrEqual(3);
  await expect(page.getByRole('switch', { name: 'Zurück zum Start' })).toBeChecked();
  await shot(page, '3-uebernommen');
  // No map button lies over the card of the message.
  const note = (await page.getByText('Übernommen. Du kannst').locator('xpath=..').boundingBox())!;
  const routes = (await page.getByRole('button', { name: 'Deine Routen' }).boundingBox())!;
  expect(routes.x >= note.x + note.width || routes.x + routes.width <= note.x || routes.y >= note.y + note.height || routes.y + routes.height <= note.y).toBe(true);
  // It is the planning, not a picture of it: it stays, and one step back removes it.
  await page.reload();
  await onMap(page);
  await expect(route).toContainText('bergauf');
  expect(km(await route.innerText())).toBe(proposed);
});

test('without the AI: more distance, a stop put in, and the monthly limit of wishes', async ({ service, mara }) => {
  test.setTimeout(240_000);
  const { page } = mara;
  // Where this person is: the same start on every screen size, in a village east of Wernigerode.
  await page.context().grantPermissions(['geolocation']);
  await page.context().setGeolocation({ latitude: 51.8343, longitude: 10.8654 });
  await openMap(page, service.url);
  await onMap(page);
  await page.getByRole('button', { name: 'Runde finden' }).click();
  await sheet(page).getByRole('button', { name: 'Mein Standort' }).click();
  await expect(sheet(page)).toContainText('Dein Standort');
  await sheet(page).getByRole('radio', { name: '1 h', exact: true }).check({ force: true });
  await sheet(page).getByRole('button', { name: 'Runde finden' }).click();
  await arrived(page);
  const short = km(await chosen(page).innerText());
  await expect(chosen(page)).not.toContainText('Café');

  await proposals(page).getByRole('button', { name: 'Mehr Kilometer' }).click();
  await expect.poll(async () => km(await chosen(page).innerText()), { timeout: 60_000 }).toBeGreaterThan(short * 1.1);

  await proposals(page).getByRole('button', { name: 'Stopp einbauen' }).click();
  await shot(page, '4-stopp-waehlen');
  await proposals(page).getByRole('button', { name: 'Eis', exact: true }).click();
  await expect(chosen(page)).toContainText('Eis', { timeout: 60_000 });
  await shot(page, '5-mit-eis');
  await proposals(page).getByRole('button', { name: 'Verwerfen' }).click();
  await expect(proposals(page)).toBeHidden();
  await expect(page.locator('.route-point')).toHaveCount(0);

  await service.db.query("REPLACE INTO server_settings (name, value) VALUES ('ai_wishes_per_month', '1')");
  await wishFor(page, '1 Stunde');
  await arrived(page);
  await proposals(page).getByRole('button', { name: 'Verwerfen' }).click();
  await wishFor(page, '1 Stunde');
  await expect(sheet(page).getByRole('alert')).toContainText('aufgebraucht');
  await shot(page, '6-grenze');
});

test('without an account the sheet says why it needs one', async ({ service, person }) => {
  const { page } = await person();
  await openMap(page, service.url);
  await page.getByRole('button', { name: 'Runde finden' }).click();
  await expect(sheet(page)).toContainText('Dafür brauchst du ein Konto');
  await expect(sheet(page).getByRole('button', { name: 'Anmelden' })).toBeVisible();
  await shot(page, '7-ohne-konto');
});

test('admins see what wishes cost and set the limit', async ({ service, mara }) => {
  const { page } = mara;
  await service.db.query(`INSERT INTO ai_wishes (user_id, asked_at, through_assistant, model, input_tokens, output_tokens, cost_micro_usd)
    SELECT id, UTC_TIMESTAMP(), 0, 'claude-opus-5-6', 600, 100, 4400 FROM users LIMIT 1`);
  await page.goto(`${service.url}/server`);
  await page.getByRole('link', { name: /KI-Wünsche/ }).click();
  const limit = page.getByRole('textbox', { name: 'Wünsche je Konto und Monat' });
  await expect(limit).toHaveValue('30');
  const month = page.getByRole('row').nth(1);
  await expect(month).toContainText('0,0044 $'); // one wish: the sum and the cost per wish
  await shot(page, '8-verwaltung');
  await limit.fill('5000');
  await page.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('alert')).toContainText('Höchstens 1000');
  await limit.fill('5');
  await page.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByText('Gesichert')).toBeVisible();
  await page.reload();
  await expect(limit).toHaveValue('5');
});
