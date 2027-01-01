// What people read about deleting, assistants, guests, feedback and downloading says what the program really does.
// SHOTS=folder saves a picture of every place, light and dark, with the sentence marked.
import { createHash, randomBytes } from 'node:crypto';
import type { Locator, Page } from '@playwright/test';
import { openMap, plan, RAILWAY, REDDEBER, SILSTEDT } from './planning';
import { expect, invite, onMap, openAccount, type Service, test } from './service';
import { openTodolino } from './todolino';

/** Marks what changed and takes a picture in both colour schemes. */
async function picture(page: Page, name: string, ...changed: Locator[]) {
  if (!process.env.SHOTS) return;
  for (const part of changed) await part.evaluate((element: HTMLElement) => { element.style.outline = '3px solid #d6007f'; element.style.outlineOffset = '3px'; });
  for (const colorScheme of ['light', 'dark'] as const) {
    await page.emulateMedia({ colorScheme });
    await changed.at(-1)!.scrollIntoViewIfNeeded();
    await changed[0].scrollIntoViewIfNeeded();
    await page.waitForTimeout(600); // colours pass from element to element, sheets slide in
    await page.screenshot({ path: `${process.env.SHOTS}/${name}-${test.info().project.name}-${colorScheme}.png`, animations: 'disabled', timeout: 60_000 });
  }
  await page.emulateMedia({ colorScheme: 'light' });
  for (const part of changed) await part.evaluate((element: HTMLElement) => (element.style.outline = ''));
}

/** Where an assistant sends the browser to ask to be let in. */
async function asking(service: Service) {
  const redirect_uri = 'http://127.0.0.1:9/callback';
  const { client_id } = await (await fetch(`${service.url}/oauth/register`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ client_name: 'Claude', redirect_uris: [redirect_uri] }) })).json();
  const code_challenge = createHash('sha256').update(randomBytes(32).toString('base64url')).digest('base64url');
  return `${service.url}/oauth/authorize?${new URLSearchParams({ response_type: 'code', client_id, redirect_uri, state: 'abc', code_challenge, code_challenge_method: 'S256', resource: `${service.url}/mcp` })}`;
}

test('account, assistants and deleting', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara, guest = await person();
  await invite(mara, guest, 'Tom', 'tom@example.org');
  const tom = guest.page;

  await openAccount(tom);
  const along = tom.getByText('Alle eigenen Routen als GPX-Dateien in ihren Ordnern, dazu dein Training, Name, E-Mail und Anmeldedatum.');
  await expect(along).toBeVisible();
  const download = tom.getByRole('button', { name: 'Routen und Training herunterladen' });
  await expect(download).toBeVisible();
  await picture(tom, '01-account-download', along, download);
  const countries = tom.getByRole('region', { name: 'Angemeldete Geräte' }).getByRole('link', { name: 'IP Geolocation by DB-IP' });
  await expect(countries).toHaveAttribute('href', 'https://db-ip.com');
  await picture(tom, '00-account-source', countries);

  await tom.getByRole('button', { name: 'Konto löschen' }).click();
  const remove = tom.getByRole('dialog').getByText('Dein Konto, deine gesicherten Routen, deine Ausfahrten und dein Training werden sofort gelöscht.');
  await expect(remove).toHaveText('Dein Konto, deine gesicherten Routen, deine Ausfahrten und dein Training werden sofort gelöscht. Das lässt sich nicht rückgängig machen. Links für den Radcomputer gelten noch bis zu 30 Tage. Rückmeldungen und Sicherungen des Servers bleiben, bis der Betreiber sie löscht.');
  await picture(tom, '02-account-delete', remove);

  await page.goto(await asking(service));
  const read = page.getByText('Routen, Ordner, Training und Ausfahrten nachschlagen, auch Namen und Treffpunkte der Mitfahrenden');
  const admin = page.getByText('Dazu Zahlen ansehen und Leute einladen. Die KI sieht auch Namen und E-Mail-Adressen aller Konten. Passwörter und Passkeys bekommt sie nie zu sehen.');
  const warning = page.getByText('Was sie nachschlägt, geht an ihren Anbieter: auch dein Training, wo deine Routen beginnen und enden und wer bei deinen Ausfahrten wo dazukommt.');
  for (const text of [read, admin, warning]) await expect(text).toBeVisible();
  await picture(page, '03-connect-assistant', read, admin, warning);

  await page.goto(`${service.url}/server/accounts`);
  await page.getByRole('region', { name: 'Alle Konten' }).getByRole('button', { name: /Tom/ }).click();
  const sheet = page.getByRole('dialog', { name: 'Tom' });
  await sheet.getByRole('button', { name: 'Konto löschen' }).click();
  const other = sheet.getByText('Das Konto von Tom');
  await expect(other).toHaveText('Das Konto von Tom, die gesicherten Routen, die Ausfahrten und das Training werden sofort gelöscht. Das lässt sich nicht rückgängig machen. Links für den Radcomputer gelten noch bis zu 30 Tage. Rückmeldungen und Sicherungen des Servers bleiben, bis du sie löschst.');
  await picture(page, '04-admin-delete', other);
});

test('downloading a route and joining a ride', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara;
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER, SILSTEDT);
  await page.getByRole('button', { name: 'Herunterladen' }).click();
  const untouched = page.getByRole('dialog').getByText('Eine geöffnete Datei, die du nicht geändert hast, geht unverändert mit, auch mit Zeiten und Trainingsdaten.');
  await expect(untouched).toBeVisible();
  await picture(page, '05-download-sheet', untouched);
  await page.keyboard.press('Escape');

  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
  await page.getByRole('button', { name: 'Einladen', exact: true }).click();
  await page.getByRole('button', { name: 'Zur Ausfahrt einladen' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Ausfahrt anlegen' }).click();
  await expect(page.getByRole('list', { name: 'Wer mitfährt' })).toBeVisible();
  const link = await page.getByLabel('Link').inputValue();

  const { page: kim } = await person();
  await kim.goto(link);
  const title = kim.getByText('Die anderen sehen deinen Start nicht');
  const where = kim.getByText('Der genaue Punkt bleibt auf deinem Gerät. Wer den Server betreibt, könnte aus den geladenen Kartenstücken ungefähr ableiten, wo du startest.');
  const who = kim.getByText('Alle mit diesem Link sehen deinen Namen, deinen Treffpunkt und deine Uhrzeit.');
  await expect(title).toBeVisible();
  await expect(where).toBeVisible();
  await expect(who).toBeVisible();
  await kim.getByLabel('Dein Name').fill('Kim');
  await picture(kim, '06-guest-before-joining', title, where, who);
  await kim.getByRole('searchbox').fill('Silstedt');
  await kim.getByRole('region', { name: 'Suchergebnisse' }).getByRole('button').first().click();
  await kim.getByRole('button', { name: 'Treffpunkt finden' }).click();
  await kim.getByRole('button', { name: 'Ich fahre mit' }).click();
  const own = kim.getByText('Dein genauer Start bleibt auf diesem Gerät.');
  await expect(own).toBeVisible();
  await picture(kim, '07-guest-joined', own);

  await page.getByRole('button', { name: 'Neuen Link erzeugen' }).click();
  await expect(page.getByText('Der alte Link gilt nicht mehr.')).toBeVisible();
  await kim.reload();
  const gone = kim.getByRole('alert');
  await expect(gone).toContainText('Diese Einladung gilt nicht mehr. Frag nach einem neuen Link. Hast du schon zugesagt und willst nicht mehr dabei sein? Dann bitte die Person, die eingeladen hat, dich zu entfernen.');
  await picture(kim, '08-guest-old-link', gone);
});

test('feedback says where it goes and how long it stays', async ({ service, person, mara }) => {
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
  await tom.getByRole('button', { name: 'Rückmeldung geben' }).click();
  const kept = tom.getByRole('dialog', { name: 'Rückmeldung' }).getByText('Deine Rückmeldung wird als Karte im Aufgabenprogramm des Betreibers gespeichert.');
  await expect(kept).toHaveText('Deine Rückmeldung wird als Karte im Aufgabenprogramm des Betreibers gespeichert. Dort können auch KI-Programme sie lesen. Sie bleibt dort, auch wenn du dein Konto löschst, bis der Betreiber sie entfernt.');
  await tom.getByLabel('Was möchtest du sagen?').fill('Auf der Karte fehlen mir Wasserstellen.');
  await picture(tom, '09-feedback', kept);
  todolino.close();
});
