// Measures the first route on a fresh page: node loading.mjs <region> <network> <block bytes> <stretch> <margin km> [distances] [count]
// network: none, slow (400 ms, 1 Mbit/s) or good (50 ms, 20 Mbit/s). The page runs four times
// slower, roughly a mid-range phone. Nothing is cached between routes.
import { chromium } from 'playwright-core';
import { randomPair, randomSource, REGIONS } from './routes.mjs';
import { startServer } from './server.mjs';

const [region, network, block, stretch, margin, distances = '5,10,20,50', count = '4'] = process.argv.slice(2);
const NETWORKS = { none: {}, slow: { latencyMs: 400, bitsPerSecond: 1e6 }, good: { latencyMs: 50, bitsPerSecond: 20e6 } };
const roads = { '/roads/': `${process.env.ROUTE_PLANNER_DATA}/rd5/` };
const app = { '/': new URL('./public/', import.meta.url).pathname, '/workers/': new URL('../app/src/workers/', import.meta.url).pathname };
const server = await startServer({ mounts: { ...app, ...roads } });
const net = NETWORKS[network];
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const random = randomSource(7);

for (const km of distances.split(',').map(Number)) {
  for (let done = 0, tries = 0; done < Number(count) && tries < 30; tries++) {
    const points = randomPair(random, REGIONS[region], km);
    const page = await browser.newPage();
    await page.goto(`http://127.0.0.1:${server.port}/?block=${block}`);
    await page.waitForFunction(() => window.router);
    await page.evaluate(() => window.router.ready);
    server.setNetwork(net); // the app itself is already there, only road data comes over the slow line
    const devtools = await page.context().newCDPSession(page);
    await devtools.send('Emulation.setCPUThrottlingRate', { rate: 4 });
    try {
      const { coordinates, ...row } = await page.evaluate((a) => window.router.plan(a), { points, bike: 'road', reach: { stretch: Number(stretch), marginKm: Number(margin) } });
      console.log(JSON.stringify({ region, network, block: Number(block), stretch: Number(stretch), margin: Number(margin), km, ...row }));
      done++;
    } catch { /* random points far from any road */ }
    server.setNetwork({});
    await page.close();
  }
}
await browser.close();
server.close();
