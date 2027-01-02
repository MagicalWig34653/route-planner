// Every page of accounts and server, in its states: nothing sticks out, everything can be hit with a finger.
// SHOTS=folder saves pictures as well; every run on GitHub keeps them as review-pictures.
import { createHash, randomBytes } from 'node:crypto';
import type { Page } from '@playwright/test';
import { look } from './look';
import { openMap, plan, RAILWAY, REDDEBER } from './planning';
import { S3 } from './s3';
import { appCode, call, expect, invite, joinWithPasskey, joinWithPassword, onMap, signInWithPassword, test, useMailbox } from './service';

/** A route drawn as a loop, each one different. */
function drawing(i: number, name: string) {
  const points = Array.from({ length: 40 }, (_, k) => { const a = (k / 39) * Math.PI * 2; return [10.7 + i / 50 + Math.cos(a) * 0.08 * (1 + 0.3 * Math.sin(a * (i + 2))), 51.84 + Math.sin(a) * 0.05 * (1 + 0.2 * Math.cos(a * 3)), 240 + k]; });
  return { plan: { name, bike: 'gravel', avoidBigRoads: true, closed: true, points: [0, 20].map((k) => ({ id: `${i}-${k}`, at: points[k].slice(0, 2) })), legs: [{ id: `a${i}`, kind: 'drawn', held: false }, { id: `b${i}`, kind: 'drawn', held: false }] }, lines: [[`a${i}`, { coordinates: points.slice(0, 21), sections: [{ start: 0, surface: 'asphalt', bigRoad: false, oneWay: false, steps: false }] }], [`b${i}`, { coordinates: points.slice(20), sections: [{ start: 0, surface: 'gravel', bigRoad: false, oneWay: false, steps: false }] }]], climb_m: 120 + ((i * 197) % 900), places: [] };
}

test('pages at the sign-in and behind links', async ({ service, person, mailbox }) => {
  test.slow();
  const mara = await person(), { page } = mara;
  await page.goto(`${service.url}/login`);
  await expect(page.getByText('noch nicht eingerichtet')).toBeVisible();
  await look(mara, '01-login-first');
  const link = service.adminLink();
  await page.goto(link);
  await expect(page.getByLabel('Name')).toBeVisible();
  await look(mara, '02-setup');
  await joinWithPasskey(page, link, 'Mara', 'mara@example.org');
  await expect(page.getByRole('heading', { name: 'Fast fertig' })).toBeVisible();
  await look(mara, '03-setup-second');
  await useMailbox(mara, mailbox.port);
  const { link: invitation } = await call(page, 'POST', '/api/admin/invitations', {});
  await call(page, 'PUT', '/api/admin/settings', { registration: 'open' });

  const guest = await person(), tom = guest.page;
  await tom.goto(`${service.url}/login`);
  await expect(tom.getByLabel('Passwort', { exact: true })).toBeVisible();
  await look(guest, '04-login');
  await tom.getByRole('button', { name: 'Kein Zugriff auf deinen Passkey?' }).click();
  await look(guest, '05-recovery');
  await tom.goto(`${service.url}/account`);
  await expect(tom.getByText('brauchst du ein Konto')).toBeVisible();
  await look(guest, '06-not-signed-in');
  await tom.goto(`${service.url}/invite#nothing`);
  await expect(tom.getByRole('alert')).toBeVisible();
  await look(guest, '07-dead-link');
  await tom.goto('about:blank');
  await tom.goto(invitation);
  await tom.getByRole('radio', { name: /Mit Passwort/ }).check();
  await look(guest, '08-invite');
  await tom.getByLabel('Name').fill('Tom');
  await tom.getByRole('textbox', { name: 'E-Mail' }).fill('tom@example.org');
  await tom.getByLabel('Passwort', { exact: true }).fill('ein ziemlich langer Satz');
  await tom.getByRole('button', { name: 'Konto anlegen' }).click();
  await expect(tom.getByLabel(/^Code/)).toBeVisible();
  await look(guest, '09-mail-code');
  await tom.getByLabel(/^Code/).fill((await mailbox.wait('tom@example.org', 'bestätigst')).code);
  await tom.getByRole('button', { name: 'Code bestätigen' }).click();
  await expect(tom.getByRole('img', { name: /QR/ })).toBeVisible();
  await look(guest, '10-app');
});

test('account and server pages', async ({ service, mara, person, mailbox, bucket }) => {
  test.slow();
  const tom = await person(), { page } = mara;
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await tom.page.goto(`${service.url}/account`);
  await tom.page.getByRole('button', { name: 'Neue Ersatzcodes' }).click();
  await tom.page.getByRole('dialog').getByRole('button', { name: 'Neue erstellen' }).click();
  await expect(tom.page.getByRole('list', { name: 'Ersatzcodes' })).toBeVisible();
  await look(tom, '11-codes');
  await page.goto(`${service.url}/server/ai`);
  await expect(page.getByText('Noch kein Wunsch.')).toBeVisible();
  await look(mara, '12-ai');
  await page.goto(`${service.url}/server/mail`);
  await expect(page.getByRole('textbox', { name: 'Mailserver' })).toBeVisible();
  await look(mara, '12-mail-empty');
  await useMailbox(mara, mailbox.port);
  await call(page, 'POST', '/api/admin/invitations', { email: 'jonas@example.org' });
  await page.goto(`${service.url}/account`);
  await expect(page.getByRole('region', { name: 'Passkeys' })).toBeVisible();
  await look(mara, '13-account');
  await page.getByRole('button', { name: 'Konto löschen' }).click();
  await look(mara, '14-account-delete');
  await service.db.query("INSERT INTO traffic (month, kind, bytes) VALUES ('2026-11', 'map', 48200000000), ('2026-11', 'other', 310000000)");
  await service.db.query("INSERT INTO storage_use (month, kind, bytes) VALUES ('2026-11', 'map_folder', 4100000000), ('2026-11', 'database', 38000000), ('2026-10', 'map_folder', 3900000000), ('2026-10', 'map_s3', 3900000000)");
  await page.goto(`${service.url}/server`);
  await expect(page.getByText('2 Konten')).toBeVisible();
  await look(mara, '15-server');
  await page.goto(`${service.url}/server/accounts`);
  await expect(page.getByText('jonas@example.org')).toBeVisible();
  await look(mara, '16-people');
  await page.getByRole('button', { name: /Tom/ }).click();
  await look(mara, '17-person');
  await page.goto(`${service.url}/server/storage`);
  await expect(page.getByLabel('Name des Speichers')).toBeVisible();
  await look(mara, '18-storage-empty');
  await call(page, 'PUT', '/api/admin/storage/s3', { ...S3, bucket });
  await page.reload();
  await expect(page.getByText('Verbunden mit')).toBeVisible();
  await look(mara, '19-storage');
});

test('moving to another address', async ({ service, mara, person, mailbox }) => {
  test.slow();
  const tom = await person(), { page } = mara, address = `http://new.localhost:${service.port}`;
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await useMailbox(mara, mailbox.port);
  await page.goto(`${service.url}/server/address`);
  await expect(page.getByLabel('Neue Adresse')).toBeVisible();
  await look(mara, '20-address');
  await call(page, 'POST', '/api/admin/address', { address });
  await page.reload();
  await expect(page.getByText('0 von 2 Konten')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Zur neuen Adresse' })).toBeVisible();
  await look(mara, '21-address-moving');
  await tom.page.goto(service.url);
  await expect(tom.page.getByRole('button', { name: 'Zur neuen Adresse' })).toBeVisible();
  await tom.page.getByRole('button', { name: 'Zur neuen Adresse' }).click();
  await expect(tom.page.getByRole('button', { name: 'Neuen Passkey anlegen' })).toBeVisible();
  await look(tom, '22-welcome');
  await page.getByRole('button', { name: 'Zur neuen Adresse' }).click();
  await page.getByRole('button', { name: 'Neuen Passkey anlegen' }).click();
  await onMap(page);
  await page.goto(`${address}/server/address`);
  await page.getByRole('button', { name: 'Per Mail erinnern' }).click();
  await expect(page.getByRole('status')).toContainText('unterwegs');
  await look(mara, '23-address-remind');
  await tom.page.getByRole('button', { name: 'Neuen Passkey anlegen' }).click();
  await onMap(tom.page);
  await page.getByRole('button', { name: 'Erneut prüfen' }).click();
  await expect(page.getByText('2 von 2 Konten')).toBeVisible();
  await look(mara, '24-address-all-moved');
  await page.getByRole('button', { name: 'Alte Adresse abschalten' }).click();
  await look(mara, '25-address-switch-off');
  await page.getByRole('dialog').getByRole('button', { name: 'Alte Adresse abschalten' }).click();
  await expect(page.getByLabel('Neue Adresse')).toBeVisible();
  await look(mara, '26-address-over');
});

test('maps and pictures on their way to S3 and there', async ({ service, mara, bucket }) => {
  test.slow();
  const { page } = mara;
  await call(page, 'PUT', '/api/admin/storage/s3', { ...S3, bucket });
  // As while a large map is copied: the lock of the copy is held, and it has noted how far it is.
  const copying = await service.db.getConnection();
  await copying.query("DO GET_LOCK(CONCAT('route-planner map copy ', DATABASE()), 0)");
  await copying.query('REPLACE INTO server_settings (name, value) VALUES (?, ?)', ['map_copy', JSON.stringify({ state: 'running', files: 214, total_bytes: 4.6e9, done_bytes: 1.9e9, error: null })]);
  await page.goto(`${service.url}/server/storage`);
  await expect(page.getByText('1,9 GB von 4,6 GB')).toBeVisible();
  await look(mara, '45-maps-copying');
  await copying.query("DELETE FROM server_settings WHERE name = 'map_copy'");
  await copying.query("DO RELEASE_LOCK(CONCAT('route-planner map copy ', DATABASE()))");
  await call(page, 'POST', '/api/admin/storage/map/copy', {});
  await expect.poll(async () => (await call(page, 'GET', '/api/admin/storage')).map.copy.state).toBe('done');
  await call(page, 'POST', '/api/admin/storage/map', { source: 's3' });

  for (let i = 0; i < 30; i++) {
    const content = randomBytes(40_000);
    await copying.query("INSERT INTO pictures (user_id, content_type, size, sha256, store, content, created_at) SELECT id, 'image/jpeg', ?, ?, 'database', ?, UTC_TIMESTAMP() FROM users LIMIT 1", [content.length, createHash('sha256').update(content).digest('hex'), content]);
  }
  // The thirteenth is held, so the move stays there for a moment.
  await call(page, 'POST', '/api/admin/storage/pictures/pause', { paused: true });
  await call(page, 'POST', '/api/admin/storage/pictures', { store: 's3' });
  await copying.query('START TRANSACTION');
  await copying.query('SELECT id FROM pictures WHERE id = 13 FOR UPDATE');
  await call(page, 'POST', '/api/admin/storage/pictures/pause', { paused: false });
  await page.reload();
  await expect(page.getByText('12 von 30')).toBeVisible();
  await look(mara, '46-pictures-moving');
  await copying.query('COMMIT');
  copying.release();
  await expect(page.getByText('Alle 30 Bilder liegen im S3-Speicher')).toBeVisible({ timeout: 75_000 });
  await expect(page.getByRole('radio', { name: 'Aus dem S3-Speicher Die Kopie dort' })).toBeChecked(); // no longer to be copied first
  await look(mara, '47-storage-s3');
});

test('other ways to sign in', async ({ service, mara, person, mailbox }) => {
  test.slow();
  await useMailbox(mara, mailbox.port);
  await call(mara.page, 'PUT', '/api/admin/settings', { registration: 'open' });
  const { link } = await call(mara.page, 'POST', '/api/admin/invitations', {}), password = 'ein ziemlich langer Satz';
  const secret = await joinWithPassword((await person()).page, link, mailbox, 'Tom', 'tom@example.org', password);
  const abroad = await person({ extraHTTPHeaders: { 'x-forwarded-for': '81.2.69.160' } }), { page } = abroad;
  await signInWithPassword(page, service.url, 'tom@example.org', password);
  await expect(page.getByRole('heading', { name: 'Code aus deiner App' })).toBeVisible();
  await look(abroad, '50-app-code');
  await page.getByLabel(/^Code/).fill('123456');
  await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  await expect(page.getByRole('alert')).toBeVisible();
  await look(abroad, '51-app-code-wrong');
  await page.getByLabel(/^Code/).fill(appCode(secret, 1));
  await page.getByRole('button', { name: 'Anmelden', exact: true }).click();
  await expect(page.getByRole('heading', { name: 'Bist du das?' })).toBeVisible();
  await look(abroad, '52-mail-code');
  await page.getByRole('button', { name: 'Zurück zum Anmelden' }).click();
  await page.getByRole('button', { name: 'Passwort vergessen?' }).click();
  await look(abroad, '53-forgotten');
  await page.getByRole('button', { name: 'Zurück zum Anmelden' }).click();
  await page.getByRole('button', { name: 'Konto anlegen' }).click();
  await look(abroad, '54-register');
  await page.getByLabel('E-Mail').fill('jonas@example.org');
  await page.getByRole('button', { name: 'Link schicken' }).click();
  await expect(page.getByRole('heading', { name: 'Schau in deine Mails' })).toBeVisible();
  await look(abroad, '55-look-into-mails');
});

test('loading, without a connection, without the right', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara, tom = await person();
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await tom.page.goto(`${service.url}/server`);
  await expect(tom.page.getByText('nur Admins')).toBeVisible();
  await look(tom, '40-not-admin');
  let go = () => {};
  const held = new Promise<void>((done) => (go = done));
  await page.route('**/api/routes', async (route) => { await held; await route.abort(); });
  await page.goto(`${service.url}/routes`);
  await expect(page.getByText('Wird geladen').last()).toBeAttached();
  await page.waitForTimeout(400); // the outline only shows when it takes a moment
  await look(mara, '41-loading');
  go();
  await expect(page.getByRole('button', { name: /Erneut/ })).toBeVisible();
  await look(mara, '42-no-connection');
});

test('long lists', async ({ service, mara }) => {
  test.slow();
  const { page } = mara;
  const folders: number[] = [];
  for (const name of ['Nach der Arbeit', 'Urlaub Annecy', 'Harz mit den Kindern', 'Bikepacking Schwarzwald und Vogesen 2027', 'Arbeitsweg']) folders.push((await call(page, 'POST', '/api/folders', { name })).id);
  const places = ['Wernigerode', 'Halberstadt', 'Blankenburg', 'Ilsenburg', 'Quedlinburg', 'Schierke', 'Thale', 'Elbingerode'];
  for (let i = 0; i < 40; i++) await call(page, 'POST', '/api/routes', { ...drawing(i, i % 9 === 4 ? `Über ${places[i % 8]} und den langen Höhenweg nach ${places[(i + 3) % 8]} zurück` : `${places[i % 8]} – ${places[(i * 3 + 1) % 8]}`), folder_id: i % 3 ? folders[i % 5] : null });
  await page.goto(`${service.url}/routes`);
  await expect(page.locator('.routes').getByRole('listitem')).toHaveCount(40);
  await look(mara, '43-routes-many');
  await service.db.query(`INSERT INTO users (name, email, is_admin, is_blocked, handle, last_seen_on, created_at) VALUES ${Array.from({ length: 34 }, (_, i) => `('${['Anna', 'Ben', 'Clara Marie von der Heydebrand', 'Deniz', 'Elif', 'Finn'][i % 6]} ${i + 1}', 'person${i + 1}@example.org', ${i === 3}, ${i === 7}, RANDOM_BYTES(16), UTC_DATE() - INTERVAL ${i * 4} DAY, UTC_TIMESTAMP())`).join(', ')}`);
  await page.goto(`${service.url}/server/accounts`);
  await expect(page.getByRole('region', { name: 'Alle Konten' }).getByRole('listitem')).toHaveCount(35);
  await look(mara, '44-people-many');
});

test('routes and saving', async ({ service, mara, person }) => {
  test.slow();
  const { page } = mara;
  await page.goto(`${service.url}/routes`);
  await expect(page.getByText('Noch keine Route gesichert')).toBeVisible();
  await look(mara, '30-routes-empty');
  for (const name of ['Nach der Arbeit', 'Urlaub Annecy']) await call(page, 'POST', '/api/folders', { name });
  await page.evaluate(() => localStorage.setItem('map-view', '[10.79,51.835,11]'));
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await expect(page.getByLabel('Ordner')).toBeVisible();
  await look(mara, '31-save');
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
  await expect.poll(async () => (await call(page, 'GET', '/api/routes')).routes[0].picture, { timeout: 25_000 }).not.toBeNull();
  for (const [i, name] of ['Sonntagsrunde', 'Über Hasserode nach Veckenstedt', 'Rund um Blankenburg', 'Auf den Semnoz', 'Neujahrsrunde'].entries()) {
    await call(page, 'POST', '/api/routes', drawing(i, name));
  }
  await page.goto(`${service.url}/routes`);
  await expect(page.locator('.routes').getByRole('listitem')).toHaveCount(6);
  await look(mara, '32-routes');
  await page.getByRole('button', { name: 'Auswählen' }).click();
  for (const name of [/Sonntagsrunde/, /Semnoz/]) await page.getByRole('button', { name }).click();
  await look(mara, '33-routes-chosen');
  await page.getByRole('button', { name: 'In Ordner legen' }).click();
  await look(mara, '34-file');
  await page.getByRole('button', { name: 'Schließen' }).click();
  await page.getByRole('button', { name: 'Fertig' }).click();
  await page.getByRole('button', { name: 'Als Liste zeigen' }).click();
  await look(mara, '35-routes-list');
  const { client_id } = await (await fetch(`${service.url}/oauth/register`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ client_name: 'Claude', redirect_uris: ['https://claude.ai/callback'] }) })).json();
  await page.goto(`${service.url}/oauth/authorize?${new URLSearchParams({ response_type: 'code', client_id, redirect_uri: 'https://claude.ai/callback', code_challenge: 'a'.repeat(43), code_challenge_method: 'S256' })}`);
  await expect(page.getByRole('radio')).toHaveCount(3);
  await look(mara, '36-connect');
  const guest = await person();
  await guest.page.goto(`${service.url}/routes`);
  await expect(guest.page.getByText('brauchst du ein Konto')).toBeVisible();
  await look(guest, '37-routes-signed-out');
});

test('rides and planning together', async ({ service, mara, person }) => {
  // Thirteen pages in six sizes each: four minutes on a slow machine.
  test.setTimeout(480_000);
  const { page } = mara, guest = await person(), { page: kim } = guest;
  await kim.goto(`${service.url}/ride#${'x'.repeat(43)}`);
  await expect(kim.getByRole('alert')).toContainText('gilt nicht mehr');
  await look(guest, '60-ride-dead-link');
  await kim.goto(`${service.url}/ride`);
  await expect(kim.getByText('Noch keine Ausfahrt')).toBeVisible();
  await look(guest, '61-rides-empty');
  await kim.goto(`${service.url}/together#${'x'.repeat(43)}`);
  await expect(kim.getByText('eine Route mit dir planen')).toBeVisible();
  await look(guest, '62-together-signed-out');
  await page.evaluate(() => localStorage.setItem('map-view', '[10.79,51.835,11]'));
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  await page.getByRole('button', { name: 'Sichern', exact: true }).click();
  await page.getByRole('dialog').getByRole('button', { name: 'Sichern' }).click();
  await expect(page.getByRole('button', { name: 'Gesichert' })).toBeVisible();
  await page.getByRole('button', { name: 'Einladen', exact: true }).click();
  await expect(page.getByRole('button', { name: 'Zur Ausfahrt einladen' })).toBeVisible();
  await look(mara, '64-invite');
  await page.getByRole('button', { name: 'Zusammen planen' }).click();
  await look(mara, '65-plan-together');
  await page.getByRole('button', { name: 'Link zum Mitplanen erzeugen' }).click();
  await expect(page.getByLabel('Link')).toBeVisible();
  await look(mara, '66-plan-link');
  await page.getByRole('button', { name: 'Schließen' }).click();
  await page.getByRole('button', { name: 'Einladen', exact: true }).click();
  await page.getByRole('button', { name: 'Zur Ausfahrt einladen' }).click();
  await expect(page.getByLabel('Name der Ausfahrt')).toBeVisible();
  await look(mara, '67-arrange');
  await page.getByRole('dialog').getByRole('button', { name: 'Ausfahrt anlegen' }).click();
  await expect(page.getByRole('list', { name: 'Wer mitfährt' })).toBeVisible();
  const link = await page.getByLabel('Link').inputValue();
  await look(mara, '68-ride-organizer');
  await page.getByRole('button', { name: 'Ausfahrt absagen' }).click();
  await look(mara, '69-ride-call-off');
  await page.getByRole('button', { name: 'Schließen' }).click();
  await kim.goto(link);
  await expect(kim.getByLabel('Dein Name')).toBeVisible();
  await look(guest, '70-ride-guest');
  await kim.getByLabel('Dein Name').fill('Kim');
  await kim.getByRole('searchbox').fill('Silstedt');
  await kim.getByRole('region', { name: 'Suchergebnisse' }).getByRole('button').first().click();
  await kim.getByRole('button', { name: 'Treffpunkt finden' }).click();
  await expect(kim.getByRole('group', { name: 'Dein Treffpunkt' })).toBeVisible({ timeout: 30_000 });
  await look(guest, '71-ride-choose');
  await kim.getByRole('button', { name: 'Ich fahre mit' }).click();
  await expect(kim.getByRole('region', { name: 'Dein Treffpunkt' })).toBeVisible();
  await look(guest, '72-ride-joined');
  await page.goto(`${service.url}/routes`);
  await expect(page.getByRole('region', { name: 'Deine Ausfahrten' })).toBeVisible();
  await look(mara, '73-routes-with-ride');
});

/** Two weeks of somebody who trains on their own, from Monday, 4 January 2027. */
async function trainingPlan(page: Page, url: string) {
  await page.clock.setFixedTime(new Date('2027-01-06T09:00:00+01:00'));
  await page.goto(`${url}/routes`);
  const routes: number[] = [];
  for (const [i, name] of ['Brockenrunde', 'Flach nach Heudeber', 'Über Hasserode nach Veckenstedt'].entries()) routes.push((await call(page, 'POST', '/api/routes', drawing(i, name))).id);
  const { starters } = await call(page, 'GET', '/api/training/templates');
  const [easy, loose, long, middle, brisk, hard] = starters;
  const hills = { name: 'Kurze Berge am Steinberg', notes: 'Oben umdrehen und ganz locker zurückrollen.', steps: [{ name: 'Einfahren', seconds: 1200, zone: 2 }, { times: 5, steps: [{ name: 'Bergauf', seconds: 150, zone: 5 }, { name: 'Zurückrollen', seconds: 210, zone: 1 }] }, { name: '', seconds: 900, zone: 3 }, { name: 'Ausfahren', seconds: 600, zone: 1 }] };
  const plan: [string, { name: string; notes: string; steps: unknown[] }, number?][] = [['05', hills, routes[0]], ['05', easy], ['07', brisk], ['09', loose, routes[1]], ['10', long, routes[2]], ['12', middle], ['14', hard], ['16', easy], ['17', long, routes[0]], ['20', brisk], ['23', loose]];
  const ids: number[] = [];
  for (const [day, { name, notes, steps }, route_id] of plan) ids.push((await call(page, 'POST', '/api/training/workouts', { day: `2027-01-${day}`, name, notes, steps, route_id })).id);
  for (const { name, notes, steps } of [hills, loose]) await call(page, 'POST', '/api/training/workouts', { day: null, name, notes, steps });
  return ids;
}

test('training: week, month, templates', async ({ service, mara, person }) => {
  test.setTimeout(480_000);
  const { page } = mara, guest = await person();
  await guest.page.goto(`${service.url}/training`);
  await expect(guest.page.getByText('brauchst du ein Konto')).toBeVisible();
  await look(guest, '80-training-signed-out');
  await page.clock.setFixedTime(new Date('2027-01-06T09:00:00+01:00'));
  await page.goto(`${service.url}/training`);
  await expect(page.getByText('In dieser Woche ist noch nichts geplant')).toBeVisible();
  await look(mara, '81-training-empty');
  await page.getByRole('radio', { name: 'Vorlagen' }).check();
  await expect(page.getByText('Noch keine eigene Vorlage')).toBeVisible();
  await look(mara, '82-templates-empty');
  await trainingPlan(page, service.url);
  await page.goto(`${service.url}/training`);
  await page.getByRole('radio', { name: 'Woche' }).check();
  await expect(page.getByText(/^5 Trainings, /)).toBeVisible();
  await look(mara, '83-training-week');
  await page.getByRole('button', { name: 'Training am Freitag, 8. Januar hinzufügen' }).click();
  await expect(page.getByRole('list', { name: 'Deine Vorlagen' })).toBeVisible();
  await look(mara, '84-training-add');
  await page.getByRole('button', { name: 'Route fahren' }).click();
  await expect(page.getByRole('button', { name: /Brockenrunde/ })).toBeVisible();
  await look(mara, '85-training-add-route');
  await page.getByRole('button', { name: 'Schließen' }).click();
  await page.getByRole('button', { name: 'Woche kopieren' }).click();
  await look(mara, '86-week-copy');
  await page.getByRole('dialog').getByRole('button', { name: 'Kopieren' }).click();
  await expect(page.getByRole('button', { name: 'Rückgängig' })).toBeVisible();
  await look(mara, '87-week-copied');
  await page.getByRole('radio', { name: 'Monat' }).check();
  await expect(page.getByText(/^16 Trainings, /)).toBeVisible();
  await look(mara, '88-training-month');
  await page.getByRole('radio', { name: 'Vorlagen' }).check();
  await expect(page.getByRole('list', { name: 'Deine Vorlagen' })).toBeVisible();
  await look(mara, '89-templates');
  let go = () => {};
  const held = new Promise<void>((done) => (go = done));
  await page.route('**/api/training?*', async (route) => { await held; await route.abort(); });
  await page.getByRole('radio', { name: 'Woche' }).check();
  await expect(page.getByText('Wird geladen').last()).toBeAttached();
  await page.waitForTimeout(400); // the outline only shows when it takes a moment
  await look(mara, '98-training-loading');
  go();
  await expect(page.getByRole('button', { name: 'Erneut versuchen' })).toBeVisible();
  await look(mara, '90-training-no-connection');
});

test('training: one workout and its form', async ({ service, mara }) => {
  test.setTimeout(480_000);
  const { page } = mara;
  const [hills] = await trainingPlan(page, service.url);
  await page.goto(`${service.url}/training/workout#id=${hills}`);
  await expect(page.getByRole('region', { name: 'Route' })).toBeVisible();
  await look(mara, '91-workout');
  for (const [button, name] of [['Verschieben', '92-workout-move'], ['Kopieren', '93-workout-copy'], ['Training löschen', '94-workout-delete']]) {
    await page.getByRole('button', { name: button }).click();
    await look(mara, name);
    await page.getByRole('button', { name: 'Schließen' }).click();
  }
  await page.getByRole('button', { name: 'Bearbeiten' }).click();
  await expect(page.getByLabel('Name')).toHaveValue(/Kurze Berge/);
  await page.getByText('Was bedeuten die Bereiche?').click();
  await look(mara, '95-workout-form');
  await page.getByLabel('Name').fill('');
  await page.getByRole('button', { name: 'Änderungen sichern' }).click();
  await expect(page.getByLabel('Name')).toHaveAccessibleDescription(/einen Namen/);
  await look(mara, '96-workout-form-wrong');
  await page.reload();
  await expect(page.getByText('Dein Entwurf ist noch da')).toBeVisible();
  await look(mara, '99-workout-draft');
  await page.goto(`${service.url}/training/workout#id=999999`);
  await expect(page.getByRole('alert')).toBeVisible();
  await look(mara, '97-workout-gone');
});

test.describe('a fresh server without map data', () => {
  test.use({ mapData: false });

  test('the map says what is missing, to the admin and to everybody else', async ({ mara, person, service }) => {
    test.slow();
    await look(mara, '40-map-no-data-admin');
    const visitor = await person();
    await visitor.page.goto(service.url);
    await expect(visitor.page.getByRole('heading', { name: 'Es fehlen Kartendaten' })).toBeVisible();
    await look(visitor, '41-map-no-data-visitor');
    await mara.page.setViewportSize({ width: 390, height: 844 });
    await mara.page.getByRole('button', { name: 'Speicher öffnen' }).click();
    await expect(mara.page.getByRole('heading', { level: 1, name: 'Speicher' })).toBeVisible();
    await expect(mara.page.getByText('Es fehlen Kartendaten').first()).toBeVisible();
    await look(mara, '42-storage-no-data');
  });
});

test('groups, a group and a tour', async ({ service, mara, person }) => {
  test.slow();
  const tom = await person(), { page } = mara;
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await page.goto(`${service.url}/groups`);
  await expect(page.getByText('Noch keine Gruppe')).toBeVisible();
  await look(mara, '23-groups-empty');
  await page.getByRole('button', { name: 'Neue Gruppe' }).click();
  await look(mara, '24-group-new');
  const { id } = await call(page, 'POST', '/api/groups', { name: 'Feierabendrunde Wernigerode und Umgebung', description: 'Dienstags um sechs am Bahnhof.\nGemütlich, niemand bleibt zurück.', join: 'request' });
  await tom.page.goto(`${service.url}/group#id=${id}`);
  await expect(tom.page.getByRole('button', { name: 'Anfrage senden' })).toBeVisible();
  await look(tom, '25-group-outside');
  await call(tom.page, 'POST', `/api/groups/${id}/join`, {});
  await tom.page.reload();
  await expect(tom.page.getByText('Deine Anfrage wartet')).toBeVisible();
  await look(tom, '26-group-asked');
  await page.goto(`${service.url}/group#id=${id}`);
  await expect(page.getByText('Tom möchte beitreten')).toBeVisible();
  await look(mara, '27-group-request');
  const [request] = (await call(page, 'GET', `/api/groups/${id}`)).requests;
  await call(page, 'POST', `/api/groups/${id}/requests/${request.id}`, { accept: true });
  await call(page, 'POST', `/api/groups/${id}/folders`, { name: 'Lange Runden am Wochenende' });
  await call(page, 'POST', `/api/groups/${id}/folders`, { name: 'Sommer' });
  const route = await call(tom.page, 'POST', '/api/routes', drawing(1, 'Große Runde über Hasserode'));
  const tour = await call(tom.page, 'POST', `/api/groups/${id}/tours`, { route_id: route.id, name: 'Große Runde über Hasserode', meeting_point: 'Bahnhof Wernigerode-Hasserode', at_m: 8000 });
  await page.reload();
  await expect(page.getByRole('region', { name: 'Wartet auf dich' })).toBeVisible();
  await look(mara, '28-group-waiting');
  // On a phone the folders of a group stay one row that scrolls.
  await page.setViewportSize({ width: 390, height: 844 });
  await expect.poll(async () => (await page.getByRole('group', { name: 'Ordner' }).boundingBox())?.height ?? Infinity).toBeLessThan(70);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.getByRole('button', { name: 'Gruppe verwalten' }).click();
  await look(mara, '29-group-manage');
  await page.goto(`${service.url}/group#tour=${tour.id}`);
  await expect(page.getByRole('button', { name: 'Freigeben' })).toBeVisible();
  await expect(page.locator('.ride-mark')).toBeVisible({ timeout: 30_000 });
  await look(mara, '30-tour-waiting');
  await page.getByRole('button', { name: 'Zurückgeben' }).click();
  await look(mara, '31-tour-return');
  await call(page, 'POST', `/api/tours/${tour.id}/approve`, {});
  await page.goto(`${service.url}/groups`);
  await expect(page.getByRole('link', { name: /Feierabendrunde/ })).toBeVisible();
  await look(mara, '32-groups');
});

test('finding a round: asking, searching, the proposals and no wishes', async ({ service, mara }) => {
  test.setTimeout(300_000);
  const { page } = mara;
  await page.context().grantPermissions(['geolocation']);
  await page.context().setGeolocation({ latitude: 51.8343, longitude: 10.8654 });
  await openMap(page, service.url);
  await onMap(page);
  await page.getByRole('button', { name: 'Runde finden' }).click();
  const sheet = page.getByRole('dialog', { name: 'Runde finden' });
  await sheet.getByRole('button', { name: 'Mein Standort' }).click();
  await expect(sheet).toContainText('Dein Standort');
  await look(mara, '90-round-ask');

  let answer!: () => void;
  const held = new Promise<void>((done) => (answer = done));
  await page.route('**/api/rounds', async (route) => { await held; await route.continue(); });
  await sheet.getByRole('radio', { name: '1 h', exact: true }).check({ force: true });
  await sheet.getByRole('button', { name: 'Runde finden' }).click();
  await expect(sheet.getByRole('status')).toContainText('gesucht');
  await look(mara, '91-round-searching');
  answer();
  const proposals = page.getByRole('region', { name: 'Vorschläge' });
  await expect(proposals.getByRole('group', { name: 'Gewählte Runde' })).toBeVisible({ timeout: 90_000 });
  await look(mara, '92-round-proposals', 'section[aria-label="Vorschläge"]');

  await proposals.getByRole('button', { name: 'Verwerfen' }).click();
  await service.db.query("REPLACE INTO server_settings (name, value) VALUES ('ai_wishes_per_month', '0')");
  await page.getByRole('button', { name: 'Runde finden' }).click();
  await sheet.getByLabel('Dein Wunsch').fill('2 Stunden mit Kaffee');
  await sheet.getByRole('button', { name: 'Vorschlagen' }).click();
  await expect(sheet.getByRole('alert')).toContainText('abgeschaltet');
  await expect(sheet).not.toContainText('von 0'); // nothing is counted where there is nothing to use
  await look(mara, '93-round-no-wishes');
});
