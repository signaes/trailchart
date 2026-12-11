#!/usr/bin/env bash
# Deploy trailchart to a host over SSH: sync, build there, install, restart.
#
#   deploy/example/remote-deploy.sh <ssh-host>
#
# Builds on the target so the binary matches its libc, and so the only artifact
# that ever moves between machines is source code.
set -euo pipefail

host=${1:?usage: deploy/example/remote-deploy.sh <ssh-host>}
root=$(cd "$(dirname "$0")/../.." && pwd)
src_dir=trailchart-src

echo "== syncing source to $host =="
# --checksum, not mtime: a file edited within the same second as the last
# remote build would otherwise be skipped by cargo's freshness check.
rsync -azc --delete --exclude target --exclude .git "$root"/ "$host:$src_dir/"

echo "== building and installing on $host =="
ssh "$host" '
    set -e
    cd "$HOME/'"$src_dir"'"
    ~/.cargo/bin/cargo build --release --bins
    sudo install -m755 target/release/trailchartd target/release/trailchart /opt/apps/trailchart/current/
    sudo systemctl restart trailchart
    sleep 1
    systemctl is-active trailchart
    curl -sf http://127.0.0.1:9180/health && echo " (loopback health ok)"
'
