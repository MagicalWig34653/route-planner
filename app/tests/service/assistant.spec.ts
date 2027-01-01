// Letting an assistant in, the way Claude or ChatGPT do it, and putting it out again.
import { createHash, randomBytes } from 'node:crypto';
import type { AddressInfo } from 'node:net';
import { createServer } from 'node:http';
import { call, expect, invite, openAccount, type Service, test } from './service';
import { finished, openMap, RAILWAY, SILSTEDT } from './planning';

/** The program of the assistant on this computer: waits for the browser to come back. */
async function assistant(service: Service, name: string) {
  let came: (query: URLSearchParams) => void;
  const back = new Promise<URLSearchParams>((resolve) => (came = resolve));
  const http = createServer((request, response) => {
    const url = new URL(request.url!, 'http://localhost');
    if (url.pathname === '/callback') came(url.searchParams);
    response.setHeader('content-type', 'text/html; charset=utf-8').end('<h1>Zurück bei der KI</h1>');
  }).listen(0, '127.0.0.1');
  await new Promise((ready) => http.once('listening', ready));
  const redirect_uri = `http://127.0.0.1:${(http.address() as AddressInfo).port}/callback`;
  const { client_id } = await (await fetch(`${service.url}/oauth/register`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ client_name: name, redirect_uris: [redirect_uri] }) })).json();
  const verifier = randomBytes(32).toString('base64url');
  const query = new URLSearchParams({ response_type: 'code', client_id, redirect_uri, state: 'abc', code_challenge: createHash('sha256').update(verifier).digest('base64url'), code_challenge_method: 'S256', resource: `${service.url}/mcp` });
  let key = '';
  return {
    page: `${service.url}/oauth/authorize?${query}`,
    back,
    async fetchKeys() {
      const body = new URLSearchParams({ grant_type: 'authorization_code', client_id, redirect_uri, code: (await back).get('code')!, code_verifier: verifier });
      key = (await (await fetch(`${service.url}/oauth/token`, { method: 'POST', body })).json()).access_token;
    },
    async use(tool: string, args = {}) {
      const answer = await fetch(`${service.url}/mcp`, { method: 'POST', headers: { authorization: `Bearer ${key}`, 'content-type': 'application/json' }, body: JSON.stringify({ jsonrpc: '2.0', id: 1, method: 'tools/call', params: { name: tool, arguments: args } }) });
      return answer.ok ? (await answer.json()).result : answer.status;
    },
    close: () => http.close(),
  };
}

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
  const [download] = await Promise.all([page.waitForEvent('download'), page.getByRole('button', { name: 'Routen herunterladen' }).click()]);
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
