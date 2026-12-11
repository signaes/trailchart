# Deploying trailchart

An example layout for one small VPS (Ubuntu, 1 vCPU / 4 GB): a systemd unit, an
env file, a Caddy vhost and a deploy script. Copy the directory, replace
`<your-domain>`, `<your-vps-host>`, `<vps-ip>` and `<ssh-host>` with your own, and
read every path before you run it.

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
sudo install -m644 deploy/example/env /opt/apps/trailchart/env
sudo install -m644 deploy/example/trailchart.service /etc/systemd/system/trailchart.service
sudo cp deploy/example/caddy.conf /etc/caddy/apps.d/<your-domain>.conf   # edit the hostname first
sudo systemctl daemon-reload && sudo systemctl enable --now trailchart
```

Point the domain's `A`/`AAAA` record at `<vps-ip>` (or wherever `<your-vps-host>`
resolves) before Caddy asks for a certificate.

## Tokens

Mint on the host, next to the database (never over the network before a token
exists), and hand each one to its owner once:

```sh
sudo -u trailchart /opt/apps/trailchart/current/trailchart token add hermes  --db /var/lib/trailchart/trailchart.db
sudo -u trailchart /opt/apps/trailchart/current/trailchart token add human   --scope human --db /var/lib/trailchart/trailchart.db
```

Revoke with `token revoke <agent>` from any human-scope session.

## Upgrade

`remote-deploy.sh <ssh-host>` takes the target as its only argument: it syncs the
source, builds there (so the binary matches the target's libc), installs both
binaries, restarts the unit and checks the loopback health endpoint.

```sh
deploy/example/remote-deploy.sh <ssh-host>
```

Doing it by hand on the host instead:

```sh
rsync -azc --delete --exclude target --exclude .git . <ssh-host>:trailchart-src/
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

Backups: the database is one file; include `/var/lib/trailchart` in your nightly
restic job (or `sqlite3 ... "VACUUM INTO"` nightly). Agents' work is only as
durable as this file.
