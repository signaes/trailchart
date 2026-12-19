+++
id = "trailchart-0041"
title = "scripts/check-trailers.sh: the gate backstop for commits that bypassed the hook"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

Commits reach a branch without the hook when someone passes --no-verify, commits from a GUI that never ran the shim, or clones without `tt hooks install`. The gate is the stop line that does not depend on setup.

- Scope: `git merge-base origin/main HEAD..HEAD`. No `origin/main`, or an empty range, prints `trailers: nothing unpushed` and exits 0.
- Every commit in range must carry a `Card:` trailer naming a card file present in that commit's tree (`trailchart/*/cards/<id>.md`), or `Card: none` with a non-empty `Why-not:`.
- Prints every offending commit with the reason, exit 1.
- Uses `git log --format` and `%(trailers:key=Card,valueonly)`; the trailer rule is the same sentence as trailchart-0037 and deliberately restated here because the gate cannot depend on the working tree's binary.
- Called from scripts/check.sh. Tested by running it in a temp repo with one good and one bad commit.

## Done evidence

check.sh 0, e2e 0. scripts/check-trailers.sh reads merge-base origin/main..HEAD, requires a Card: trailer naming a card file in that commit tree or Card: none with Why-not:, and runs from scripts/check.sh. Observed: the two unpushed commits without trailers (70c18da, bf309a5) were flagged until pushed to origin; the two trailer commits passed.
