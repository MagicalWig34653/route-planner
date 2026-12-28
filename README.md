# route-planner

A route planner for road and gravel cyclists in the EU. Working title, in early development, not ready to use.
Planning without an account is free and stays free.

The idea: planning works **without an account and without a server that calculates**. The browser loads only the
pieces of map, road network and place names it needs and does the rest on its own.

## What is here

| Folder | Purpose |
|---|---|
| `app` | The planner itself: a web app (Svelte 5, MapLibre) that runs in the browser |
| `crates/router-wasm` | Routing engine for the browser: [brouter-rust](https://github.com/jb381/brouter-rust) compiled to WebAssembly, loading only parts of the road network files |
| `crates/server` | The service: hands out the app and the map files, keeps links for bike computers and manages accounts: passkeys, passwords with a second factor, invitations, moving to another domain |
| `bench` | Measures routing and place search in a real, slowed-down browser |
| `tools/map` | Builds the bike map of the EU as PMTiles, block by block, so it fits on a small disk |
| `tools/search` | Builds place search files that work without a server |
| `tools/data` | Lays out the built files for the app and cuts the small test area |
| `tools/elevation` | Compares ascent from several height sources with published values |

Results: [docs/measurements/stage-0.md](docs/measurements/stage-0.md). Decisions (in German):
[docs/entscheidungen.md](docs/entscheidungen.md).

## Run the app

```sh
cd app && npm ci && npm run build:router && npm run build && npm run serve   # http://127.0.0.1:8090, small test area around Wernigerode
```

`build:router` needs wasm-bindgen 0.2.131 and the target `wasm32-unknown-unknown`. With your own data (see [Repeat it](docs/measurements/stage-0.md#repeat-it)): `python3 tools/data/assemble.py <folder>`, then
`DATA=<folder> npm run serve`. For changes to the app, `npm run dev` next to it.

Addresses the app asks for, all plain files with byte ranges: `/data/manifest.json`, `/data/map/*.pmtiles`, `/data/roads/*.rd5`,
`/data/terrain/terrain.pmtiles`, `/data/search/*.idx.gz`.

## Run the tests

```sh
python3 -m venv .venv && .venv/bin/pip install -r tools/requirements.txt
.venv/bin/python -m unittest discover -s tests
(cd app && npm run build:router && npm run check && npm test && npm run build && npm run test:e2e)
cargo test --release -p router-wasm
cargo test -p route-planner                       # needs MariaDB, see crates/server/tests/common/mod.rs
```

The measurements need large downloads, see [docs/measurements/stage-0.md](docs/measurements/stage-0.md#repeat-it).

## Data and licences

- Code: [AGPL-3.0](LICENSE)
- Map, road network and place names: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, ODbL
- Road network files and routing profiles: [BRouter](https://github.com/abrensch/brouter), MIT, see
  `crates/router-wasm/profiles/LICENSE-brouter.txt`
- Heights in the app and in `app/tests/data`: [Mapterhorn](https://mapterhorn.com/attribution/) and its national sources
- Map labels: [Noto Sans](https://github.com/notofonts/latin-greek-cyrillic), SIL Open Font License 1.1, see `app/public/fonts/OFL.txt`
- Satellite view: [Sentinel-2 cloudless](https://cloudless.eox.at) by EOX, CC BY-NC-SA 4.0, loaded from EOX only after asking
