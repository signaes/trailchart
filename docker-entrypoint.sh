#!/bin/sh
# One image, two binaries. A bare `docker compose up` starts the server; a
# `docker compose run --rm server token add hermes` runs `tt` against the same
# volume, because that is how the first token is minted and there is no way to
# mint one over HTTP.
#
#   token add hermes        -> tt token add hermes
#   -h / --help             -> trailchartd --help
#   trailchartd --db …      -> trailchartd --db …
set -eu

case "${1:-}" in
    ""|-*) set -- trailchartd "$@" ;;
    trailchartd) ;;
    *) set -- tt "$@" ;;
esac

exec "$@"
