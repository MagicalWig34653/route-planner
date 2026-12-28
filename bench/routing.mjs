// Measures routing in a real browser: node routing.mjs <region> <bike> [routes per distance]
// Writes one JSON line per route to stdout. Data is loaded unthrottled first, then the
// same route is calculated again on the throttled page, so loading and calculating
// are measured separately.
import { chromium } from 'playwright-core';
import { DISTANCES_KM, randomPair, randomSource, REGIONS } from './routes.mjs';
import { startServer } from './server.mjs';

const [region, bike, count = '5'] = process.argv.slice(2);
const RATES = [1, 4, 6];
const server = await startServer({ mounts: { '/': new URL('./public/', import.meta.url).pathname, '/workers/': new URL('../app/src/workers/', import.meta.url).pathname, '/roads/': `${process.env.ROUTE_PLANNER_DATA}/rd5/` } });
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
const page = await browser.newPage();
await page.goto(`http://127.0.0.1:${server.port}/`);
await page.waitForFunction(() => window.router);
const devtools = await page.context().newCDPSession(page);
const plan = (args) => page.evaluate(async (a) => {
  const { coordinates, ...rest } = await window.router.plan(a);
  return { ...rest, points_on_line: coordinates.length };
}, args);
const random = randomSource(20261228);

for (const km of DISTANCES_KM) {
  for (let done = 0, tries = 0; done < Number(count) && tries < 40; tries++) {
    const points = randomPair(random, REGIONS[region], km);
    let first;
    try {
      first = await plan({ points, bike, reach: { stretch: 1.4, marginKm: 2 } });
    } catch (error) {
      if (!done && tries > 30) console.error(region, bike, km, error.message);
      continue; // random points far from any road, or in a lake
    }
    const row = { region, bike, km, points, distance_m: first.distance_m, ascent_m: first.ascent_m, bytes: first.bytes, requests: first.requests, late_requests: first.late_requests };
    for (const rate of RATES) {
      await devtools.send('Emulation.setCPUThrottlingRate', { rate });
      row[`ms_x${rate}`] = Math.round((await plan({ points, bike })).route_ms);
      row[`calibration_x${rate}`] = Math.round((await page.evaluate(() => window.router.calibrate())).ms);
    }
    await devtools.send('Emulation.setCPUThrottlingRate', { rate: 1 });
    console.log(JSON.stringify(row));
    done++;
  }
}
await browser.close();
server.close();
