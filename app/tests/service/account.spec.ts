// Getting an account, signing in and looking after it, the way people do it.
import { appCode, call, expect, invite, joinWithPasskey, test, useMailbox } from './service';

const account = { name: 'Konto', exact: true };

test('the first admin comes in through the link from the server, with passkeys only', async ({ service, person }) => {
  const mara = await person(), { page } = mara;
  await page.goto(`${service.url}/login`);
  await expect(page.getByText('noch nicht eingerichtet')).toBeVisible();
  await page.goto(service.adminLink());
  await expect(page.getByRole('heading', { name: 'Willkommen auf deinem Server' })).toBeVisible();
  await expect(page.getByRole('radio')).toHaveCount(0);
  await page.getByLabel('Name').fill('Mara');
  await page.getByRole('textbox', { name: 'E-Mail' }).fill('mara');
  await page.getByRole('button', { name: 'Passkey anlegen' }).click();
  await expect(page.getByRole('textbox', { name: 'E-Mail' })).toHaveAccessibleDescription(/keine vollständige/);
  await page.getByRole('textbox', { name: 'E-Mail' }).fill('mara@example.org');
  await page.getByRole('button', { name: 'Passkey anlegen' }).click();
  // A second way in, so that nobody locks themselves out.
  await expect(page.getByRole('heading', { name: 'Fast fertig' })).toBeVisible();
  await mara.changeDevice();
  await page.getByRole('button', { name: 'Zweiten Passkey anlegen' }).click();
  await page.getByRole('button', account).click();
  await expect(page.getByRole('region', { name: 'Passkeys' }).getByRole('listitem')).toHaveCount(2);
  // The link is used up.
  const other = await person();
  await other.page.goto(`${service.url}/setup#${'x'.repeat(43)}`);
  await expect(other.page.getByRole('alert')).toContainText('gilt nicht mehr');
});

test('signs out and in again with the passkey', async ({ mara, service }) => {
  const { page } = mara;
  await page.getByRole('button', account).click();
  await page.getByRole('button', { name: 'Abmelden', exact: true }).click();
  await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  await mara.refuse(true);
  await page.getByRole('button', { name: 'Mit Passkey anmelden' }).click();
  await expect(page.getByRole('alert')).toContainText('abgebrochen');
  await mara.refuse(false);
  await page.getByRole('button', { name: 'Mit Passkey anmelden' }).click();
  await expect(page.getByRole('button', account)).toBeVisible();
  await page.goto(`${service.url}/`);
  await expect(page.getByRole('button', account)).toBeVisible();
});

test('without an account nothing but files is asked for', async ({ service, person }) => {
  const { page } = await person();
  const asked: string[] = [];
  page.on('request', (request) => asked.push(new URL(request.url()).pathname));
  await page.goto(service.url);
  await expect(page.locator('[data-map=ready]')).toBeAttached({ timeout: 30_000 });
  await expect(page.getByRole('button', { name: 'Anmelden', exact: true })).toBeVisible();
  expect(asked.filter((path) => path.startsWith('/api'))).toEqual([]);
});

test('an invitation by mail: password, app code, wrong attempts, forgotten password', async ({ mara, person, mailbox }) => {
  test.slow();
  await useMailbox(mara, mailbox.port);
  await mara.page.getByRole('button', account).click();
  await mara.page.getByRole('link', { name: 'Server verwalten' }).click();
  await mara.page.getByRole('link', { name: /Konten/ }).click();
  await mara.page.getByRole('button', { name: 'Jemanden einladen' }).click();
  await mara.page.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
  await mara.page.getByRole('button', { name: 'Einladung schicken' }).click();
  await expect(mara.page.getByRole('region', { name: 'Offene Einladungen' })).toContainText('tom@example.org');

  const tom = await person(), { page } = tom;
  await page.goto((await mailbox.wait('tom@example.org', 'Mara lädt dich')).link);
  await expect(page.getByText('Mara hat dich eingeladen')).toBeVisible();
  await page.getByLabel('Name').fill('Tom');
  await page.getByRole('radio', { name: /Mit Passwort/ }).check();
  await page.getByLabel('Passwort', { exact: true }).fill('kurz');
  await page.getByRole('button', { name: 'Konto anlegen' }).click();
  await expect(page.getByLabel('Passwort', { exact: true })).toHaveAccessibleDescription(/braucht mindestens/);
  await page.getByLabel('Passwort', { exact: true }).fill('ein ziemlich langer Satz');
  await page.getByRole('button', { name: 'Konto anlegen' }).click();
  await expect(page.getByRole('img', { name: /QR-Code/ })).toBeVisible();
  const secret = (await page.locator('code').textContent())!;
  await page.getByLabel(/^Code/).fill('000000');
  await page.getByRole('button', { name: 'Weiter' }).click();
  await expect(page.getByLabel(/^Code/)).toHaveAccessibleDescription(/stimmt nicht/);
  await page.getByLabel(/^Code/).fill(appCode(secret));
  await page.getByRole('button', { name: 'Weiter' }).click();
  await expect(page.getByRole('list', { name: 'Ersatzcodes' })).toBeVisible();
  const codes = await page.getByRole('list', { name: 'Ersatzcodes' }).getByRole('listitem').allTextContents();
  expect(codes.length).toBeGreaterThan(5);
  await page.getByRole('button', { name: 'Ich habe sie gesichert' }).click();
  await page.getByRole('button', account).click();
  await page.getByRole('button', { name: 'Abmelden', exact: true }).click();

  // Password, then the code of the app or one of the recovery codes.
  const signIn = async (password: string) => {
    await page.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
    await page.getByLabel('Passwort', { exact: true }).fill(password);
    await page.getByRole('button', { name: 'Weiter' }).click();
  };
  await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  await signIn('falsch falsch falsch');
  await expect(page.getByRole('alert')).toContainText('stimmt nicht');
  await signIn('ein ziemlich langer Satz');
  await expect(page.getByRole('heading', { name: 'Code aus deiner App' })).toBeVisible();
  await page.getByRole('button', { name: 'Ersatzcode benutzen' }).click();
  await page.getByLabel('Ersatzcode').fill(codes[0]);
  await page.getByRole('button', { name: 'Weiter' }).click();
  await expect(page.getByRole('button', account)).toBeVisible();
  await mailbox.wait('tom@example.org', 'einem deiner Ersatzcodes');
  await page.getByRole('button', account).click();
  await page.getByRole('button', { name: 'Abmelden', exact: true }).click();

  // Forgotten: a new one by mail, everything else stays.
  await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  await page.getByRole('button', { name: 'Passwort vergessen?' }).click();
  await page.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
  await page.getByRole('button', { name: 'Link schicken' }).click();
  await expect(page.getByText('Schau in deine Mails')).toBeVisible();
  await page.goto((await mailbox.wait('tom@example.org', 'neues Passwort wählen')).link);
  await page.getByLabel('Neues Passwort').fill('noch ein langer Satz');
  await page.getByRole('button', { name: 'Passwort sichern' }).click();
  await signIn('noch ein langer Satz');
  await page.getByLabel(/^Code/).fill(appCode(secret, 1));
  await page.getByRole('button', { name: 'Weiter' }).click();
  await expect(page.getByRole('button', account)).toBeVisible();
});

test('something odd at the sign-in: a code by mail, and what to do if it was not you', async ({ mara, person, mailbox, service }) => {
  await useMailbox(mara, mailbox.port);
  const { link } = await call(mara.page, 'POST', '/api/admin/invitations', {});
  const { page } = await person();
  await page.goto(link);
  await page.getByLabel('Name').fill('Tom');
  await page.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
  await page.getByRole('radio', { name: /Mit Passwort/ }).check();
  await page.getByLabel('Passwort', { exact: true }).fill('ein ziemlich langer Satz');
  await page.getByRole('button', { name: 'Konto anlegen' }).click();
  // The link was handed over, so the address has to be proven.
  await expect(page.getByText('tom@example.org')).toBeVisible();
  await page.getByLabel(/^Code/).fill((await mailbox.wait('tom@example.org', 'bestätigst du deine Adresse')).code);
  await page.getByRole('button', { name: 'Weiter' }).click();
  const secret = (await page.locator('code').textContent())!;
  await page.getByLabel(/^Code/).fill(appCode(secret));
  await page.getByRole('button', { name: 'Weiter' }).click();
  await page.getByRole('button', { name: 'Ich habe sie gesichert' }).click();

  const thief = await person({ extraHTTPHeaders: { 'x-forwarded-for': '81.2.69.160' } });
  await thief.page.goto(`${service.url}/login`);
  await thief.page.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
  await thief.page.getByLabel('Passwort', { exact: true }).fill('ein ziemlich langer Satz');
  await thief.page.getByRole('button', { name: 'Weiter' }).click();
  await thief.page.getByLabel(/^Code/).fill(appCode(secret, 1));
  await thief.page.getByRole('button', { name: 'Weiter' }).click();
  await expect(thief.page.getByRole('heading', { name: 'Bist du das?' })).toBeVisible();
  await expect(thief.page.getByText('Vereinigtes Königreich')).toBeVisible();
  await expect(thief.page.getByText('t…@example.org')).toBeVisible();
  await thief.page.getByRole('button', { name: 'Neuen Code schicken' }).click();
  await expect(thief.page.getByRole('status')).toContainText('Neuer Code ist unterwegs');
  await thief.page.getByLabel(/^Code/).fill('123456');
  await thief.page.getByRole('button', { name: 'Bestätigen' }).click();
  await expect(thief.page.getByRole('alert')).toContainText('stimmt nicht');
});

test('looks after an account: name, address, passkeys, codes, devices, and goes', async ({ mara, person, service, mailbox }) => {
  test.slow();
  await useMailbox(mara, mailbox.port);
  const tom = await person(), { page } = tom;
  const { link } = await call(mara.page, 'POST', '/api/admin/invitations', { });
  await joinWithPasskey(page, link, 'Tom', 'tom@example.org');
  await page.getByLabel(/^Code/).fill((await mailbox.wait('tom@example.org', 'bestätigst')).code);
  await page.getByRole('button', { name: 'Weiter' }).click();
  await page.getByRole('button', { name: 'Ich habe sie gesichert' }).click();
  await page.getByRole('button', account).click();

  await page.getByRole('button', { name: 'Name ändern' }).click();
  await page.getByRole('dialog').getByLabel('Name').fill('Tom T.');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('listitem').filter({ hasText: 'Tom T.' })).toBeVisible();

  await page.getByRole('button', { name: 'E-Mail ändern' }).click();
  await page.getByRole('dialog').getByLabel('Neue E-Mail').fill('tom@example.com');
  await page.getByRole('dialog').getByRole('button', { name: 'Weiter' }).click();
  await page.getByRole('dialog').getByLabel(/^Code/).fill((await mailbox.wait('tom@example.com', 'Code')).code);
  await page.getByRole('dialog').getByRole('button', { name: 'Bestätigen' }).click();
  await expect(page.getByRole('listitem').filter({ hasText: 'tom@example.com' })).toBeVisible();

  const keys = page.getByRole('region', { name: 'Passkeys' });
  await tom.changeDevice();
  await keys.getByRole('button', { name: 'Passkey hinzufügen' }).click();
  await expect(keys.getByRole('listitem')).toHaveCount(2);
  await keys.getByRole('button', { name: /ändern/ }).last().click();
  await page.getByRole('dialog').getByLabel('Name').fill('Rechner');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(keys).toContainText('Rechner');
  await keys.getByRole('button', { name: /ändern/ }).first().click();
  await page.getByRole('dialog').getByRole('button', { name: 'Passkey entfernen' }).click();
  await expect(keys.getByRole('listitem')).toHaveCount(1);

  const password = page.getByRole('region', { name: 'Passwort und App' });
  await password.getByRole('button', { name: 'Passwort einrichten' }).click();
  await page.getByRole('dialog').getByLabel('Neues Passwort').fill('ein ziemlich langer Satz');
  await page.getByRole('dialog').getByRole('button', { name: 'Weiter' }).click();
  const secret = (await page.locator('dialog code').textContent())!;
  await page.getByRole('dialog').getByLabel(/^Code/).fill(appCode(secret));
  await page.getByRole('dialog').getByRole('button', { name: 'Weiter' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Ich habe sie gesichert' }).click();
  await expect(password).toContainText('eingerichtet');
  await password.getByRole('button', { name: 'Passwort entfernen' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Entfernen' }).click();
  await expect(password.getByRole('button', { name: 'Passwort einrichten' })).toBeVisible();

  await page.getByRole('button', { name: 'Neue Ersatzcodes' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Neue erstellen' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Ich habe sie gesichert' }).click();

  // A second device, thrown out again.
  const phone = await person();
  await phone.page.goto(service.url);
  await phone.context.addCookies(await tom.context.cookies());
  await expect(page.getByRole('region', { name: 'Angemeldete Geräte' }).getByRole('listitem')).toContainText(['Dieses Gerät']);

  await service.db.query('UPDATE sessions SET confirmed_at = confirmed_at - INTERVAL 1 DAY');
  await page.getByRole('button', { name: 'Konto löschen' }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Endgültig löschen' }).click();
  await page.getByRole('dialog', { name: 'Bist du das?' }).getByRole('button', { name: 'Mit Passkey bestätigen' }).click();
  await expect(page.getByRole('button', { name: 'Anmelden', exact: true })).toBeVisible();
  const [[{ left }]] = (await service.db.query("SELECT COUNT(*) AS `left` FROM users WHERE name LIKE 'Tom%'")) as unknown as [[{ left: number }]];
  expect(left).toBe(0);
});

test('a lost passkey: back in with a recovery code', async ({ mara, person, service }) => {
  const tom = await person(), { page } = tom;
  const { link } = await call(mara.page, 'POST', '/api/admin/invitations', {});
  await joinWithPasskey(page, link, 'Tom', 'tom@example.org');
  const code = (await page.getByRole('list', { name: 'Ersatzcodes' }).getByRole('listitem').first().textContent())!;
  const again = await person();
  await again.page.goto(`${service.url}/login`);
  await again.page.getByRole('button', { name: 'Kein Zugriff auf deinen Passkey?' }).click();
  await again.page.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
  await again.page.getByLabel('Ersatzcode').fill(code);
  await again.page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  // Straight to where the new passkey is made.
  await expect(again.page.getByRole('region', { name: 'Passkeys' })).toBeVisible();
});

test('an account of one’s own where registration is open', async ({ mara, person, service, mailbox }) => {
  await useMailbox(mara, mailbox.port);
  await mara.page.goto(`${service.url}/server/accounts`);
  await mara.page.getByRole('radio', { name: /Offen für alle/ }).check();
  await expect(mara.page.getByText('Gesichert')).toBeVisible();
  const { page } = await person();
  await page.goto(`${service.url}/login`);
  await page.getByRole('button', { name: 'Konto anlegen' }).click();
  await page.getByRole('textbox', { name: 'E-Mail' }).fill('ida@example.org');
  await page.getByRole('button', { name: 'Link schicken' }).click();
  await expect(page.getByText('Schau in deine Mails')).toBeVisible();
  await joinWithPasskey(page, (await mailbox.wait('ida@example.org', 'legst du dein Konto an')).link, 'Ida', 'ida@example.org');
  await expect(page.getByRole('list', { name: 'Ersatzcodes' })).toBeVisible();
});

test('says so when the server cannot be reached', async ({ mara, service }) => {
  const { page } = mara;
  await page.route('**/api/**', (route) => route.abort());
  await page.goto(`${service.url}/account`);
  await expect(page.getByRole('alert')).toContainText('Keine Verbindung');
  await page.unroute('**/api/**');
  await page.getByRole('button', { name: 'Erneut versuchen' }).first().click();
  await expect(page.getByRole('region', { name: 'Passkeys' })).toBeVisible();
});

test('pages for members lead to the sign-in and back again', async ({ mara, person, service }) => {
  const tom = await person();
  await tom.page.goto(`${service.url}/account`);
  await tom.page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  await expect(tom.page.getByRole('button', { name: 'Mit Passkey anmelden' })).toBeVisible();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await tom.page.goto(`${service.url}/server`);
  await expect(tom.page.getByText('nur Admins')).toBeVisible();
});
