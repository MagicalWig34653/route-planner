# route-planner

A free route planner for road and gravel cyclists in the EU. Working title, in early development: so far there are
only the tools that measure whether the plan holds. Nothing here is ready to use.

The idea: planning works **without an account and without a server that calculates**. The browser loads only the
pieces of map, road network and place names it needs and does the rest on its own.

## What is here

| Folder | Purpose |
|---|---|
| `crates/router-wasm` | Routing engine for the browser: [brouter-rust](https://github.com/jb381/brouter-rust) compiled to WebAssembly, loading only parts of the road network files |
| `crates/server` | The service: hands out the app and the map files, keeps links for bike computers and manages accounts: passkeys, passwords with a second factor, invitations, moving to another domain |
| `bench` | Measures routing and place search in a real, slowed-down browser |
| `tools/map` | Builds the bike map of the EU as PMTiles, block by block, so it fits on a small disk |
| `tools/search` | Builds place search files that work without a server |
| `tools/elevation` | Compares ascent from several height sources with published values |

Results: [docs/measurements/stage-0.md](docs/measurements/stage-0.md). Decisions (in German):
[docs/entscheidungen.md](docs/entscheidungen.md).

## Run the tests

```sh
python3 -m venv .venv && .venv/bin/pip install -r tools/requirements.txt
.venv/bin/python -m unittest discover -s tests
cargo test --release -p router-wasm
cargo test -p route-planner                       # needs MariaDB, see crates/server/tests/common/mod.rs
cd bench && npm ci && npm run build && npm test   # needs wasm-bindgen 0.2.131 and the wasm32-unknown-unknown target
```

The measurements need large downloads, see [docs/measurements/stage-0.md](docs/measurements/stage-0.md#repeat-it).

## Data and licences

- Code: [AGPL-3.0](LICENSE)
- Map, road network and place names: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, ODbL
- Road network files and routing profiles: [BRouter](https://github.com/abrensch/brouter), MIT, see
  `crates/router-wasm/profiles/LICENSE-brouter.txt`
- Heights: [Mapterhorn](https://mapterhorn.com/attribution/) and its national sources
