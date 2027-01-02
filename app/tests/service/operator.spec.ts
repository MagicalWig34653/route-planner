// Who runs the server: an admin fills it in, and a guest finds it from wherever they are, without losing what they typed.
import type { Page } from '@playwright/test';
import { look } from './look';
import { openMap } from './planning';
import { S3 } from './s3';
import { call, expect, invite, openAccount, test, useMailbox } from './service';

const LINK = 'Betreiber und Datenschutz', ABOUT = 'Über diese App';

/** For review: what this phone or computer shows at the moment, light and dark. */
async function pictures(page: Page, name: string) {
  if (!process.env.SHOTS) return;
  // A machine without a graphics card can take long to hand out a picture of the map.
  const timeout = 60_000;
  for (const colorScheme of ['dark', 'light'] as const) {
    await page.emulateMedia({ colorScheme });
    // The map takes its new colours piece by piece: done when nothing has changed for a while.
    let before = '', same = 0;
    for (let i = 0; i < 20 && same < 3; i++) {
      await page.waitForTimeout(1000);
      const now = (await page.screenshot({ animations: 'disabled', timeout })).toString('base64');
      same = now === before ? same + 1 : 0;
      before = now;
    }
    await page.screenshot({ path: `${process.env.SHOTS}/${name}-${test.info().project.name}-${colorScheme}.png`, animations: 'disabled', timeout });
  }
}

test('a guest reads from the sign-in who runs the server', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara;
  // Nothing filled in: the page says so, and the admin is told.
  const guest = await person(), tom = guest.page;
  await tom.goto(`${service.url}/operator`);
  await expect(tom.getByText('Name, Anschrift, E-Mail-Adresse: noch nicht angegeben. Vielleicht weiß es')).toBeVisible();
  await expect(tom.getByText('Wer den Server betreibt, ist für deine Daten')).toBeVisible();
  await expect(tom.getByText('Adresse oben')).toHaveCount(0);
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
  await page.getByRole('link', { name: /Angaben zum Betreiber.*vollständig/ }).click();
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
  const [licenses] = await Promise.all([tom.waitForEvent('popup'), tom.getByRole('link', { name: 'Lizenztexte aller eingebauten Programme' }).click()]);
  await expect(licenses.getByRole('heading', { name: 'Lizenzen', exact: true })).toBeVisible();
  await expect(licenses.locator('li', { hasText: /^maplibre-gl / })).toBeVisible();
  await licenses.close();
  await tom.getByRole('button', { name: 'Anmelden', exact: true }).last().click();
  await expect(tom.getByLabel('E-Mail')).toHaveValue('tom@example.org');
  await expect(tom).toHaveTitle(/^Mit Ersatzcode anmelden/);
  await tom.getByRole('link', { name: LINK }).click();
  await expect(tom.getByText('Mara Muster')).toBeVisible();
  await tom.goBack();
  await expect(tom.getByLabel('E-Mail')).toHaveValue('tom@example.org');
});

test('with mails, S3, feedback and an assistant the page says who gets what', async ({ service, mara, person, mailbox, bucket }) => {
  test.slow();
  const { page } = mara;
  await useMailbox(mara, mailbox.port);
  await call(page, 'PUT', '/api/admin/storage/s3', { ...S3, bucket });
  await service.db.query('INSERT INTO server_settings (name, value) VALUES (?, ?)', ['todolino', JSON.stringify({ address: 'https://todo.example.org', project: { id: 'p', name: 'Routenplaner' } })]);
  await page.goto(`${service.url}/server/operator`);
  await expect(page.getByText('10 Angaben fehlen noch')).toBeVisible();
  for (const [label, text] of [
    ['Name', 'Radfreunde Musterstadt e. V., vertreten durch Mara Muster'], ['Anschrift', 'Hauptstraße 1, 38855 Wernigerode'], ['E-Mail', 'mara@example.org'],
    ['Anbieter des Servers', 'Beispiel Hosting, Deutschland'], ['Anbieter für Mails', 'Mailhaus Beispiel, Deutschland'], ['Anbieter des S3-Speichers', 'Speicher Beispiel, Finnland'],
    ['Anbieter außerhalb der EU', 'KI Beispiel, USA. Grundlage: Angemessenheitsbeschluss der EU-Kommission'], ['Frist für Sicherungen in Tagen', '30'],
    ['Betreiber von Todolino', 'Mara Muster, Deutschland'], ['KI-Programme in Todolino', 'KI Beispiel, USA'], ['Frist für Rückmeldungen', 'Bis sie erledigt sind, höchstens ein Jahr'],
    ['KI-Programme der Verwaltung', 'KI Beispiel, USA'],
  ]) await page.getByLabel(label, { exact: true }).fill(text);
  await page.getByRole('radio', { name: /Führt keines/ }).check();
  await page.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByText('Alles ausgefüllt')).toBeVisible();
  await look(mara, '84-operator-form-all');

  const guest = await person(), tom = guest.page;
  await tom.goto(`${service.url}/operator`);
  for (const text of ['Mailhaus Beispiel, Deutschland', 'Speicher Beispiel, Finnland', 'Betrieben von: Mara Muster, Deutschland. Dort können auch KI-Programme', 'Die Verwaltung benutzt: KI Beispiel, USA.', 'höchstens ein Jahr, auch nach dem Löschen des Kontos', 'führt kein Zugriffsprotokoll']) await expect(tom.getByText(text)).toBeVisible();
  await expect(tom.getByText('noch nicht angegeben')).toHaveCount(0);
  await look(guest, '85-operator-all');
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
