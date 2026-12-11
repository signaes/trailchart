#!/usr/bin/env bash
# The layering, enforced by the build instead of by memory.
#
#   state  <-  protocol  <-  store  <-  { cli, server }
#
# One crate, one module per layer. `state` is pure logic and may see no other
# module; `protocol` may see `state`; `store` may see both; `cli` and `server`
# are siblings that must never import each other. A path crossing a line is a
# design change, so it fails here first.
#
# `cargo tree` stopped answering this question the day the crates became
# modules, so the check reads the source instead: a `crate::<module>` path
# (or the same path spelled `trailchart::<module>`) inside a layer's directory
# is a dependency on that layer, and it is visible where it is written.
set -euo pipefail
cd "$(dirname "$0")/.."

src=crates/trailchart/src
status=0

# A layer with no directory would make every rule below pass silently.
for module in state protocol store cli server; do
    if [[ ! -d "$src/$module" ]]; then
        printf 'boundary: %s is missing; the layers live in %s/<module>/\n' "$src/$module" "$src"
        exit 1
    fi
done

# refuse <module> <reason> <forbidden>...
#
# Fails on any `crate::<forbidden>` / `trailchart::<forbidden>` reference under
# src/<module>/, and prints the file and line so the fix is obvious.
refuse() {
    local module=$1 reason=$2
    shift 2
    local names=$*
    local alternation hits
    alternation=$(printf '%s\n' "$@" | paste -sd'|' -)
    hits=$(grep -rnE "(crate|trailchart)::($alternation)(::|[^a-z0-9_]|$)" \
        "$src/$module" --include='*.rs' || true)
    if [[ -n $hits ]]; then
        printf 'boundary: %s must not use %s (%s)\n' "$module" "$names" "$reason"
        printf '%s\n' "$hits" | sed 's/^/  /'
        status=1
    fi
}

# forbid_text <module> <fixed string> <reason>
#
# The two old crate-level rules that were a dependency rather than a path: the
# CLI carries no web server, and the server carries no CLI HTTP client.
forbid_text() {
    local module=$1 needle=$2 reason=$3
    local hits
    hits=$(grep -rnF "$needle" "$src/$module" --include='*.rs' || true)
    if [[ -n $hits ]]; then
        printf 'boundary: %s must not mention %s (%s)\n' "$module" "$needle" "$reason"
        printf '%s\n' "$hits" | sed 's/^/  /'
        status=1
    fi
}

refuse state    'the domain has no dependencies inside this repo'  protocol store cli server
refuse protocol 'the wire sits above state and below everything else' store cli server
refuse store    'persistence is used by both binaries, never the reverse' cli server
refuse cli      'the CLI carries no web server'                   server
refuse server   'the server carries no CLI'                       cli

forbid_text cli    'axum::'   'the CLI carries no web server'
forbid_text server 'reqwest::' 'the server carries no CLI'

if [[ $status -eq 0 ]]; then
    echo "boundary ok"
fi
exit $status
