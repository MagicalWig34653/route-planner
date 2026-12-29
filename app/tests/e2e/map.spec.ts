import { expect, mapReady, test } from './app';

/** Number of clearly different colours in the middle of the picture: an empty map has one or two. */
async function colours(page: import('@playwright/test').Page) {
  const png = (await page.screenshot()).toString('base64');
  return page.evaluate(async (data) => {
    const image = await createImageBitmap(await (await fetch(`data:image/png;base64,${data}`)).blob());
    const canvas = new OffscreenCanvas(image.width, image.height), context = canvas.getContext('2d')!;
    context.drawImage(image, 0, 0);
    const { data: pixels } = context.getImageData(image.width / 4, image.height / 4, image.width / 2, image.height / 2);
    const seen = new Set<number>();
    let light = 0;
    for (let i = 0; i < pixels.length; i += 4) {
      seen.add((pixels[i] >> 4) * 256 + (pixels[i + 1] >> 4) * 16 + (pixels[i + 2] >> 4));
      light += pixels[i] + pixels[i + 1] + pixels[i + 2];
    }
    return { count: seen.size, brightness: light / (pixels.length / 4) / 3 };
  }, png);
}

for (const scheme of ['light', 'dark'] as const) {
  test(`opens on the map right away, ${scheme}`, async ({ page, open }) => {
    await page.emulateMedia({ colorScheme: scheme });
    await open();
    await expect(page.getByRole('dialog')).toHaveCount(0);
    const seen = await colours(page);
    expect(seen.count).toBeGreaterThan(40);
    if (scheme === 'light') expect(seen.brightness).toBeGreaterThan(190);
    else expect(seen.brightness).toBeLessThan(90);
  });
}

test('shows the whole country, also where no heights are known', async ({ open, requests }) => {
  await open({ view: [10.45, 51.2, 5.4] }); // reports every error on the console
  expect(requests.some(({ url }) => url.pathname.endsWith('terrain.pmtiles'))).toBe(true);
});

test('a page for the account does not load the map underneath until it is shown', async ({ page, server, requests }) => {
  await page.goto(`http://127.0.0.1:${server.port}/login`);
  await expect(page.getByRole('heading', { level: 1, name: 'Anmelden' })).toBeVisible();
  await page.waitForLoadState('networkidle');
  expect(requests.filter(({ url }) => url.pathname.startsWith('/data/')).map(({ url }) => url.pathname)).toEqual([]);
  await page.getByRole('navigation').getByRole('button').first().click();
  await mapReady(page);
});

test('the page itself never scrolls, so the panel stays off the map', async ({ page, open }) => {
  await open();
  const moved = await page.evaluate(() => {
    for (const element of [document.documentElement, document.body, document.querySelector('main')!]) element.scrollTop = 300;
    return document.querySelector('main')!.getBoundingClientRect().top;
  });
  expect(moved).toBe(0);
  expect(await page.locator('main').evaluate((main) => main.scrollTop)).toBe(0);
});

test('switches between bike map and plain map and explains the lines', async ({ page, open }) => {
  await open();
  await page.getByRole('button', { name: 'Karte wählen' }).click();
  const sheet = page.getByRole('dialog', { name: 'Karte wählen' });
  await expect(sheet.getByRole('region', { name: 'Legende' })).toContainText('Schotter');
  await sheet.getByRole('radio', { name: 'Karte', exact: true }).check();
  await expect(sheet.getByRole('region', { name: 'Legende' })).toHaveCount(0);
  await mapReady(page);
  await page.reload();
  await page.getByRole('button', { name: 'Karte wählen' }).click();
  await expect(page.getByRole('radio', { name: 'Karte', exact: true })).toBeChecked();
});

test('asks before satellite images are loaded from another provider', async ({ page, open, requests }) => {
  await page.route('https://tiles.maps.eox.at/**', (route) => route.fulfill({ status: 404 }));
  await open();
  await page.getByRole('button', { name: 'Karte wählen' }).click();
  await page.getByRole('radio', { name: 'Satellit' }).check();
  await expect(page.getByText('EOX sieht dabei deine Internetadresse')).toBeVisible();
  expect(requests.filter(({ url }) => url.hostname !== '127.0.0.1' && url.protocol.startsWith('http'))).toEqual([]);
});

test('says what to do when the map cannot be loaded', async ({ page, server }) => {
  let broken = true;
  await page.route('**/data/manifest.json', (route) => (broken ? route.abort() : route.continue()));
  await page.goto(`http://127.0.0.1:${server.port}/`);
  await expect(page.getByRole('alert')).toContainText('Prüfe deine Internetverbindung');
  broken = false;
  await page.getByRole('button', { name: 'Erneut versuchen' }).click();
  await expect(page.getByRole('button', { name: 'Karte wählen' })).toBeVisible();
});
