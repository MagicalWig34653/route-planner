// Every page of accounts and server, in its states: nothing sticks out, everything can be hit with a finger.
// SHOTS=/folder saves pictures as well.
import { openMap, plan, RAILWAY, REDDEBER } from './planning';
import { S3 } from './s3';
import { call, expect, invite, joinWithPasskey, test, useMailbox, type Person } from './service';

/** Width, height, how much larger the text is. The normal size comes last and stays. */
const SIZES = [[390, 844, 2], [320, 640, 1], [390, 844, 1], [820, 1180, 1], [1280, 800, 1]] as const;

async function look(person: Person, name: string) {
  const { page } = person;
  for (const [width, height, zoom] of SIZES) {
    await page.setViewportSize({ width, height });
    await page.evaluate((zoom) => (document.documentElement.style.fontSize = zoom === 1 ? '' : `${zoom * 106.25}%`), zoom);
    await page.evaluate(() => new Promise((next) => requestAnimationFrame(() => requestAnimationFrame(next)))); // the layout follows
    const found = await page.evaluate(() => {
      const layer = document.querySelector('dialog[open]') ?? document.querySelector('.page') ?? document.body;
      const parts = (what: string) => [...layer.querySelectorAll<HTMLInputElement>(what)].filter((e) => !e.disabled && e.checkVisibility({ visibilityProperty: true }));
      return {
        sticksOut: layer.scrollWidth > layer.clientWidth,
        small: parts('button, input:not([type=radio]):not([aria-hidden]), li a').filter((e) => e.getBoundingClientRect().height < 44).map((e) => e.outerHTML.slice(0, 120)),
        squeezed: parts('button').filter((e) => e.scrollWidth > e.clientWidth + 1).map((e) => e.outerHTML.slice(0, 120)),
        nameless: parts('button, input:not([aria-hidden])').filter((e) => !e.textContent && !e.getAttribute('aria-label') && !e.labels?.length).length,
      };
    });
    expect(found, `${name} at ${width}${zoom === 1 ? '' : ', large text'}`).toEqual({ sticksOut: false, small: [], squeezed: [], nameless: 0 });
    if (!process.env.SHOTS || width === 320 || zoom !== 1) continue;
    for (const colorScheme of ['light', 'dark'] as const) {
      await page.emulateMedia({ colorScheme });
      // The whole page, not only what fits on the screen.
      await page.waitForTimeout(150); // colours pass from element to element
      const tall = await page.evaluate(() => (document.querySelector('dialog[open]') ? 0 : (document.querySelector('.page')?.scrollHeight ?? 0)));
      await page.setViewportSize({ width, height: Math.max(height, tall) });
      await page.screenshot({ path: `${process.env.SHOTS}/${name}-${width}-${colorScheme}.png` });
    }
  }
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
  await page.goto(`${service.url}/server/address`);
  await expect(page.getByLabel('Neue Adresse')).toBeVisible();
  await look(mara, '20-address');
  await call(page, 'POST', '/api/admin/address', { address: `http://new.localhost:${service.port}` });
  await page.reload();
  await expect(page.getByText('0 von 2 Konten')).toBeVisible();
  await expect(page.getByRole('button', { name: 'Zur neuen Adresse' })).toBeVisible();
  await look(mara, '21-address-moving');
  await tom.page.goto(service.url);
  await expect(tom.page.getByRole('button', { name: 'Zur neuen Adresse' })).toBeVisible();
  await tom.page.getByRole('button', { name: 'Zur neuen Adresse' }).click();
  await expect(tom.page.getByRole('button', { name: 'Neuen Passkey anlegen' })).toBeVisible();
  await look(tom, '22-welcome');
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
    const points = Array.from({ length: 40 }, (_, k) => { const a = (k / 39) * Math.PI * 2; return [10.7 + i / 50 + Math.cos(a) * 0.08 * (1 + 0.3 * Math.sin(a * (i + 2))), 51.84 + Math.sin(a) * 0.05 * (1 + 0.2 * Math.cos(a * 3)), 240 + k]; });
    await call(page, 'POST', '/api/routes', { plan: { name, bike: 'gravel', avoidBigRoads: true, closed: true, points: [0, 20].map((k) => ({ id: `${i}-${k}`, at: points[k].slice(0, 2) })), legs: [{ id: `a${i}`, kind: 'drawn', held: false }, { id: `b${i}`, kind: 'drawn', held: false }] }, lines: [[`a${i}`, { coordinates: points.slice(0, 21), sections: [{ start: 0, surface: 'asphalt', bigRoad: false, oneWay: false, steps: false }] }], [`b${i}`, { coordinates: points.slice(20), sections: [{ start: 0, surface: 'gravel', bigRoad: false, oneWay: false, steps: false }] }]], climb_m: 300 + i * 210, places: [] });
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
