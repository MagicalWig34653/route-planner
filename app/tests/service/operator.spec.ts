// Who runs the server: an admin fills it in, and a guest finds it from wherever they are, without losing what they typed.
import type { Page } from '@playwright/test';
import { look } from './look';
import { openMap } from './planning';
import { call, expect, invite, openAccount, test } from './service';

const LINK = 'Betreiber und Datenschutz', ABOUT = 'Über diese App';

/** For review: what this phone or computer shows at the moment, light and dark. */
async function pictures(page: Page, name: string) {
  if (!process.env.SHOTS) return;
  for (const colorScheme of ['dark', 'light'] as const) {
    await page.emulateMedia({ colorScheme });
    await page.waitForTimeout(600); // the map takes its new colours
    await page.screenshot({ path: `${process.env.SHOTS}/${name}-${test.info().project.name}-${colorScheme}.png`, animations: 'disabled' });
  }
}

test('a guest reads from the sign-in who runs the server', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara;
  // Nothing filled in: the page says so, and the admin is told.
  const guest = await person(), tom = guest.page;
  await tom.goto(`${service.url}/operator`);
  await expect(tom.getByText('Name, Anschrift, E-Mail-Adresse: noch nicht angegeben')).toBeVisible();
  await expect(tom.getByRole('button', { name: 'Angaben ausfüllen' })).toBeHidden();
  await look(guest, '70-operator-empty');

  // While it loads and without a connection there is something to see and to do.
  let go = () => {};
  const held = new Promise<void>((done) => (go = done));
  await tom.route('**/api/operator', async (route) => { await held; await route.abort(); });
  await tom.reload();
  await expect(tom.getByText('Wird geladen').last()).toBeAttached();
  await tom.waitForTimeout(400); // the outline only shows when it takes a moment
  await look(guest, '78-operator-loading');
  go();
  await expect(tom.getByRole('button', { name: 'Erneut versuchen' })).toBeVisible();
  await look(guest, '79-operator-no-connection');
  await tom.unroute('**/api/operator');

  await page.goto(`${service.url}/server`); // without the map underneath, which makes pictures slow
  await expect(page.getByText('Angaben über dich und die Daten fehlen')).toBeVisible();
  await look(mara, '71-server-gaps');
  await page.getByRole('link', { name: /Betreiber und Datenschutz.*vollständig/ }).click();
  await expect(page.getByText('6 Angaben fehlen noch')).toBeVisible();
  await look(mara, '72-operator-form-empty');
  await page.getByLabel('Name', { exact: true }).fill('Mara Muster');
  await page.getByLabel('Anschrift').fill('Hauptstraße 1, 38855 Wernigerode');
  await page.getByLabel('E-Mail').fill('mara');
  await page.getByLabel('Anbieter des Servers').fill('Beispiel Hosting, Deutschland');
  await page.getByRole('radio', { name: /Führt eines/ }).check();
  await page.getByLabel('Frist für das Protokoll in Tagen').fill('7');
  await page.getByLabel('Frist für Sicherungen in Tagen').fill('30');
  await page.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByText('keine vollständige E-Mail-Adresse')).toBeVisible();
  await look(mara, '73-operator-form-wrong');
  await page.getByLabel('E-Mail').fill('mara@example.org');
  await page.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByText('Alles ausgefüllt')).toBeVisible();
  await look(mara, '74-operator-form-done');

  // The way of the guest: from the sign-in to the page and back, with what was typed still there.
  await tom.goto(`${service.url}/login`);
  await tom.getByRole('button', { name: 'Kein Zugriff auf deinen Passkey?' }).click();
  await tom.getByLabel('E-Mail').fill('tom@example.org');
  await look(guest, '75-login-links');
  await tom.getByRole('link', { name: LINK }).click();
  await expect(tom.getByText('Hauptstraße 1, 38855 Wernigerode')).toBeVisible();
  await expect(tom.getByText('Die Einträge werden nach 7 Tagen gelöscht.')).toBeVisible();
  await expect(tom.getByText('noch nicht angegeben')).toHaveCount(0);
  await expect(tom.getByRole('heading', { level: 1, name: LINK })).toBeFocused();
  await look(guest, '76-operator');
  await tom.getByRole('link', { name: ABOUT }).last().click(); // the first belongs to the page underneath
  await expect(tom.getByRole('link', { name: 'Quellcode ansehen' })).toHaveAttribute('href', 'https://github.com/MagicalWig34653/route-planner');
  await look(guest, '77-about');
  await tom.getByRole('button', { name: 'Anmelden', exact: true }).last().click();
  await expect(tom.getByLabel('E-Mail')).toHaveValue('tom@example.org');
  await expect(tom).toHaveTitle(/^Mit Ersatzcode anmelden/);
  await tom.getByRole('link', { name: LINK }).click();
  await expect(tom.getByText('Mara Muster')).toBeVisible();
  await tom.goBack();
  await expect(tom.getByLabel('E-Mail')).toHaveValue('tom@example.org');
});

test('both pages are found from the map, a new account, a ride and the account', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara, guest = await person(), tom = guest.page;
  await call(page, 'PUT', '/api/admin/operator', { name: 'Mara Muster', address: 'Hauptstraße 1, 38855 Wernigerode', email: 'mara@example.org', source_url: 'https://code.example.org/planer' });
  const there = async (back: string) => {
    await tom.getByRole('link', { name: ABOUT }).last().click();
    await expect(tom.getByRole('link', { name: 'Quellcode ansehen' })).toHaveAttribute('href', 'https://code.example.org/planer');
    await tom.getByRole('button', { name: back, exact: true }).last().click();
    await tom.getByRole('link', { name: LINK }).last().click();
    await expect(tom.getByText('Hauptstraße 1, 38855 Wernigerode')).toBeVisible();
    await tom.getByRole('button', { name: back, exact: true }).last().click();
    await expect(tom.getByRole('heading', { level: 1, name: LINK })).toHaveCount(0);
  };

  await openMap(tom, service.url);
  const more = tom.getByRole('button', { name: 'Mehr anzeigen' });
  if (await more.isVisible()) await more.click();
  await pictures(tom, '80-map-links');
  await there('Karte');

  const { link } = await call(page, 'POST', '/api/admin/invitations', {});
  await tom.goto(link);
  await tom.getByLabel('Name').fill('Tom');
  await pictures(tom, '81-join-links');
  await there('Konto anlegen');
  await expect(tom.getByLabel('Name')).toHaveValue('Tom');

  await invite(mara, guest, 'Tom', 'tom@example.org');
  await openAccount(tom);
  await expect(tom.getByRole('link', { name: 'IP Geolocation by DB-IP' })).toBeVisible();
  await there('Konto');
  await tom.getByRole('link', { name: LINK }).scrollIntoViewIfNeeded();
  await pictures(tom, '82-account-links');
});
