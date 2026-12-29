// Planning without an account against the real service.
import { expect, test } from './service';
import { openMap, plan, RAILWAY, REDDEBER } from './planning';

test('without an account: plan, then a link that the bike computer can load', async ({ service, person }) => {
  const { page, context } = await person(), requests: string[] = [];
  context.on('request', (request) => { const url = new URL(request.url()); if (url.protocol.startsWith('http')) requests.push(`${request.method()} ${url.pathname}`); });
  await openMap(page, service.url);
  await plan(page, RAILWAY, REDDEBER);
  expect(requests.length).toBeGreaterThan(10);
  expect(requests.filter((request) => !request.startsWith('GET ') || request.startsWith('GET /api'))).toEqual([]);

  await page.getByRole('button', { name: 'Herunterladen' }).click();
  await page.getByRole('button', { name: 'Link für den Radcomputer' }).click();
  const link = await page.getByRole('textbox', { name: 'Link' }).inputValue({ timeout: 20_000 });
  // Whoever has the link needs no cookie and no page of ours.
  const answer = await fetch(link);
  expect(answer.status).toBe(200);
  expect(answer.headers.get('content-type')).toContain('gpx');
  expect((await answer.text()).match(/<trkpt /g)!.length).toBeGreaterThan(20);
  await expect(page.getByText(/Er gilt bis \d+\. \S+/)).toBeVisible();
});
