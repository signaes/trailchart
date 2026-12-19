#!/usr/bin/env bash
# Backfill commit-to-card links for work that landed before the `Card:` trailer.
# Read-only by default. `--write` appends a matched commit's prose to its card's
# `## Decisions` section when the card has none, leaving an uncommitted diff a
# human reads and commits - this never rewrites history.
#
#   scripts/backfill-cards.sh [--range <rev-range>] [--write]
#
# The default range is the whole history. A commit that already carries a
# `Card:` trailer is the convention working and is skipped.
set -euo pipefail
cd "$(dirname "$0")/.."

range="$(git rev-list --max-parents=0 HEAD | tail -1)..HEAD"
write=0
while [[ $# -gt 0 ]]; do
    case $1 in
        --range)
            [[ $# -ge 2 ]] || { echo "--range needs a rev-range" >&2; exit 1; }
            range=$2
            shift 2
            ;;
        --write)
            write=1
            shift
            ;;
        *)
            echo "usage: scripts/backfill-cards.sh [--range <rev-range>] [--write]" >&2
            exit 1
            ;;
    esac
done

# `Cards 0034` prose names a number, not an id; the prefix is the project slug
# of the board's only project, and without one those numbers are left alone.
only=$(find trailchart -mindepth 2 -maxdepth 2 -name board.toml 2>/dev/null | wc -l | tr -d ' ')
prefix=""
if [[ $only -eq 1 ]]; then
    dir=$(find trailchart -mindepth 2 -maxdepth 2 -name board.toml | head -1)
    prefix="$(basename "$(dirname "$dir")")-"
fi

already=0
matched=0
nomatch=0
nocards=0

# Newest first: when a card gets prose it is the latest commit that named it,
# whose body carries the verification numbers.
while read -r sha; do
    msg=$(git log -1 --format='%B' "$sha")
    short=$(git rev-parse --short "$sha")
    subject=$(git log -1 --format='%s' "$sha")
    if printf '%s' "$msg" | git interpret-trailers --parse 2>/dev/null | grep -qiE '^card:'; then
        already=$((already + 1))
        continue
    fi
    ids=$(
        {
            printf '%s\n' "$msg" | grep -oE '[a-z][a-z0-9-]*-[0-9]{4}' || true
            if [[ -n $prefix ]]; then
                printf '%s\n' "$msg" | grep -iE 'cards? ' | grep -oE '[0-9]{4}' | sed "s/^/${prefix}/" || true
            fi
        } | sort -u
    )
    if [[ -z $ids ]]; then
        echo "$short  NO CARD NAMED  ($subject)"
        nocards=$((nocards + 1))
        continue
    fi
    hits=""
    while IFS= read -r id; do
        [[ -n $id ]] || continue
        if git cat-file -e "$sha:trailchart/${id%-*}/cards/$id.md" 2>/dev/null; then
            hits="$hits $id"
        fi
    done <<<"$ids"
    if [[ -z ${hits// /} ]]; then
        echo "$short  $(printf '%s' "$ids" | tr '\n' ' ') -> no card file"
        nomatch=$((nomatch + 1))
        continue
    fi
    hits=${hits# }
    echo "$short  $hits  ($subject)"
    matched=$((matched + 1))
    if [[ $write -eq 1 ]]; then
        for id in $hits; do
            file="trailchart/${id%-*}/cards/$id.md"
            if grep -q '^## Decisions' "$file"; then
                continue
            fi
            body=$(git log -1 --format='%b' "$sha" | sed '/^[[:space:]]*$/d')
            if [[ -z $body ]]; then
                continue
            fi
            {
                printf '\n## Decisions\n\nFrom %s (%s):\n\n%s\n' "$short" "$subject" "$body"
            } >>"$file"
            echo "  wrote into $file"
        done
    fi
done < <(git rev-list "$range")

echo "backfill: $matched commits matched a card, $nomatch named a card file that does not exist, $nocards named no card, $already already carry a Card: trailer"
