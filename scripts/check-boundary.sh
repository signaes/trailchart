#!/usr/bin/env bash
# The layering, enforced by the build instead of by memory.
#
#   state  <-  protocol  <-  store  <-  { cli, server }
#
# `state` is pure logic; `protocol` is the wire and may only see `state`;
# `store` persists; `cli` and `server` are siblings that must never import each
# other. A dependency crossing a line is a design change, so it fails here first.
set -euo pipefail
cd "$(dirname "$0")/.."

status=0

forbid() {
    local crate=$1 pattern=$2 reason=$3
    local hits
    hits=$(cargo tree -p "$crate" -e normal --prefix none 2>/dev/null \
        | awk '{print $1}' | sort -u | grep -v "^${crate}$" | grep -E "$pattern" || true)
    if [[ -n $hits ]]; then
        printf 'boundary: %s must not depend on %s (%s)\n' "$crate" "$(echo "$hits" | tr '\n' ' ')" "$reason"
        status=1
    fi
}

forbid trailchart-state    '^trailchart-'          'the domain has no dependencies inside this repo'
forbid trailchart-protocol '^trailchart-(store|cli|server)$' 'the wire sits above state and below everything else'
forbid trailchart-store    '^trailchart-(cli|server)$'       'persistence is used by both binaries, never the reverse'
forbid trailchart-cli      '^axum$|^trailchart-server$'      'the CLI carries no web server'
forbid trailchart-server   '^reqwest$|^trailchart-cli$'      'the server carries no CLI'

if [[ $status -eq 0 ]]; then
    echo "boundary ok"
fi
exit $status
