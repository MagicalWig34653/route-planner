// Every test gets its own server with the test data around Wernigerode.
import { test as base, expect, type Page } from '@playwright/test';
import { startAppServer } from '../server/server.mjs';

export { expect };

interface Fixtures { server: Awaited<ReturnType<typeof startAppServer>>; open: (options?: { view?: [number, number, number]; path?: string }) => Promise<void>; requests: { method: string; url: URL; body: string | null }[] }

export const WERNIGERODE: [number, number, number] = [10.79, 51.862, 12];

export const test = base.extend<Fixtures>({
  server: async ({}, use: (server: Fixtures['server']) => Promise<void>) => {
    const server = await startAppServer();
    await use(server);
    server.close();
  },
  /** Everything the page asked for, workers included. */
  requests: async ({ context }, use: (seen: Fixtures['requests']) => Promise<void>) => {
    const seen: Fixtures['requests'] = [];
    context.on('request', (request) => seen.push({ method: request.method(), url: new URL(request.url()), body: request.postData() }));
    await use(seen);
  },
  open: async ({ page, server }, use) => {
    const problems: string[] = [];
    page.on('pageerror', (error) => problems.push(error.message));
    page.on('console', (message) => message.type() === 'error' && problems.push(message.text()));
    await use(async ({ view = WERNIGERODE, path = '/' } = {}) => {
      await page.addInitScript((v) => localStorage.getItem('map-view') ?? localStorage.setItem('map-view', JSON.stringify(v)), view);
      await page.goto(`http://127.0.0.1:${server.port}${path}`);
      await mapReady(page);
    });
    expect(problems).toEqual([]);
  },
});

/** Waits until the map has drawn everything it knows and takes taps. */
export async function mapReady(page: Page) {
  await expect(page.locator('[data-map=ready] canvas[aria-label*="setzt einen Punkt"]')).toBeAttached({ timeout: 30_000 });
}
