# route-planner: branch `deploy`

What a server needs to run route-planner, generated from `main` (`.github/workflows/deploy-branch.yml`). Do not develop
here. The source code, under AGPL-3.0 (`LICENSE`), is on
[`main`](https://github.com/MagicalWig34653/route-planner/tree/main).

The image `ghcr.io/magicalwig34653/route-planner` is built for linux/amd64 and linux/arm64. The scripts speak German.
You need git, a domain and a reverse proxy with HTTPS on the server
(example for nginx: `deploy/proxy/nginx.conf.example`), and one of the two ways below.

```sh
git clone --depth 1 --single-branch -b deploy https://github.com/MagicalWig34653/route-planner.git
cd route-planner
```

## With Docker Compose

One server, with its own MariaDB.

```sh
deploy/compose/setup.sh --public-url https://routes.example.org
```

It writes `.env` with generated secrets, starts the service on `127.0.0.1:8080` and shows a link. Whoever opens it
becomes the first admin, with a passkey.

## With Docker Swarm

Run on a swarm manager. You bring a MariaDB (tested with the current LTS) with an empty database and a user for it:

```sql
CREATE DATABASE route_planner CHARACTER SET utf8mb4 COLLATE utf8mb4_unicode_ci;
CREATE USER 'route_planner'@'%' IDENTIFIED BY 'a long password';
GRANT ALL PRIVILEGES ON route_planner.* TO 'route_planner'@'%';
```

Set `max_allowed_packet=64M` on the database server: pictures of routes are up to 16 MB in one row.
The connection is encrypted if the database server offers TLS, but its certificate is not checked: keep the database in
a private network.

Give it a name of its own, also on a swarm that already serves other things, for example `routes.example.org`:

1. Point the DNS name at your reverse proxy.
2. Let the proxy serve that name with a certificate and pass it on to port 8080 of the node, as in
   `deploy/proxy/nginx.conf.example`.
3. Use it as `--public-url`.

It has to be HTTPS: everybody signs in with a passkey, browsers offer passkeys only over HTTPS, and a passkey belongs to
exactly this name. So choose the name before the first account. Moving later is possible
(`deploy/swarm/settings.sh --set ROUTE_PLANNER_PUBLIC_URL=… --apply`, both addresses then work side by side).

```sh
deploy/swarm/setup.sh --public-url https://routes.example.org --db-host db.example.org
```

It asks for the database password, stores it and a generated data key as Docker secrets, rolls the service out on this
node and shows the link for the first admin. The data key is also written to `data-key.txt`: keep it somewhere else and
delete the file.

The port (8080) is published on the node itself, so that the service sees the real address of each sender. **Close it
to the outside with a firewall**; only your reverse proxy should reach it.

## Stable or rolling

Both `setup.sh` ask which state to follow, or take `--channel`:

| Channel | `update.sh` takes |
|---|---|
| `rolling` (fortlaufend, default) | every state of `main` that passed all tests |
| `stable` (stabil) | the latest GitHub release only; refused as long as there is none |

```sh
deploy/compose/setup.sh --public-url https://routes.example.org --channel stable
deploy/compose/settings.sh --set ROUTE_PLANNER_CHANNEL=stable   # later; counts from the next update.sh
```

A change to `stable` never goes back to an older version by itself: it waits for a newer release. The scripts are the
newest ones in both channels. An installation from before this choice stays `rolling`.

Wishes for rounds ("Runde finden") are read by a stand-in unless you enter a key of the Claude API: `setup.sh` asks for
it or takes `--ai-key-file` and `--ai-model`; later `settings.sh --ai-key-file FILE --apply`.

## Map files

The service needs map, road network, terrain and place names of the area. Put them into `data/` (made with
`tools/data/assemble.py` of the source code), or enter an S3 storage in the app and copy them there.

## Afterwards

Replace `compose` by `swarm` for the Swarm way.

| What | Command |
|---|---|
| Newest version of your channel | `deploy/compose/update.sh`. It fetches the new scripts itself, checks the new version, backs up the database and switches. No `git pull` |
| Way back | `deploy/compose/update.sh --rollback` |
| Only check | `deploy/compose/update.sh --dry-run` |
| Settings | `deploy/compose/settings.sh`, change with `--set NAME=VALUE --apply` |
| State | `deploy/compose/healthcheck.sh` |
| New admin link | `deploy/compose/admin.sh`, or with `--email` for an admin who lost every passkey |
| Backup | `deploy/compose/backup.sh`, Swarm: `scripts/backup-db.sh` |
| Restore | `deploy/compose/restore.sh FILE`, Swarm: `scripts/restore-db.sh FILE` |

Mails, S3 storage, registration and moving to another domain are settings in the app. More, in German:
`docs/BETRIEB.md`.
