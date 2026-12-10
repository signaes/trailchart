# Deploying trailchart

Target: `<your-domain>` on the Example VPS (Ubuntu, 1 vCPU / 4 GB).

| Path | What |
|---|---|
| `/opt/apps/trailchart/current/trailchartd` | server binary |
| `/opt/apps/trailchart/current/trailchart` | CLI, also for minting tokens over SSH |
| `/opt/apps/trailchart/env` | `TT_DB`, `TT_BIND`, `RUST_LOG` (root:root, 0600 if secrets are ever added) |
| `/var/lib/trailchart/trailchart.db` | SQLite, owned by `trailchart` |
| `/etc/systemd/system/trailchart.service` | unit, listens on 127.0.0.1:9180 |
| `/etc/caddy/apps.d/<your-domain>.conf` | TLS termination via Caddy |

## First install

```sh
sudo useradd --system --home /opt/apps/trailchart --shell /usr/sbin/nologin trailchart
sudo install -d -o trailchart -g trailchart /opt/apps/trailchart/current /var/lib/trailchart
sudo install -m755 trailchartd trailchart /opt/apps/trailchart/current/
sudo install -m644 deploy/env /opt/apps/trailchart/env
sudo install -m644 deploy/trailchart.service /etc/systemd/system/trailchart.service
sudo systemctl daemon-reload && sudo systemctl enable --now trailchart
```

## Tokens

Mint on the host, next to the database (never over the network before a token
exists), and hand each one to its owner once:

```sh
sudo -u trailchart /opt/apps/trailchart/current/trailchart token add hermes  --db /var/lib/trailchart/trailchart.db
sudo -u trailchart /opt/apps/trailchart/current/trailchart token add human   --scope human --db /var/lib/trailchart/trailchart.db
```

Revoke with `token revoke <agent>` from any human-scope session.

## Upgrade

```sh
# on the build host
rsync -az --delete --exclude target --exclude .git ./ vps:trailchart-src/
# on the vps
cd ~/trailchart-src && ~/.cargo/bin/cargo build --release --bins
sudo install -m755 target/release/trailchartd target/release/trailchart /opt/apps/trailchart/current/
sudo systemctl restart trailchart
```

## Checks

```sh
curl -sf https://<your-domain>/health
sudo journalctl -u trailchart -n 50 --no-pager
sudo -u trailchart sqlite3 /var/lib/trailchart/trailchart.db 'select id,state,version from cards'
```

Backups: the database is one file; include `/var/lib/trailchart` in the existing
restic job (or `sqlite3 ... "VACUUM INTO"` nightly). Agents' work is only as
durable as this file.
