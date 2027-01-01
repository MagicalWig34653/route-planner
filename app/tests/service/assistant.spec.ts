// Letting an assistant in, the way Claude or ChatGPT do it, and putting it out again.
import { assistant } from './assistant';
import { call, expect, invite, openAccount, test } from './service';
import { finished, openMap, RAILWAY, SILSTEDT } from './planning';

test('an assistant is let in by somebody who has to sign in first, and put out again', async ({ service, mara, person }) => {
  const tom = await person(), { page } = tom;
  await invite(mara, tom, 'Tom', 'tom@example.org');
  await openAccount(page);
  await page.getByRole('button', { name: 'Abmelden', exact: true }).click();
  const claude = await assistant(service, 'Claude');
  await page.goto(claude.page);
  await page.getByRole('button', { name: 'Anmelden' }).click();
  await page.getByRole('button', { name: 'Mit Passkey anmelden' }).click();
  await expect(page.getByText('Claude möchte in dein Konto Tom')).toBeVisible();
  await expect(page.getByText('zurück zu deinem Computer')).toBeVisible();
  await expect(page.getByRole('radio')).toHaveCount(2); // running the server is for admins
  await expect(page.getByRole('radio', { name: /Nur ansehen/ })).toBeChecked();
  await page.getByRole('radio', { name: /Ansehen und ändern/ }).check();
  // Reading who runs the server in between does not lose what the assistant asked for.
  await page.getByRole('link', { name: 'Betreiber und Datenschutz' }).click();
  await page.getByRole('button', { name: 'KI verbinden', exact: true }).click();
  await expect(page).toHaveURL(claude.page);
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await expect(page.getByRole('heading', { name: 'Zurück bei der KI' })).toBeVisible();
  await claude.fetchKeys();
  expect((await claude.use('folder_create', { name: 'Von der KI' })).isError).toBe(false);

  await page.goto(`${service.url}/account`);
  const list = page.getByRole('region', { name: 'Verbundene KI' });
  await expect(list).toContainText('Darf ansehen und ändern');
  await expect(list).toContainText('Zuletzt heute');
  await list.getByRole('button', { name: 'Claude trennen' }).click();
  await expect(list.getByRole('listitem')).toHaveCount(0);
  expect(await claude.use('routes_list')).toBe(401);
  await list.getByRole('button', { name: 'KI verbinden' }).click();
  await expect(page.getByRole('dialog').getByRole('textbox')).toHaveValue(`${service.url}/mcp`);
  claude.close();
});

test('saying no, and requests that are none', async ({ service, mara }) => {
  const { page } = mara, claude = await assistant(service, 'Claude');
  await page.goto(claude.page);
  await expect(page.getByRole('radio')).toHaveCount(3);
  await page.getByRole('button', { name: 'Ablehnen' }).click();
  await expect(page.getByRole('heading', { name: 'Zurück bei der KI' })).toBeVisible();
  const answer = await claude.back;
  expect([answer.get('error'), answer.get('state'), answer.get('code')]).toEqual(['access_denied', 'abc', null]);
  await page.goto(`${service.url}/oauth/authorize?client_id=x&redirect_uri=https://evil.example/`);
  await expect(page.getByRole('alert')).toContainText('keiner bekannten KI');
  await expect(page.getByRole('button', { name: 'Verbinden' })).toHaveCount(0);
  claude.close();
});

test('everything can be taken along', async ({ service, mara }) => {
  const { page } = mara;
  await call(page, 'POST', '/api/folders', { name: 'Harz' });
  await page.goto(`${service.url}/account`);
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Routen und Training herunterladen' }).click()]);
  expect(download.suggestedFilename()).toBe('routenplaner.zip');
});

test('a route planned by an assistant looks the same on the map', async ({ service, mara }) => {
  const { page } = mara, claude = await assistant(service, 'Claude');
  await page.goto(claude.page);
  await page.getByRole('radio', { name: /Ansehen und ändern/ }).check();
  await page.getByRole('button', { name: 'Verbinden' }).click();
  await claude.fetchKeys();
  const { isError, content } = await claude.use('route_plan', { name: 'Nach Silstedt', bike: 'gravel', closed: true, points: [{ lon: RAILWAY[0], lat: RAILWAY[1], name: 'Wernigerode' }, { lon: SILSTEDT[0], lat: SILSTEDT[1], name: 'Silstedt' }] });
  expect(isError, content[0].text).toBe(false);
  await openMap(page, service.url);
  await page.goto(`${service.url}/routes`);
  const route = page.getByRole('listitem').filter({ hasText: 'Nach Silstedt' });
  const listed = await route.innerText();
  await route.getByText('Nach Silstedt').click();
  await finished(page);
  const figures = await page.getByRole('group', { name: 'Deine Strecke' }).innerText();
  // Kilometres and climbing come from the service in the list, and from the browser on the map.
  for (const figure of [/[\d,]+ km/, /\d+ m bergauf/]) expect(figures.replace(/\s+/g, ' ')).toContain(listed.replace(/\s+/g, ' ').match(figure)![0]);
  claude.close();
});
