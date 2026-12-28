// Measures place search on a slowed-down page: node search.mjs <queries.json>
// queries.json: [{ "center": [lon, lat], "text": "Hauptstr Kassel", "expect": "Hauptstraße" }]
// Every text is typed letter by letter, like a person would.
import { readFileSync } from 'node:fs';
import { chromium } from 'playwright-core';
import { startServer } from './server.mjs';

/** Search file of the map tile (zoom 8) a place lies in. */
function regionOf([lon, lat]) {
  const y = (1 - Math.asinh(Math.tan((lat * Math.PI) / 180)) / Math.PI) / 2;
  return `8-${Math.floor(((lon + 180) / 360) * 256)}-${Math.floor(y * 256)}`;
}

const queries = JSON.parse(readFileSync(process.argv[2], 'utf8')).map((query) => ({ ...query, region: regionOf(query.center) }));
const server = await startServer({ mounts: { '/': new URL('./public/', import.meta.url).pathname, '/workers/': new URL('../app/src/workers/', import.meta.url).pathname, '/search/': `${process.env.ROUTE_PLANNER_DATA}/out/search/` } });
const browser = await chromium.launch({ executablePath: process.env.CHROMIUM });
for (const rate of [1, 4, 6]) {
  const page = await browser.newPage();
  await page.goto(`http://127.0.0.1:${server.port}/search.html`);
  await page.waitForFunction(() => window.bench);
  const devtools = await page.context().newCDPSession(page);
  await devtools.send('Emulation.setCPUThrottlingRate', { rate });
  for (const name of ['places', ...new Set(queries.map((q) => q.region))])
    console.log(JSON.stringify({ rate, load: name, ...(await page.evaluate((n) => window.bench.load(n), name)) }));
  for (const { region, center, text, expect } of queries) {
    const times = [];
    let last;
    for (let length = 2; length <= text.length; length++) {
      last = await page.evaluate((a) => window.bench.find(...a), [region, text.slice(0, length), center]);
      times.push(last.ms);
    }
    times.sort((a, b) => a - b);
    const place = last.hits.findIndex((hit) => hit.name === expect) + 1;
    console.log(JSON.stringify({ rate, text, median_ms: times[times.length >> 1], max_ms: times.at(-1), expect, position: place, first: last.hits[0] && [last.hits[0].name, last.hits[0].near, last.hits[0].town].filter(Boolean).join(', ') }));
  }
  await page.close();
}
await browser.close();
server.close();
