#!/usr/bin/env bash
# Every unpushed commit names a card. The commit-msg hook refuses a message
# without a `Card:` trailer; this is the stop line for commits that reached a
# branch without the hook - --no-verify, a GUI editor, a clone that never ran
# `tt hooks install`. The rule is the same sentence as `tt hook commit-msg` and
# is restated here because the gate cannot depend on the working tree's binary.
set -euo pipefail
cd "$(dirname "$0")/.."

base=$(git merge-base origin/main HEAD 2>/dev/null || true)
if [[ -z $base || $base == "$(git rev-parse HEAD)" ]]; then
    echo "trailers: nothing unpushed"
    exit 0
fi

bad=0
while read -r sha; do
    subject=$(git log -1 --format='%s' "$sha")
    cards=$(git log -1 --format='%(trailers:key=Card,valueonly)' "$sha" | sed '/^[[:space:]]*$/d')
    why=$(git log -1 --format='%(trailers:key=Why-not,valueonly)' "$sha" | sed '/^[[:space:]]*$/d')
    if [[ -z $cards ]]; then
        echo "trailers: $sha has no Card: trailer ($subject)" >&2
        bad=1
        continue
    fi
    while IFS= read -r value; do
        value=${value#"${value%%[![:space:]]*}"}
        value=${value%"${value##*[![:space:]]}"}
        if [[ $(printf '%s' "$value" | tr '[:upper:]' '[:lower:]') == "none" ]]; then
            if [[ -z $why ]]; then
                echo "trailers: $sha says Card: none without Why-not: ($subject)" >&2
                bad=1
            fi
            continue
        fi
        # `<slug>-<digits>`: the project is everything before the last dash.
        if ! git cat-file -e "$sha:trailchart/${value%-*}/cards/$value.md" 2>/dev/null; then
            echo "trailers: $sha names Card: $value, which is not in the tree ($subject)" >&2
            bad=1
        fi
    done <<<"$cards"
done < <(git rev-list "$base..HEAD")

if [[ $bad -ne 0 ]]; then
    echo "trailers: add a Card: trailer (or Card: none with Why-not:) to each commit above" >&2
    exit 1
fi
echo "trailers: $(git rev-list --count "$base..HEAD") unpushed commit(s) name a card"
