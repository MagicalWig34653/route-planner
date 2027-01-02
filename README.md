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
| `crates/server` | The service: hands out the app and the map files, keeps links for bike computers, manages accounts (passkeys, passwords with a second factor, invitations, moving to another domain) and their saved routes, and lets assistants in over MCP |
| `bench` | Measures routing and place search in a real, slowed-down browser |
| `tools/map` | Builds the bike map of the EU as PMTiles, block by block, so it fits on a small disk |
| `tools/search` | Builds place search files that work without a server |
| `tools/data` | Lays out the built files for the app and cuts the small test area |
| `tools/elevation` | Compares ascent from several height sources with published values |

Without an account the planner sets, moves and deletes points, keeps or reverses single legs, draws by hand, opens and
downloads GPX, shows surface, heights, big roads and ways out, and searches places. Nothing of that reaches the server;
only a link for a bike computer stores the route there, for 30 days.

## Feedback

People with an account can send feedback from inside the app; each message becomes a card in a
[Todolino](https://github.com/MagicalWig34653/todo) project. The person sees beforehand what goes along (name, page,
version, and unless switched off device and screen), never places or training data. An admin connects it once under
"Server verwalten" → "Rückmeldungen": enter the address of your Todolino, allow access there, pick one project. Without
that the app offers no feedback. Assistants can send it too (`feedback_send`), after the person agreed.

## Training

A calendar for people who train without a coach: a week or a month, workouts made of steps (how long, how hard, repeated how
often), your own templates and six ready-made ones. Workouts can be moved, copied (also a whole week) and given one of your
routes. Load is minutes times zone, from 1 (very easy) to 5 (hard); no heart rate or power meter needed. Assistants can read
and change the plan too.

## Riding together

- **Invite by link, no account needed.** Somebody with an account saves a route and hands out a link, optionally with a
  second, shorter length. Whoever opens it says their name and where they start; the start stays on their device. The app
  finds stations and town centres along the course, routes the way there on the device, and sends only the name and the
  distance along the course. Everybody sees meeting points and times, never a start. The ride keeps its own copy of the
  course, by default without the first and last 500 m, and is deleted 14 days after its day.
- **Plan one route together.** Both need an account. Changes are merged every few seconds; the owner can end it.
- **Without network.** Saved routes and joined rides open in airplane mode with line, figures and the map along the way
  (a service worker and IndexedDB; HTTPS or localhost).

Results: [docs/measurements/stage-0.md](docs/measurements/stage-0.md). Decisions (in German):
[docs/entscheidungen.md](docs/entscheidungen.md). Security review of sign-in and rights (in German):
[docs/sicherheitspruefung.md](docs/sicherheitspruefung.md).

## Groups

People with an account can found a group. Somebody joins at once, after a leader agreed, or only through an invitation
link; whoever is outside sees name, description and number of members, nothing else. Members propose one of their routes
from a meeting point; a leader approves it or gives it back with a reason, and only then the group sees it. The group gets
a copy from the meeting point on, without the surroundings of where the route starts and ends. Leaders sort tours into
folders of the group. Assistants can do all of it with the rights of the account, and ask before they approve, delete or
let somebody in.

## Run the app

```sh
cd app && npm ci && npm run build:router && npm run build && npm run serve   # http://127.0.0.1:8090, small test area around Wernigerode
```

`build:router` needs wasm-bindgen 0.2.131 and the target `wasm32-unknown-unknown`. With your own data (see [Repeat it](docs/measurements/stage-0.md#repeat-it)): `python3 tools/data/assemble.py <folder>`, then
`DATA=<folder> npm run serve`. For changes to the app, `npm run dev` next to it.

Addresses the app asks for, all plain files with byte ranges: `/data/manifest.json`, `/data/map/*.pmtiles`, `/data/roads/*.rd5`,
`/data/terrain/terrain.pmtiles`, `/data/search/*.idx.gz`.

## Find a round

"Runde finden" proposes rounds from where you are: in your own words ("2 Stunden mit Kaffee") or with time and stop
chosen by hand. The server plans them with the same route calculator as the app, so it needs an account. The AI only
reads the wish; every figure comes from the calculator, and a fixed check drops rounds the bike cannot ride, that
double back too much or do not fit the time. Without `ROUTE_PLANNER_AI_KEY` a stand-in answers
(see [docs/BETRIEB.md](docs/BETRIEB.md)).

## Run your own server

A server checks out the branch [`deploy`](https://github.com/MagicalWig34653/route-planner/tree/deploy): operating
files only, kept in step with `main` by CI. The image `ghcr.io/magicalwig34653/route-planner` is built for linux/amd64
and linux/arm64, tagged with the short commit and `latest`; a GitHub release also tags its image `stable`. You need git, a domain and a reverse proxy with HTTPS
([example for nginx](deploy/proxy/nginx.conf.example)). The scripts speak German.

```sh
git clone --depth 1 --single-branch -b deploy https://github.com/MagicalWig34653/route-planner.git
cd route-planner
```

`setup.sh` asks whether to follow every tested state of `main` (`--channel rolling`, the default) or releases only
(`--channel stable`, refused as long as there is none). Change it with `settings.sh --set ROUTE_PLANNER_CHANNEL=…`.

**Installed from a clone of `main` before?** That server built the image itself. Run `deploy/compose/update.sh` as
usual, then switch the folder to `deploy` once, so the scripts keep updating (`.env`, `data/` and `backups/` stay):

```sh
git remote set-branches origin deploy
git fetch --depth 1 origin deploy
git checkout -B deploy origin/deploy
```

### With Docker Compose

One server, with its own MariaDB.

```sh
deploy/compose/setup.sh --public-url https://routes.example.org
```

At the end it shows a link. Whoever opens it becomes the first admin, with a passkey.

### With Docker Swarm

On a swarm manager, with a MariaDB you already run (an empty database and a user for it). The database password and the
data key become Docker secrets.

```sh
deploy/swarm/setup.sh --public-url https://routes.example.org --db-host db.example.org
```

Give it a subdomain of its own with HTTPS, also next to other services: passkeys need it and belong to that name.

The port is published on the node itself; close it to the outside with a firewall. Details, the SQL for the database and
the data key: [README of the branch `deploy`](deploy/branch/README.md).

### Afterwards

Mails, S3 storage, registration and moving to another domain are settings in the app. Map files belong into `data/`
(see `tools/data/assemble.py`), or into S3.

| Command (`swarm` instead of `compose` for Swarm) | Purpose |
|---|---|
| `deploy/compose/update.sh` | Newest scripts and the newest version of your channel; checks it and backs up the database first. `--rollback` goes back, `--dry-run` only checks, `--tag` takes a version, `--redeploy` restarts with `.env`, `--yes` does not ask |
| `deploy/compose/settings.sh` | Address, port, map folder, cache, room per account, trusted proxies, stable or rolling, AI key (`--ai-key-file`) and model; for Swarm also the database |
| `deploy/compose/admin.sh` | New link for the first admin, or with `--email` for an admin who lost every passkey |
| `deploy/compose/healthcheck.sh` | Whether everything runs |
| `deploy/compose/backup.sh`, `restore.sh` | Database. Swarm: `scripts/backup-db.sh`, `scripts/restore-db.sh`. Keep the data key apart from the backups |

Operating notes (in German): [docs/BETRIEB.md](docs/BETRIEB.md).

### Say who runs it

Under "Server verwalten" → "Angaben zum Betreiber" an admin enters who runs the server, who hosts it and how long logs
and backups are kept. Everybody can read the finished page, "Betreiber und Datenschutz", also without an account; what is
still empty is listed for admins. "Über diese App" shows version, licence, source and where the map data comes from; run
a changed version, enter the address of its source there.

### Connect an assistant

Claude, ChatGPT and other programs that speak MCP over HTTP can look at your routes, sort them, plan new ones, share a route
for planning together, arrange rides, plan your training and find rounds for a wish (the same search as "Runde finden" in the app, with the
same monthly limit). Give them the
address `https://routes.example.org/mcp`. They open a page of your server where you choose what they may do; under "Konto" you
end it again. Assistants never see passwords, passkeys or keys, and nobody's routes but yours.

`scripts/deploy-smoke.sh` (Compose) and `scripts/swarm-smoke.sh` (a throwaway swarm) go through installation, settings,
update, way back and restore in a temporary folder.

## Run the tests

```sh
python3 -m venv .venv && .venv/bin/pip install -r tools/requirements.txt
.venv/bin/python -m unittest discover -s tests
(cd app && npm run build:router && npm run check && npm test && npm run build && npm run test:e2e)
cargo build -p route-planner && (cd app && npm run test:service)   # same services as the server tests below
cargo test --release -p router-wasm
cargo test -p route-planner                       # needs MariaDB and an S3 service, see crates/server/tests/common/mod.rs and s3.rs
```

The measurements need large downloads, see [docs/measurements/stage-0.md](docs/measurements/stage-0.md#repeat-it).

## Data and licences

The image brings the license texts of everything in it: `/licenses.html`, linked in the app on the page "Über diese App".
`tools/licenses/collect.py` writes the page while the image is built and fails when a package has no text;
for a package that ships none, check one in as `tools/licenses/texts/<name>.txt`.

- Code: [AGPL-3.0](LICENSE)
- Map, road network and place names: © [OpenStreetMap](https://www.openstreetmap.org/copyright) contributors, ODbL
- Road network files and routing profiles: [BRouter](https://github.com/abrensch/brouter), MIT, see
  `crates/router-wasm/profiles/LICENSE-brouter.txt`
- Heights in the app and in `app/tests/data`: [Mapterhorn](https://mapterhorn.com/attribution/) and its national sources
- Map labels: [Noto Sans](https://github.com/notofonts/latin-greek-cyrillic), SIL Open Font License 1.1, see `app/public/fonts/OFL.txt`
- Countries of sign-ins: [IP Geolocation by DB-IP](https://db-ip.com), CC BY 4.0, looked up on the server itself
- Satellite view: [Sentinel-2 cloudless](https://cloudless.eox.at) by EOX, CC BY-NC-SA 4.0, loaded from EOX only after asking
