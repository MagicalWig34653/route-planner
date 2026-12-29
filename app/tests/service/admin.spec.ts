// What admins do: people, mails, storage, moving to another address.
import { randomBytes, createHash } from 'node:crypto';
import { call, expect, invite, joinWithPasskey, onMap, test, useMailbox } from './service';
import { S3 } from './s3';

test('invites with a link, looks after accounts', async ({ mara, person, service }) => {
  test.slow();
  const { page } = mara;
  await page.goto(`${service.url}/server`);
  await expect(page.getByText('1 Konto')).toBeVisible();
  await page.getByRole('link', { name: /Konten/ }).click();
  await expect(page.getByRole('radio', { name: /Offen für alle/ })).toBeDisabled();
  await page.getByRole('button', { name: 'Jemanden einladen' }).click();
  await page.getByRole('button', { name: 'Link erstellen' }).click();
  const link = await page.getByRole('dialog').getByLabel('Link').inputValue();
  await page.getByRole('dialog').getByRole('button', { name: 'Schließen' }).click();
  await expect(page.getByRole('region', { name: 'Offene Einladungen' }).getByRole('listitem')).toHaveCount(1);
  const tom = await person();
  await joinWithPasskey(tom.page, link, 'Tom', 'tom@example.org');
  await tom.page.getByRole('button', { name: 'Ich habe sie gesichert' }).click();
  await onMap(tom.page);

  await page.reload();
  await expect(page.getByRole('region', { name: 'Offene Einladungen' })).toContainText('Keine offenen Einladungen');
  const people = page.getByRole('region', { name: 'Alle Konten' });
  const open = () => people.getByRole('button', { name: /Tom/ }).click();
  const sheet = page.getByRole('dialog', { name: 'Tom' });
  await open();
  await sheet.getByRole('button', { name: 'Zum Admin machen' }).click();
  await expect(people.getByRole('listitem').filter({ hasText: 'Tom' })).toContainText('Admin');
  await open();
  await sheet.getByRole('button', { name: 'Adminrechte entziehen' }).click();
  await expect(people.getByRole('listitem').filter({ hasText: 'Tom' })).not.toContainText('Admin');
  await open();
  await sheet.getByRole('button', { name: 'Sperren' }).click();
  await expect(people.getByRole('listitem').filter({ hasText: 'Tom' })).toContainText('Gesperrt');
  await tom.page.reload();
  await expect(tom.page.getByRole('button', { name: 'Anmelden', exact: true })).toBeVisible();
  await open();
  await sheet.getByRole('button', { name: 'Entsperren' }).click();
  await expect(people.getByRole('listitem').filter({ hasText: 'Tom' })).not.toContainText('Gesperrt');
  await open();
  await sheet.getByRole('button', { name: 'Neuen Zugang geben' }).click();
  const again = await person();
  await again.page.goto(await sheet.getByLabel('Link').inputValue());
  await expect(again.page.getByText('Tom', { exact: false }).first()).toBeVisible();
  await sheet.getByRole('button', { name: 'Schließen' }).click();
  await open();
  await sheet.getByRole('button', { name: 'Konto löschen' }).click();
  await sheet.getByRole('button', { name: 'Endgültig löschen' }).click();
  await expect(people.getByRole('listitem')).toHaveCount(1);
});

test('the panel of an account closes when the list is up to date, and a late event does not close it', async ({ mara, person, service }) => {
  const { page } = mara, tom = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await page.goto(`${service.url}/server/accounts`);
  const people = page.getByRole('region', { name: 'Alle Konten' }), sheet = page.getByRole('dialog', { name: 'Tom' });
  await people.getByRole('button', { name: /Tom/ }).click();
  // What the browser says about the last time it was closed can arrive after it was opened again.
  await page.locator('dialog[open]').dispatchEvent('close');
  await expect(sheet).toBeVisible();
  await page.route('**/api/admin/users', async (route) => {
    await new Promise((done) => setTimeout(done, 700));
    await route.continue();
  });
  await sheet.getByRole('button', { name: 'Sperren' }).click();
  await expect(sheet).toBeHidden();
  expect(await people.getByRole('listitem').filter({ hasText: 'Tom' }).textContent()).toContain('Gesperrt');
  // The last admin stays.
  await people.getByRole('button', { name: /Mara/ }).click();
  await page.getByRole('dialog', { name: 'Mara' }).getByRole('button', { name: 'Adminrechte entziehen' }).click();
  await expect(page.getByRole('dialog', { name: 'Mara' }).getByRole('alert')).toBeVisible();
});

test('enters a mail server and tries it', async ({ mara, service, mailbox }) => {
  const { page } = mara;
  await page.goto(`${service.url}/server/mail`);
  await page.getByRole('textbox', { name: 'Mailserver' }).fill('127.0.0.1');
  await page.getByRole('textbox', { name: 'Port' }).fill('1');
  await page.getByLabel('Absender').fill('planer@example.org');
  await page.getByRole('radio', { name: /Ohne/ }).check();
  await page.getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByText('Gesichert')).toBeVisible();
  await page.getByRole('button', { name: 'Testmail schicken' }).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await page.getByRole('textbox', { name: 'Port' }).fill(String(mailbox.port));
  await page.getByRole('button', { name: 'Sichern' }).click();
  await page.getByRole('button', { name: 'Testmail schicken' }).click();
  await expect(page.getByText('Testmail ist unterwegs an mara@example.org')).toBeVisible();
  await mailbox.wait('mara@example.org', 'Testmail');
  await page.getByRole('button', { name: 'Mailserver entfernen' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Mailserver entfernen' }).click();
  await expect(page.getByRole('textbox', { name: 'Mailserver' })).toHaveValue('');
});

test('maps come from S3, pictures move there and back', async ({ mara, service, bucket, person }) => {
  test.slow();
  const { page } = mara;
  for (let i = 0; i < 30; i++) {
    const content = randomBytes(2000);
    await service.db.query("INSERT INTO pictures (user_id, content_type, size, sha256, store, content, created_at) SELECT id, 'image/webp', ?, ?, 'database', ?, UTC_TIMESTAMP() FROM users LIMIT 1",
      [content.length, createHash('sha256').update(content).digest('hex'), content]);
  }
  await page.goto(`${service.url}/server/storage`);
  await page.getByLabel('Adresse').fill(S3.endpoint);
  await page.getByLabel('Name des Speichers').fill(bucket);
  await page.getByLabel('Zugangskennung').fill(S3.access_key);
  await page.getByLabel('Geheimer Schlüssel').fill('falsch');
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await page.getByLabel('Geheimer Schlüssel').fill(S3.secret_key);
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByText(`Verbunden mit ${bucket}`)).toBeVisible();

  const maps = page.getByRole('region', { name: 'Karten' });
  await maps.getByRole('button', { name: 'In den S3-Speicher kopieren' }).click();
  await expect(maps).toContainText('Alles kopiert');
  await maps.getByRole('radio', { name: /S3-Speicher/ }).check();
  await expect(maps.getByRole('radio', { name: /S3-Speicher/ })).toBeChecked();
  // The overview says how much is stored, and where.
  await page.goto(`${service.url}/server`);
  await expect(page.getByRole('region', { name: 'Belegter Speicher' }).getByRole('row').nth(1)).toHaveText(/\d (MB|GB).*\d (MB|GB)/);
  await page.getByRole('link', { name: /Speicher Karten [\d,]+ [MG]B, Datenbank/ }).click();
  const visitor = await person();
  await visitor.page.goto(service.url);
  await expect(visitor.page.locator('[data-map=ready]')).toBeAttached({ timeout: 30_000 });

  const pictures = page.getByRole('region', { name: 'Bilder' });
  await expect(pictures).toContainText('30 Bilder');
  await pictures.getByRole('radio', { name: /S3-Speicher/ }).check();
  await pictures.getByRole('button', { name: 'Umschalten und umziehen' }).click();
  await expect(pictures).toContainText('Alle 30 Bilder liegen im S3-Speicher');
  await pictures.getByRole('radio', { name: /Datenbank/ }).check();
  await pictures.getByRole('button', { name: 'Umschalten und umziehen' }).click();
  await expect(pictures).toContainText('Alle 30 Bilder liegen in der Datenbank');
});

test('moves to another address: everybody is led over, then the old one goes', async ({ mara, person, service, mailbox }) => {
  test.slow();
  const { page } = mara, address = `http://new.localhost:${service.port}`;
  const tom = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await useMailbox(mara, mailbox.port);
  await page.goto(`${service.url}/server/address`);
  await page.getByLabel('Neue Adresse').fill('https://nicht-da.example.org');
  await page.getByRole('button', { name: 'Umzug beginnen' }).click();
  await expect(page.getByLabel('Neue Adresse')).toHaveAccessibleDescription(/führt noch nicht/);
  await page.getByLabel('Neue Adresse').fill(address);
  await page.getByRole('button', { name: 'Umzug beginnen' }).click();
  await expect(page.getByText('0 von 2 Konten')).toBeVisible();

  // One thing to do, and nothing that says it is already over.
  await expect(page.locator('button.main')).toHaveText(['Zur neuen Adresse']);
  await expect(page.getByText('Wir sind umgezogen')).toHaveCount(0);
  await page.getByRole('button', { name: 'Zur neuen Adresse' }).click();
  await page.getByRole('button', { name: 'Neuen Passkey anlegen' }).click();
  await onMap(page);
  await page.goto(`${address}/server/address`);
  await expect(page.getByText('1 von 2 Konten')).toBeVisible();
  await expect(page.locator('button.main')).toHaveText(['Per Mail erinnern']);
  await page.getByRole('button', { name: 'Per Mail erinnern' }).click();
  await mailbox.wait('tom@example.org', 'umgezogen');

  // Whoever is signed in at the old address is led over.
  await tom.page.reload();
  await tom.page.getByRole('button', { name: 'Zur neuen Adresse' }).click();
  await expect(tom.page.getByRole('heading', { name: 'Wir sind umgezogen' })).toBeVisible();
  expect(tom.page.url()).toContain(address);
  await tom.page.getByRole('button', { name: 'Neuen Passkey anlegen' }).click();
  await onMap(tom.page);

  await page.getByRole('button', { name: 'Erneut prüfen' }).click();
  await expect(page.getByText('2 von 2 Konten')).toBeVisible();
  await page.getByRole('button', { name: 'Alte Adresse abschalten' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Alte Adresse abschalten' }).click();
  await expect(page.getByLabel('Neue Adresse')).toBeVisible();
  expect((await fetch(`${service.url}/api/server`)).status).toBe(421);
  // The new passkey opens the account at the new address.
  await call(page, 'POST', '/api/logout', {});
  await page.goto(`${address}/login`);
  await page.getByRole('button', { name: 'Mit Passkey anmelden' }).click();
  await onMap(page);
});

test.describe('a fresh server without map data', () => {
  test.use({ mapData: false });

  test('the admin gets from the map to the storage, takes the maps from S3 and arrives on the map', async ({ mara, service, bucket }) => {
    test.slow();
    const { page } = mara;
    await page.getByRole('button', { name: 'Speicher öffnen' }).click();
    await expect(page.getByRole('heading', { level: 1, name: 'Speicher' })).toBeVisible();
    await page.getByLabel('Adresse').fill(S3.endpoint);
    await page.getByLabel('Name des Speichers').fill(bucket);
    await page.getByLabel('Region').fill(S3.region);
    await page.getByLabel('Zugangskennung').fill(S3.access_key);
    await page.getByLabel('Geheimer Schlüssel').fill(S3.secret_key);
    await page.getByRole('button', { name: 'Verbinden' }).click();
    await expect(page.getByText(`Verbunden mit ${bucket}`)).toBeVisible();
    service.pushData();
    await page.getByRole('radio', { name: /Aus dem S3-Speicher/ }).check();
    await expect(page.getByText(/^Stand der Daten:/)).toBeVisible();
    await page.getByRole('button', { name: 'Server verwalten' }).click();
    await page.getByRole('button', { name: 'Konto' }).click();
    await page.getByRole('button', { name: 'Karte' }).click();
    await onMap(page);
  });
});
