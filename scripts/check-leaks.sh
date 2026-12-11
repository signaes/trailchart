#!/usr/bin/env bash
# Leak guard: fail when something that belongs to one machine or one person is
# about to be published. Nothing in this file is personal — a list of what must
# not be published would itself be the leak, so the specific hostnames and
# addresses live outside this repository.
#
#   scripts/check-leaks.sh            # working tree — runs in the gate and in CI
#   scripts/check-leaks.sh --history  # every commit message and every diff —
#                                     # run it yourself before publishing
#
# Three checks need no configuration:
#
#   1. private IPv4 addresses (10/8, 172.16/12, 192.168/16) — a board document
#      has no reason to name one, and a host that never enters a file cannot be
#      leaked by it;
#   2. absolute /Users/... and /home/... paths, which carry a developer's account
#      name into every example;
#   3. token-shaped `tt_` strings long enough to be a real token rather than the
#      `tt_…` an example writes.
#
# A denylist adds exact strings — this project's own hostnames, its address, the
# names of the author's other projects — for what no generic rule can know.
# Point at it with TT_LEAK_DENYLIST=/path/to/list, or keep it at
# ~/.config/leakguard/denylist.txt. One fixed string per line; `#` comments and
# blank lines are ignored. Without a denylist the guard still runs the three
# generic checks and says so, so a stranger who clones this repo gets a green
# gate and no list of anybody's machines.
set -euo pipefail
cd "$(dirname "$0")/.."

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# POSIX ERE, one per line, matched with grep -E: these are shapes, not names.
# No \b: BSD grep and GNU grep agree on (^|[^0-9.]) and do not agree on \b. A
# path segment starts with a letter, so this file's own `/Users/...` prose cannot
# match itself, and a token is `tt_` plus 48 characters (24 + 24), so 32 is the
# floor.
cat >"$work/generic" <<'ERE'
(^|[^0-9.])10\.[0-9]{1,3}\.[0-9]{1,3}\.[0-9]{1,3}([^0-9.]|$)
(^|[^0-9.])172\.(1[6-9]|2[0-9]|3[01])\.[0-9]{1,3}\.[0-9]{1,3}([^0-9.]|$)
(^|[^0-9.])192\.168\.[0-9]{1,3}\.[0-9]{1,3}([^0-9.]|$)
/Users/[A-Za-z][A-Za-z0-9._-]*
/home/[A-Za-z][A-Za-z0-9._-]*
tt_[A-Za-z0-9_-]{32,}
ERE

denylist=${TT_LEAK_DENYLIST:-$HOME/.config/leakguard/denylist.txt}
have_denylist=0
if [[ -n ${TT_LEAK_DENYLIST:-} && ! -f $TT_LEAK_DENYLIST ]]; then
    printf 'leak guard: TT_LEAK_DENYLIST=%s is not a file\n' "$TT_LEAK_DENYLIST" >&2
    exit 2
fi
if [[ -f $denylist ]]; then
    # -v to drop the comments, so the list can explain itself.
    grep -vE '^[[:space:]]*(#|$)' "$denylist" >"$work/deny" || true
    have_denylist=1
else
    echo 'leak guard: generic checks only (no denylist configured)'
fi

# One git grep per pattern set: no per-file loop, and --untracked so a file that
# is not `git add`ed yet is scanned too (.gitignore still keeps target/ out).
tree_hits() {
    git grep --untracked -nIE -f "$work/generic" -- . || true
    if ((have_denylist)); then
        git grep --untracked -nIF -f "$work/deny" -- . || true
    fi
    return 0
}

# Two streams, one grep each: every commit message (so a message-only leak is
# not missed) and every diff of every ref. -o prints the pattern that matched,
# so the report names the identifier rather than the line it hid in.
history_hits() {
    { git log --all --format=%B; git log -p --all; } |
        grep -oEh -f "$work/generic" || true
    if ((have_denylist)); then
        { git log --all --format=%B; git log -p --all; } |
            grep -oFh -f "$work/deny" || true
    fi
    return 0
}

report_history() {
    local hit found
    while IFS= read -r hit; do
        [[ -n $hit ]] || continue
        printf '  %s\n' "$hit" >&2
        found=$({ git log --all --oneline -F --grep="$hit"; git log --all --oneline -S"$hit"; } | head -3)
        [[ -n $found ]] && printf '%s\n' "$found" | sed 's/^/      /' >&2
    done <<<"$1"
}

case ${1:-} in
    --history)
        hits=$(history_hits | sort -u)
        if [[ -n $hits ]]; then
            printf 'leaks in history (%s commits):\n' "$(git rev-list --all --count)" >&2
            report_history "$hits"
            printf '\nfix the text, or rewrite with: git filter-repo --replace-text <file>\n' >&2
            exit 1
        fi
        printf 'leaks ok: %s commits clean\n' "$(git rev-list --all --count)"
        ;;
    '')
        hits=$(tree_hits)
        if [[ -n $hits ]]; then
            printf 'leaks in the tree:\n%s\n' "$hits" >&2
            exit 1
        fi
        echo 'leaks ok: tree clean'
        ;;
    *)
        printf 'usage: %s [--history]\n' "$0" >&2
        exit 2
        ;;
esac
