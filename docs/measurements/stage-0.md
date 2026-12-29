# Stage 0: measuring up front

Measured on 28 December 2026. Question: does a bike route planner for the EU work when nobody but the browser
calculates, and how much storage does it need?

**Answer: yes.** The browser calculates routes up to about 50 km between two points in about a second on a
mid-range phone. Everything a server has to store is 15.4 GB of plain files.

## In short

| Question | Result |
|---|---|
| Storage for the whole EU | 15.4 GB (table below) |
| Route in the browser, up to 50 km between two points | 0.1 to 0.9 s typical, 9 out of 10 within 1.7 s, slowest 3.9 s |
| When a server should calculate | From **50 km between two points** (about 35 km as the crow flies), only for people with an account |
| Place search without a server | 10 ms typical, below 50 ms at worst; 4 MB once, then up to 1.2 MB per region |
| Ascent | Ötztaler Radmarathon 5,506 m, published 5,500 m; 1.0 % off laser data in the median of 27 routes |

"Mid-range phone" is an assumption: Chromium on an Apple M4 Pro, slowed down four times. No real phone was tested.

## Storage

EU-27, OpenStreetMap extracts of 28 December 2026.

| Files | Size |
|---|---|
| Map: roads, paths, cycle routes, places (zoom 6 to 14) | 8.64 GB |
| Map: land cover (to zoom 11) | 0.67 GB |
| Map: sea and overview | 0.08 GB |
| Road network for routing | 2.97 GB |
| Terrain heights to zoom 11 | 2.9 GB |
| Place search, 715 regional files plus one for all places | 0.11 GB |
| **Together** | **15.4 GB** |

The map was built completely, in 84 blocks; 10 of them contain only sea. The road network size is the sum of the 60
published files that touch the EU; the terrain size comes from an extract of the published file (measured without downloading it). Both also cover
parts of neighbouring countries.

- 31 small blocks at the edge were built with an earlier map definition that still contained municipal borders (0.07 GB
  together, slightly too large). The next full build removes that.

- Terrain at other depths: zoom 10 1.0 GB, zoom 12 12 GB.
- Not included: the Canary Islands, Madeira, the Azores and the overseas regions of France.
- Building needs one block at a time. The largest intermediate step fits into about 50 GB of free disk.

## Routing in the browser

[brouter-rust](https://github.com/jb381/brouter-rust) as WebAssembly (0.5 MB), 240 random routes in the Alps,
in German uplands and in the dense Rhine/Ruhr/Netherlands area, road and gravel profile. Loading is not part of these times.

| Route length | Routes | No throttling, median | 4x slower: median | 9 of 10 within | slowest | 6x slower: median |
|---|---|---|---|---|---|---|
| 0 to 15 km | 40 | 0.02 s | 0.1 s | 0.4 s | 0.7 s | 0.1 s |
| 15 to 30 km | 34 | 0.08 s | 0.4 s | 1.0 s | 1.7 s | 0.6 s |
| 30 to 50 km | 32 | 0.19 s | 0.9 s | 1.7 s | 3.9 s | 1.3 s |
| 50 to 75 km | 25 | 0.42 s | 1.8 s | 5.0 s | 8.1 s | 2.9 s |
| 75 to 100 km | 18 | 0.65 s | 2.8 s | 10.8 s | 16.7 s | 4.3 s |
| 100 to 150 km | 30 | 1.57 s | 7.7 s | 19.0 s | 26.2 s | 12.1 s |
| 150 to 250 km | 53 | 3.28 s | 15.6 s | 36.1 s | 69.7 s | 25.0 s |
| over 250 km | 8 | 5.59 s | 26.7 s | 41.7 s | 41.7 s | 42.1 s |

By beeline and bike:

| Bike, beeline | Routes | No throttling, median | 4x slower: median | 9 of 10 within | slowest | 6x slower: median |
|---|---|---|---|---|---|---|
| road, 5 km | 15 | 0.02 s | 0.1 s | 0.3 s | 0.3 s | 0.1 s |
| road, 10 km | 15 | 0.03 s | 0.1 s | 0.5 s | 1.0 s | 0.2 s |
| road, 20 km | 15 | 0.11 s | 0.5 s | 1.7 s | 3.1 s | 0.7 s |
| road, 30 km | 15 | 0.20 s | 0.9 s | 3.3 s | 4.2 s | 1.4 s |
| road, 50 km | 15 | 0.41 s | 1.8 s | 8.0 s | 8.1 s | 2.7 s |
| road, 80 km | 15 | 1.08 s | 4.6 s | 12.6 s | 15.6 s | 7.9 s |
| road, 120 km | 15 | 1.79 s | 9.4 s | 19.0 s | 31.1 s | 14.7 s |
| road, 160 km | 15 | 3.51 s | 17.5 s | 30.6 s | 41.7 s | 26.1 s |
| gravel, 5 km | 15 | 0.02 s | 0.1 s | 0.5 s | 2.2 s | 0.1 s |
| gravel, 10 km | 15 | 0.03 s | 0.1 s | 0.7 s | 0.9 s | 0.2 s |
| gravel, 20 km | 15 | 0.12 s | 0.5 s | 2.6 s | 13.8 s | 0.8 s |
| gravel, 30 km | 15 | 0.25 s | 1.2 s | 4.0 s | 8.9 s | 1.8 s |
| gravel, 50 km | 15 | 0.60 s | 2.7 s | 13.4 s | 16.7 s | 4.2 s |
| gravel, 80 km | 15 | 1.72 s | 9.4 s | 19.9 s | 26.2 s | 13.8 s |
| gravel, 120 km | 15 | 4.51 s | 22.0 s | 32.0 s | 36.1 s | 37.6 s |
| gravel, 160 km | 15 | 6.72 s | 34.6 s | 62.1 s | 69.7 s | 55.0 s |

The WebAssembly version is about 1.2 times slower than the same code compiled for the machine. Moving it into a
worker does not change the time, but keeps the page responsive.

**The limit.** Below 50 km waiting is short even in bad cases. Between 50 and 75 km one route in
ten takes more than 5 seconds (slowest 8.1), between 100 and 150 km more than 19 seconds. The app does not know the length beforehand, so it decides
by the beeline: 35 km (route length divided by beeline is 1.43 in the median). That is only an approximation: 14 of the 120
measured routes with a beeline below 35 km turned out 54 to 225 km long, all in the Alps, and stay in the browser even with an account. The slowest of
them took 13.8 s. It applies to each pair of neighbouring points,
not to the whole tour: a 200 km tour with a point every 30 km stays in the browser. Without an account the browser
always calculates, long legs just take longer.

### Loading the road network

First route on a fresh page, nothing cached. The browser loads only blocks of 32 KB in an ellipse around both points.

Time until the first route appears, loading and calculating together, shortest to longest measured:

| Beeline | Data | Good connection (20 Mbit/s, 50 ms) | Poor connection (1 Mbit/s, 400 ms) |
|---|---|---|---|
| 5 km | 0.3 to 1.2 MB | 0.6 to 1.4 s | 5.5 to 13.6 s |
| 10 km | 0.6 to 2.1 MB | 0.7 to 3.2 s | 8.0 to 23.7 s |
| 20 km | 1.1 to 4.9 MB | 1.1 to 5.2 s | 16.0 to 42.7 s |
| 50 km | 3.9 to 8.4 MB | 3.3 to 14.4 s | not measured |

Eight routes per row on the good connection, six on the poor one, so read them as orders of magnitude. The app should load the visible region
before the first point is set.

## Place search

One file with all places of the EU plus one file per zoom-8 tile (roughly 100 km) with streets and destinations.
Files are name lists sorted by importance; the browser searches the text directly.

| | Compressed size |
|---|---|
| All places of the EU, 314,635 names | 4.0 MB |
| One region, median of all 715 | 0.06 MB |
| One region, 9 out of 10 below | 0.44 MB |
| Largest region | 1.2 MB |

Measured with four times throttling between Cologne and Kassel, places of the whole EU loaded: preparing takes 0.7 s for the
file with all places and 0.1 to 0.2 s per region, a query 7 to 42 ms in the median and 47 ms at worst. The place file has to be
prepared in a worker, otherwise the page freezes for that time. All nine test queries, among them "Koeln", "Bahnhofstr Siegen" and
"Friedrich-Ebert-Straße Kassel", found the right entry in first or second place.
All files that touch the visible map must be loaded, otherwise places just across a tile edge are missing.
Not supported: typos and house numbers. Big cities are still described by a small neighbour ("Köln, Hürth"); the app should show
the state or country instead.

## Ascent

Terrain heights every 20 m along the route, light smoothing, changes below 5 m do not count. Where road and
terrain differ by more than 20 m (tunnels, bridges), the height from the road network counts.

| Route | Published | Measured |
|---|---|---|
| Ötztaler Radmarathon, 227 km | 5,500 m | 5,506 m |
| Stelvio from Prato, 25 km | 1,808 m | 1,850 m |
| Jaufenpass from Sterzing, 19 km | 1,130 m | 1,159 m |
| Timmelsjoch from St. Leonhard, 30 km | 1,724 to 1,820 m | 1,900 m |
| Sellaronda, 52 km | 1,650 m | 1,707 m |

Against laser scans on 27 ordinary routes, the result is 1.0 % off in the median. On the 22 routes with at least 50 m of
ascent it is at worst 11 % too low or 9 % too high. The other 5 are nearly flat; there a few metres are a large share: at worst
35 m instead of 46 m (24 % too low) and 46 m instead of 40 m (15 % too high). Heights from the road
network alone are up to 41 % too low (27 m instead of 46 m, 70 m instead of 110 m). Terrain alone counts the mountain
above a tunnel: 2,149 m on the Timmelsjoch.

## Known gaps

- No real phone and no real network were measured, only a throttled browser.
- The road network files from brouter.de contain no tunnel or bridge tags. Tunnels are only recognised by height.
- The road network files are the published ones. Building them ourselves was not tried.

## Repeat it

Downloads and results need about 60 GB. Set `ROUTE_PLANNER_DATA` to a folder on a disk with enough space.

1. Map: download the Geofabrik extracts listed in `tools/map/countries.txt` to `$ROUTE_PLANNER_DATA/pbf`, then
   `tools/map/build_map.py split <country> ...`, `overview`, `ocean` and `build`.
2. Search: `tools/search/build_all.sh`, then `node bench/search.mjs bench/queries.json`.
3. Routing: download the `rd5` files from brouter.de to `$ROUTE_PLANNER_DATA/rd5`, `npm ci && npm run build:router` in `app`, `npm ci` in `bench`, then
   `node routing.mjs <region> <road|gravel> 5`, `node loading.mjs <region> <slow|good> 32768 1.4 2` and `python3 summary.py <results>`.
4. Ascent: `cargo run --release --example route`, then `tools/elevation/compare.py < routes.jsonl`.
