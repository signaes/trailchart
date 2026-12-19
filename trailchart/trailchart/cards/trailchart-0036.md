+++
id = "trailchart-0036"
title = "tt done --reason persists the close evidence in the card file"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-19T10:11:22Z"
+++

In file mode `tt done --reason "<text>"` records the reason on the event and writes nothing into the card file: the write path persists state, owner and attempts only, and a file board keeps no event log. The close rationale lands in the transcript and nowhere else, which is the gap this board exists to close.

Acceptance:

- On a file board, `tt done --as <agent> --reason "<text>"` appends a `## Done evidence` section to the card body containing the reason; `tt human-done --reason "<text>"` does the same.
- A body that already has a `## Done evidence` heading line is left untouched - the author wrote it, and a second section would be noise.
- The body edit is a pure method on `CardDoc` (protocol/card_doc.rs), tested there; files/write.rs::apply calls it only for Done and HumanDone with a non-empty reason.
- Database and server behaviour unchanged.
- Tests: protocol unit test, file-board test that reads the bytes on disk; `./scripts/check.sh` and `./scripts/e2e.sh` green.

## Done evidence

check.sh 0. protocol/card_doc.rs::record_done_evidence appends the reason as `## Done evidence` unless the body already has that heading; files/write.rs::close_reason calls it for Done and HumanDone. Tests: tests/card_doc.rs (append, no duplicate, authored heading, whitespace) and tests/files.rs asserts the section after done.

This section was appended by hand: the close ran through the previously installed 0.3.0 binary, which predates the change.
