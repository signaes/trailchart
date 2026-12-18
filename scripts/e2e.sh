#!/usr/bin/env bash
# End-to-end check: a real server, a real database, two real tokens, the real CLI.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
# The daemon is a feature, so the suite that exercises it has to ask for it - and so is
# the HTTP client it is talked to with.
cargo build -q --bins --features server,remote
bin="$root/target/debug"
work=$(mktemp -d)
port=${PORT:-19180}
# The server half must run on the default source, whatever the caller's shell
# exported; the file half asks for itself explicitly.
unset TT_SOURCE
# Neither half may inherit a database from the caller: the server names its own
# with --db, and the file half runs with nothing at all.
unset TT_DB

cleanup() {
    if [[ -n "${srv:-}" ]]; then
        kill "$srv" 2>/dev/null || true
        wait "$srv" 2>/dev/null || true
    fi
    rm -rf "$work"
}
trap cleanup EXIT

"$bin/trailchartd" --db "$work/board.db" --bind "127.0.0.1:$port" >"$work/server.log" 2>&1 &
srv=$!
for _ in $(seq 1 50); do
    if curl -sf "http://127.0.0.1:$port/health" >/dev/null; then break; fi
    sleep 0.1
done
curl -sf "http://127.0.0.1:$port/health" >/dev/null || { echo "server did not start"; cat "$work/server.log"; exit 1; }

# Bootstrap tokens locally, exactly as the operator does on the server host.
agent=$(TT_SERVER= "$bin/tt" token add hermes --db "$work/board.db" 2>/dev/null)
other=$(TT_SERVER= "$bin/tt" token add opencode --db "$work/board.db" 2>/dev/null)
human=$(TT_SERVER= "$bin/tt" token add human --scope human --db "$work/board.db" 2>/dev/null)
[[ -n $agent && -n $other && -n $human ]] || { echo "could not mint tokens"; exit 1; }
export TT_SERVER="http://127.0.0.1:$port"

expect_exit() {
    local want=$1; shift
    set +e
    "$@" >/dev/null 2>&1
    local got=$?
    set -e
    if [[ $got -ne $want ]]; then
        echo "expected exit $want from '$*', got $got"
        exit 1
    fi
}

# Assert a pattern in a command's output. Capture first, then match: piping into
# `grep -q` closes the pipe on the first hit, the producer dies of SIGPIPE, and
# `set -o pipefail` turns a passing check into a failure. Prefer quote-free
# regexes (`state.*done`) over literals with embedded double quotes: the quotes
# travel badly through shells and tooling, and the failure looks like a missing
# value rather than a broken pattern.
expect_contains() {
    local pattern=$1; shift
    local out
    out=$("$@")
    # `--` so a pattern that starts with a dash (`- -> idle`) is a pattern, not
    # an option to grep.
    if ! printf '%s' "$out" | grep -Eq -- "$pattern"; then
        echo "expected /$pattern/ in the output of '$*'; got: $out"
        exit 1
    fi
}

export TT_TOKEN=$agent
expect_exit 0 "$bin/tt" add e2e-card --title "end to end"
expect_exit 0 "$bin/tt" claim e2e-card --as hermes
expect_exit 4 "$bin/tt" claim e2e-card --as hermes
expect_exit 0 "$bin/tt" renew e2e-card --as hermes --lease 3600
# Another agent's token may not renew it...
expect_exit 4 env TT_TOKEN="$other" "$bin/tt" renew e2e-card --as opencode --lease 3600
# ...and a token may not pretend to be someone else.
expect_exit 7 "$bin/tt" renew e2e-card --as opencode --lease 3600
expect_exit 3 "$bin/tt" claim no-such-card --as hermes
expect_exit 0 "$bin/tt" done e2e-card --as hermes --reason "green"
expect_exit 7 "$bin/tt" verify e2e-card
# Review is an annotation on a done card: a second agent may record evidence,
# the owner may not review its own work, and evidence is mandatory.
expect_exit 4 "$bin/tt" review e2e-card --as hermes --evidence "ran: tests"
expect_exit 1 env TT_TOKEN="$other" "$bin/tt" review e2e-card --as opencode
expect_exit 0 env TT_TOKEN="$other" "$bin/tt" review e2e-card --as opencode --evidence "ran: tests; read: diff; not checked: deploy"
expect_contains 'state.*done' "$bin/tt" show e2e-card --json
expect_contains 'reviewed_by.*opencode' "$bin/tt" show e2e-card --json
expect_contains 'reviewed' "$bin/tt" log e2e-card
expect_exit 7 "$bin/tt" token add opencode

export TT_TOKEN=$human
expect_exit 0 "$bin/tt" verify e2e-card
# A later transition voids the review annotation.
# The acceptance keeps who reviewed it: it is the evidence for the decision.
expect_contains 'reviewed_by.*opencode' "$bin/tt" show e2e-card --json
expect_contains 'state.*done' "$bin/tt" status --json
expect_contains '"verified"' "$bin/tt" events --json

# Review --reject is a transition: the card returns to in_progress with the reason.
export TT_TOKEN=$agent
expect_exit 0 "$bin/tt" add review-card --title "to be rejected"
expect_exit 0 "$bin/tt" claim review-card --as hermes
expect_exit 0 "$bin/tt" done review-card --as hermes --reason "green"
expect_exit 1 env TT_TOKEN="$other" "$bin/tt" review review-card --as opencode --reject
expect_exit 0 env TT_TOKEN="$other" "$bin/tt" review review-card --as opencode --reject --reason "the test was skipped"
expect_contains 'state.*in_progress' "$bin/tt" show review-card --json
expect_contains 'the test was skipped' "$bin/tt" log review-card
export TT_TOKEN=$human
expect_exit 0 "$bin/tt" force-release review-card --reason "reject check done"

# A human closes work they did themselves: completion and acceptance, one step.
expect_exit 0 "$bin/tt" add human-card --title "done by hand"
expect_exit 7 env TT_TOKEN="$agent" "$bin/tt" human-done human-card --reason "an agent tried"
expect_exit 0 "$bin/tt" human-done human-card --reason "wrote the migration myself"
expect_contains 'state.*done' "$bin/tt" show human-card --json
expect_contains 'verified_at.*[0-9]' "$bin/tt" show human-card --json
expect_contains 'owner.*null' "$bin/tt" show human-card --json

# A stale version must surface as exit 2 even through the API.
export TT_TOKEN=$agent
expect_exit 0 "$bin/tt" add race-card --title "race"
set +e
"$bin/tt" claim race-card --as hermes >/dev/null 2>&1
"$bin/tt" done race-card --as hermes --version 1 >/dev/null 2>&1
got=$?
set -e
[[ $got -eq 2 ]] || { echo "expected exit 2 for a stale version, got $got"; exit 1; }

# `settle` reclaims a lapsed lease without claiming a card.
expect_exit 0 "$bin/tt" add lease-card --title "lapses"
expect_exit 0 "$bin/tt" claim lease-card --as hermes --lease 1
sleep 2
set +e
settled=$("$bin/tt" settle)
got=$?
set -e
[[ $got -eq 0 ]] || { echo "expected exit 0 from 'settle', got $got"; exit 1; }
[[ $settled == *lease-card* ]] || { echo "settle did not report lease-card: $settled"; exit 1; }
expect_contains 'state.*idle' "$bin/tt" show lease-card --json
expect_contains 'owner.*null' "$bin/tt" show lease-card --json
# A second run has nothing left to do, and says so instead of staying silent.
[[ $("$bin/tt" settle) == "nothing to reclaim" ]] || { echo "settle with no lapsed leases should say 'nothing to reclaim'"; exit 1; }

# Projects partition the board. An unbound token may add one - a project is structure,
# not a verdict, and a token bound to one project cannot create another (trailchart-0017).
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" project new demo --title "Demo"
expect_contains 'demo' "$bin/tt" project ls
expect_exit 0 env TT_TOKEN="$agent" "$bin/tt" project new ghost
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" --project demo add demo-1 --title "inside demo"
expect_contains 'project.*demo' "$bin/tt" show demo-1 --json
expect_contains 'project.*main' "$bin/tt" show lease-card --json
# Narrowing hides the other projects; leaving it out shows everything.
set +e
narrowed=$("$bin/tt" --project demo status --json)
set -e
[[ $narrowed == *demo-1* && $narrowed != *lease-card* ]] || {
    echo "--project did not narrow the board: $narrowed"; exit 1;
}
# A project that does not exist is a typo, not a new project.
expect_exit 3 "$bin/tt" --project phantom add phantom-1 --title "nowhere"
# A missing card is named exactly once, not wrapped twice.
set +e
missing=$("$bin/tt" show does-not-exist 2>&1)
got=$?
set -e
[[ $got -eq 3 ]] || { echo "expected exit 3 for a missing card, got $got"; exit 1; }
[[ $missing == *"no card 'does-not-exist'" && $missing != *"no card 'no card"* ]] || {
    echo "the 404 message wraps itself again: $missing"; exit 1;
}

# A token can be bound to one project. A card elsewhere is refused (403), not
# moved: binding is a wall, not a hint.
bound=$(TT_SERVER= "$bin/tt" token add scout --project demo --db "$work/board.db" 2>/dev/null)
[[ -n $bound ]] || { echo "could not mint a bound token"; exit 1; }
expect_exit 0 env TT_TOKEN="$bound" "$bin/tt" --project demo add demo-2 --title "scouted"
expect_exit 0 env TT_TOKEN="$bound" "$bin/tt" claim demo-2 --as scout
expect_exit 7 env TT_TOKEN="$bound" "$bin/tt" claim lease-card --as scout
expect_exit 7 env TT_TOKEN="$bound" "$bin/tt" show lease-card
# The human spans every project by decision; the decision is in the card file.
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" show lease-card

# A handle names one token. Revoking it leaves the agent's other token alive.
before=$(env TT_TOKEN="$human" "$bin/tt" token ls | awk '$2=="hermes"{print $1}')
fresh_token=$(env TT_TOKEN="$human" "$bin/tt" token add hermes 2>/dev/null)
after=$(env TT_TOKEN="$human" "$bin/tt" token ls | awk '$2=="hermes"{print $1}')
fresh=$(printf '%s\n' "$after" | grep -vxF "$before" | head -1)
[[ -n $fresh ]] || { echo "token ls did not show the new handle"; exit 1; }
expect_contains 'not a secret' env TT_TOKEN="$human" "$bin/tt" token ls
expect_exit 0 env TT_TOKEN="$fresh_token" "$bin/tt" show e2e-card
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" token revoke --id "$fresh"
expect_exit 6 env TT_TOKEN="$fresh_token" "$bin/tt" show e2e-card
# The token minted at boot still authenticates: that is the point of a handle.
expect_exit 0 env TT_TOKEN="$agent" "$bin/tt" show e2e-card
# Revoking the same handle again is a no-op that still succeeds.
expect_contains 'already revoked' env TT_TOKEN="$human" "$bin/tt" token revoke --id "$fresh"
# Naming both targets, or none, is a usage error rather than a guess.
expect_exit 1 env TT_TOKEN="$human" "$bin/tt" token revoke
expect_exit 1 env TT_TOKEN="$human" "$bin/tt" token revoke --id "$fresh" --agent hermes

# The board can live in a repository: export a numbered project, then check it.
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" project new e2e
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" --project e2e add e2e-0001 --title "first card"
expect_exit 0 "$bin/tt" --project e2e export --dir "$work/repo"
[[ -f "$work/repo/trailchart/e2e/board.toml" ]] || { echo "export wrote no board.toml"; exit 1; }
[[ -f "$work/repo/trailchart/e2e/cards/e2e-0001.md" ]] || { echo "export wrote no card file"; exit 1; }
expect_contains 'slug = "e2e"' cat "$work/repo/trailchart/e2e/board.toml"
expect_exit 0 "$bin/tt" check --dir "$work/repo"
# A card file that cannot be read is a rejection, not a crash.
printf 'not a card\n' >"$work/repo/trailchart/e2e/cards/broken.md"
expect_exit 4 "$bin/tt" check --dir "$work/repo"
rm "$work/repo/trailchart/e2e/cards/broken.md"
# A card that holds an id from another project is a problem, not a warning.
cp "$work/repo/trailchart/e2e/cards/e2e-0001.md" "$work/repo/trailchart/e2e/cards/e2e-0002.md"
expect_exit 4 "$bin/tt" check --dir "$work/repo"
rm "$work/repo/trailchart/e2e/cards/e2e-0002.md"
# Cards with legacy ids cannot be filed: the number is part of the identity.
# The card `lease-card` has no numbered id, and the number is part of the identity.
expect_exit 4 "$bin/tt" --project main export --dir "$work/legacy"
# No trailchart/ anywhere: say so instead of inventing one.
expect_exit 1 "$bin/tt" check --dir "$work/empty"

# Numbered creation writes both sides, and refuses to guess the project.
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" --project e2e new --title "second" --dir "$work/repo"
[[ -f "$work/repo/trailchart/e2e/cards/e2e-0002.md" ]] || { echo "new wrote no card file"; exit 1; }
expect_contains 'id.*e2e-0002' "$bin/tt" show e2e-0002 --json

# A card written by hand imports exactly once.
cat >"$work/repo/trailchart/e2e/cards/e2e-0003.md" <<'CARD'
+++
id = "e2e-0003"
title = "written in the editor"
state = "idle"
created = "2026-12-10T11:00:00Z"
+++

A card nobody created on the board yet.
CARD
expect_contains 'imported 1 cards, 2 already on the board' "$bin/tt" import --dir "$work/repo"
expect_contains 'imported 0 cards, 3 already on the board' "$bin/tt" import --dir "$work/repo"

# `pull` copies what only the board knows, and a second pull changes nothing.
expect_exit 0 env TT_TOKEN="$agent" "$bin/tt" claim e2e-0001 --as hermes
expect_contains 'pulled into 1 cards' "$bin/tt" pull --dir "$work/repo"
expect_contains 'state = "in_progress"' cat "$work/repo/trailchart/e2e/cards/e2e-0001.md"
expect_contains 'owner = "hermes"' cat "$work/repo/trailchart/e2e/cards/e2e-0001.md"
before=$(shasum "$work/repo/trailchart/e2e/cards/e2e-0001.md" | cut -d" " -f1)
expect_contains 'pulled into 0 cards' "$bin/tt" pull --dir "$work/repo"
after=$(shasum "$work/repo/trailchart/e2e/cards/e2e-0001.md" | cut -d" " -f1)
[[ $before == "$after" ]] || { echo "pull rewrote an unchanged file"; exit 1; }

# `new` also starts a project directory: the first card of a fresh repository.
expect_exit 0 env TT_TOKEN="$human" "$bin/tt" --project fresh new --title "first ever" --dir "$work/fresh"
[[ -f "$work/fresh/trailchart/fresh/cards/fresh-0001.md" ]] || { echo "new did not start the project"; exit 1; }
expect_exit 0 "$bin/tt" check --dir "$work/fresh"

# `push` sends what the files declare, and settles when they already agree.
expect_exit 0 "$bin/tt" check --dir "$work/repo"
# A card claimed on the board, released in the file: the push hands it back.
expect_exit 0 env TT_TOKEN="$agent" "$bin/tt" claim e2e-0002 --as hermes
printf '+++\nid = "e2e-0002"\ntitle = "second"\nstate = "idle"\ncreated = "2026-12-10T11:00:00Z"\n+++\n\nsecond\n' >"$work/repo/trailchart/e2e/cards/e2e-0002.md"
expect_contains 'pushed 1 cards' "$bin/tt" --project e2e push --as hermes --dir "$work/repo"
expect_contains 'state.*idle' "$bin/tt" show e2e-0002 --json
# Idempotent: the same files, pushed again, send nothing.
expect_contains 'pushed 0 cards' "$bin/tt" --project e2e push --as hermes --dir "$work/repo"
# The file finishes work the agent holds.
expect_exit 0 env TT_TOKEN="$agent" "$bin/tt" claim e2e-0002 --as hermes
printf '+++\nid = "e2e-0002"\ntitle = "second"\nstate = "done"\ncreated = "2026-12-10T11:00:00Z"\n+++\n\nsecond\n' >"$work/repo/trailchart/e2e/cards/e2e-0002.md"
expect_contains 'pushed 1 cards' "$bin/tt" --project e2e push --as hermes --dir "$work/repo"
expect_contains 'state.*done' "$bin/tt" show e2e-0002 --json
# The file parks work: a block carries the file's reason.
printf '+++\nid = "e2e-0003"\ntitle = "written in the editor"\nstate = "blocked"\nblocked_on = "human"\nblocked_reason = "which host?"\ncreated = "2026-12-10T11:00:00Z"\n+++\n\nprose\n' >"$work/repo/trailchart/e2e/cards/e2e-0003.md"
expect_contains 'pushed 1 cards' "$bin/tt" --project e2e push --as hermes --dir "$work/repo"
expect_contains 'blocked_reason.*which host' "$bin/tt" show e2e-0003 --json
# A block on a dependency records the card it waits for: the push carries the
# id from the file instead of dropping it, and the board names it back.
printf '+++\nid = "e2e-0004"\ntitle = "waits for the first card"\nstate = "idle"\ncreated = "2026-12-10T11:00:00Z"\n+++\n\nprose\n' >"$work/repo/trailchart/e2e/cards/e2e-0004.md"
expect_contains 'imported 1 cards' "$bin/tt" import --dir "$work/repo"
printf '+++\nid = "e2e-0004"\ntitle = "waits for the first card"\nstate = "blocked"\nblocked_on = "dependency"\nblocked_reason = "e2e-0001 first"\ndepends_on = ["e2e-0001"]\ncreated = "2026-12-10T11:00:00Z"\n+++\n\nprose\n' >"$work/repo/trailchart/e2e/cards/e2e-0004.md"
expect_contains 'pushed 1 cards' "$bin/tt" --project e2e push --as hermes --dir "$work/repo"
expect_contains 'blocked_on.*dependency' "$bin/tt" show e2e-0004 --json
expect_contains 'depends_on.*e2e-0001' "$bin/tt" show e2e-0004 --json
# Asking for something the board cannot do from here is reported, not forced.
printf '+++\nid = "e2e-0003"\ntitle = "written in the editor"\nstate = "done"\ncreated = "2026-12-10T11:00:00Z"\n+++\n\nprose\n' >"$work/repo/trailchart/e2e/cards/e2e-0003.md"
expect_exit 4 "$bin/tt" --project e2e push --as hermes --dir "$work/repo"

# The log starts at the beginning: creation is the first row.
expect_contains 'created' "$bin/tt" log e2e-0001
expect_contains '- -> idle' "$bin/tt" log e2e-0001
# The whole history of a card: when, who, and how long it stayed.
expect_contains 'in_progress -> done' "$bin/tt" log e2e-0002
expect_contains '20[0-9][0-9]-[0-9][0-9]-[0-9][0-9]T[0-9][0-9]:[0-9][0-9]' "$bin/tt" log e2e-0002
expect_contains 'agent:hermes' "$bin/tt" log e2e-0002
# JSON carries both: the epoch for machines, the instant for whoever reads it.
expect_contains 'at_iso.*T[0-9][0-9]:[0-9][0-9]' "$bin/tt" log e2e-0002 --json
# Every stored transition has its own identifier; the synthesized creation does not.
expect_contains 'seq.*[0-9]' "$bin/tt" log e2e-0002 --json
expect_contains '#[0-9]' "$bin/tt" log e2e-0002
expect_contains 'version' "$bin/tt" log e2e-0002 --json
# A log that ends without saying so would be a lie: `show` points at `log`.
expect_contains 'older transitions' "$bin/tt" show e2e-0002 --events 1
# The log can be asked questions.
expect_contains 'claimed' "$bin/tt" events --card e2e-0002 --actor agent:hermes
expect_exit 0 "$bin/tt" events --since 1h --limit 5
expect_exit 3 "$bin/tt" log e2e-9999

# The manual lives in the binary: no database, no token, no server.
expect_contains '## errors' env -u TT_SERVER -u TT_TOKEN -u TT_DB TT_DB=/nonexistent/none.db "$bin/tt" man
expect_contains 'someone moved the card' "$bin/tt" man errors
expect_exit 1 "$bin/tt" man nope

# --- File mode -------------------------------------------------------------
# One repository, `--source files`, no database and no server: the cards are the
# board, so every assertion reads the file as well as the CLI.
frepo="$work/fileboard"
mkdir -p "$frepo"
file_tt() {
    (
        cd "$frepo" &&
            env -u TT_SERVER -u TT_TOKEN -u TT_DB -u TT_PROJECT -u TT_AGENT \
                "$bin/tt" --source files --project fboard "$@"
    )
}
fcard="$frepo/trailchart/fboard/cards/fboard-0001.md"

expect_exit 0 file_tt new --title "first file card"
[[ -f "$fcard" ]] || { echo "file mode new wrote no card"; exit 1; }
expect_contains 'state.*idle' file_tt show fboard-0001 --json

expect_exit 0 file_tt claim fboard-0001 --as hermes
expect_contains 'state = "in_progress"' cat "$fcard"
expect_contains 'owner = "hermes"' cat "$fcard"
expect_contains 'claimed_at = "' cat "$fcard"
# A second claim is refused by the machine: one winner, no lease needed.
expect_exit 4 file_tt claim fboard-0001 --as opencode

expect_exit 0 file_tt block fboard-0001 --on human --reason "which host?" --as hermes
expect_contains 'blocked_on = "human"' cat "$fcard"
expect_exit 0 file_tt unblock fboard-0001
expect_exit 0 file_tt claim fboard-0001 --as hermes
expect_exit 0 file_tt done fboard-0001 --as hermes --reason "the loop is green"
expect_contains 'state = "done"' cat "$fcard"
[[ $(grep -c 'claimed_at' "$fcard") -eq 0 ]] || { echo "done left a claim instant behind"; exit 1; }
# Review annotates the done file; the owner cannot review its own work.
expect_exit 4 file_tt review fboard-0001 --as hermes --evidence "ran: e2e"
expect_exit 1 file_tt review fboard-0001 --as opencode
expect_exit 0 file_tt review fboard-0001 --as opencode --evidence "ran: e2e; read: diff; not checked: deploy"
expect_contains 'reviewed_by = "opencode"' cat "$fcard"
expect_exit 0 file_tt verify fboard-0001
expect_contains 'verified_at = "' cat "$fcard"
[[ $(grep -c 'reviewed_by' "$fcard") -ge 1 ]] || { echo "the acceptance dropped the review"; exit 1; }
expect_exit 0 file_tt reopen fboard-0001 --reason "not enough evidence"
expect_contains 'state = "idle"' cat "$fcard"
[[ $(grep -c 'verified_at' "$fcard") -eq 0 ]] || { echo "reopen left the acceptance behind"; exit 1; }

# Reads are computed from the files.
expect_contains 'fboard-0001' file_tt status
expect_contains 'fboard-0001' file_tt list --state idle

# Numbers come from the directory, and a gap is never filled.
expect_exit 0 file_tt new --title "second file card"
[[ -f "$frepo/trailchart/fboard/cards/fboard-0002.md" ]] || { echo "file mode new skipped a number"; exit 1; }
expect_exit 0 file_tt human-done fboard-0002 --reason "filed by hand"

# No database is opened on the way: the flag never consults the default path.
set +e
out=$(cd "$frepo" && env -u TT_SERVER -u TT_TOKEN -u TT_DB HOME="$work/fhome" \
    "$bin/tt" --source files --project fboard status)
got=$?
set -e
[[ $got -eq 0 && $out == *fboard-0001* ]] || { echo "file mode status failed: $out"; exit 1; }
[[ ! -e "$work/fhome/.local/share/trailchart/trailchart.db" ]] || { echo "file mode opened a database"; exit 1; }
# Naming a database next to the flag is a contradiction, not a winner.
set +e
msg=$(cd "$frepo" && env -u TT_SERVER -u TT_TOKEN TT_DB="$work/never.db" \
    "$bin/tt" --source files --project fboard status 2>&1)
got=$?
set -e
[[ $got -eq 1 && $msg == *"different boards"* ]] || {
    echo "TT_DB next to --source files was not refused (exit $got): $msg"
    exit 1
}
[[ ! -e "$work/never.db" ]] || { echo "a refused command opened a database"; exit 1; }

# TT_SOURCE is the flag by another name.
set +e
out=$(cd "$frepo" && env -u TT_SERVER -u TT_TOKEN -u TT_DB TT_SOURCE=files \
    "$bin/tt" --project fboard status)
got=$?
set -e
[[ $got -eq 0 && $out == *fboard-0001* ]] || { echo "TT_SOURCE=files did not select the files: $out"; exit 1; }

# What a file cannot promise is refused by name, not by an obscure failure.
set +e
msg=$(file_tt settle 2>&1 >/dev/null)
got=$?
set -e
[[ $got -eq 4 && $msg == *"no leases"* ]] || { echo "settle did not refuse by name (exit $got): $msg"; exit 1; }
set +e
msg=$(file_tt events 2>&1 >/dev/null)
got=$?
set -e
[[ $got -eq 4 && $msg == *"no event log"* ]] || { echo "events did not refuse by name (exit $got): $msg"; exit 1; }

# History is git's, and a non-repository is told so in one sentence.
set +e
msg=$(file_tt log fboard-0001 2>&1)
got=$?
set -e
[[ $got -eq 4 && $msg == *"not inside a git repository"* ]] || {
    echo "log outside git did not say so (exit $got): $msg"
    exit 1
}
if command -v git >/dev/null; then
    git -C "$frepo" init -q
    git -C "$frepo" add -A
    git -C "$frepo" -c user.name=e2e -c user.email=e2e@example.com commit -qm "first card on file"
    expect_contains 'first card on file' file_tt log fboard-0001
fi

# --- The default source, with no environment at all -------------------------
# A bare directory, `env -i`, no `--source`, no `--db`, no `TT_*`: the files are
# the board. This is the block that proves the flip, so it must not lean on
# anything the caller's shell happened to export.
bare="$work/bare"
mkdir -p "$bare/home"
bare_tt() {
    (cd "$bare" && env -i PATH="$PATH" HOME="$bare/home" "$bin/tt" "$@")
}
bare_card="$bare/trailchart/demo/cards/demo-0001.md"

expect_exit 0 bare_tt --project demo new --title "the first card with nothing set"
[[ -f "$bare_card" ]] || { echo "the default source wrote no card"; exit 1; }
expect_contains 'demo-0001' bare_tt status
expect_contains 'state.*idle' bare_tt list --json
expect_exit 0 bare_tt claim demo-0001 --as hermes
expect_contains 'state = "in_progress"' cat "$bare_card"
expect_contains 'owner = "hermes"' cat "$bare_card"
# A second claim is refused by the machine, exactly as on any other board.
expect_exit 4 bare_tt claim demo-0001 --as opencode
# No database exists anywhere it could have gone.
[[ ! -e "$bare/home/.local/share/trailchart/trailchart.db" ]] || {
    echo "the default source opened a database"
    exit 1
}

# A claim older than an age is cleared by an explicit act, and nothing else.
set +e
out=$(bare_tt take --reclaim 2h --reason "the claim is from yesterday")
got=$?
set -e
[[ $got -eq 0 ]] || { echo "take --reclaim failed (exit $got): $out"; exit 1; }
# It swept and claimed nothing, because the claim is younger than two hours.
[[ $out == *"no claim older than 2h"* ]] || { echo "reclaim swept a fresh claim: $out"; exit 1; }

# An explicit source that contradicts a flag is a usage error naming both.
set +e
msg=$(cd "$bare" && env -i PATH="$PATH" HOME="$bare/home" \
    "$bin/tt" --source files --db "$work/never-flip.db" status 2>&1)
got=$?
set -e
[[ $got -eq 1 && $msg == *"--source files"* && $msg == *"--db"* ]] || {
    echo "a contradictory --source was not refused (exit $got): $msg"
    exit 1
}
[[ ! -e "$work/never-flip.db" ]] || { echo "a refused command created a database"; exit 1; }

# What a file cannot promise refuses and says so; nothing falls through to a
# database that is not there.
for verb in export import; do
    set +e
    msg=$(bare_tt --project demo "$verb" 2>&1)
    got=$?
    set -e
    [[ $got -eq 4 && $msg == *"the files are the board"* ]] || {
        echo "$verb did not refuse on the default source (exit $got): $msg"
        exit 1
    }
done
expect_contains 'nothing to pull' bare_tt --project demo pull
expect_contains 'nothing to push' bare_tt --project demo push --as hermes

echo "e2e ok"