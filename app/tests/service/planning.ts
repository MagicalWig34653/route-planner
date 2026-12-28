// Planning on the map around Wernigerode, as a starting point for tests of what comes after.
import type { Page } from '@playwright/test';
import { expect } from './service';

type Place = [lon: number, lat: number];
/** All places are on a phone's map, clear of the buttons and the panel. */
export const RAILWAY: Place = [10.7905, 51.8425], REDDEBER: Place = [10.7825, 51.876], SILSTEDT: Place = [10.83, 51.86];

export async function openMap(page: Page, url: string) {
  await page.addInitScript(() => localStorage.getItem('map-view') ?? localStorage.setItem('map-view', '[10.79,51.835,11]'));
  await page.goto(url);
  await expect(page.locator('[data-map=ready] canvas[aria-label*="setzt einen Punkt"]')).toBeAttached({ timeout: 30_000 });
}

export async function plan(page: Page, ...places: Place[]) {
  for (const [lon, lat] of places) {
    const [west, north, zoom] = await page.evaluate(() => JSON.parse(localStorage.getItem('map-view')!) as [number, number, number]);
    const size = 512 * 2 ** zoom, box = (await page.locator('[data-map]').boundingBox())!;
    const mercator = (a: number) => (1 - Math.asinh(Math.tan((a * Math.PI) / 180)) / Math.PI) / 2;
    const count = await page.locator('.route-point').count();
    await page.mouse.click(box.x + box.width / 2 + ((lon - west) / 360) * size, box.y + box.height / 2 + (mercator(lat) - mercator(north)) * size);
    await expect(page.locator('.route-point')).toHaveCount(count + 1);
  }
  await finished(page);
}
export const finished = (page: Page) => expect(page.getByRole('group', { name: 'Deine Strecke' })).toContainText('bergauf', { timeout: 20_000 });
