#!/usr/bin/env bash
# The read half of the Card trailer: what card does this line serve, and what
# does the card say about why.
#   scripts/why.sh <path>[:line]   resolve the commit through git blame
#   scripts/why.sh --rev <sha>     start at a commit
set -euo pipefail

usage() {
    echo "usage: scripts/why.sh <path>[:line] | scripts/why.sh --rev <sha>" >&2
    exit 1
}

if [[ $# -eq 2 && $1 == "--rev" ]]; then
    sha=$(git rev-parse --verify "$2^{commit}")
elif [[ $# -eq 1 ]]; then
    target=$1
    path=$target
    line=""
    if [[ $target == *:* ]]; then
        path=${target%:*}
        candidate=${target##*:}
        if [[ $candidate =~ ^[0-9]+$ ]]; then
            line=$candidate
        else
            path=$target
        fi
    fi
    if [[ -n $line ]]; then
        sha=$(git blame -L "$line,$line" --porcelain -- "$path" | head -1 | cut -d' ' -f1)
    else
        sha=$(git blame --porcelain -- "$path" | head -1 | cut -d' ' -f1)
    fi
else
    usage
fi

short=$(git rev-parse --short "$sha")
card=$(git log -1 --format='%(trailers:key=Card,valueonly)' "$sha" | sed '/^[[:space:]]*$/d' | head -1)
card_lower=$(printf '%s' "$card" | tr '[:upper:]' '[:lower:]')
if [[ -z $card || $card_lower == "none" ]]; then
    echo "no Card: trailer on $short"
    exit 0
fi

file="trailchart/${card%-*}/cards/$card.md"
if [[ ! -f $file ]]; then
    echo "Card: $card names no card file ($file)" >&2
    exit 1
fi

title=$(sed -n 's/^title = "\(.*\)"$/\1/p' "$file" | head -1)
state=$(sed -n 's/^state = "\(.*\)"$/\1/p' "$file" | head -1)
echo "$card  ($state)"
echo "  $title"
echo "  commit $short"

# The why sections, verbatim, in file order: `## Decisions` and `## Done evidence`
# up to the next heading of the same level.
awk '
    /^## / { keep = ($0 ~ /^## (Decisions|Done evidence)[[:space:]]*$/) }
    keep { print }
' "$file"
