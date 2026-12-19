+++
id = "trailchart-0028"
title = "Accepting a card erases the review that justified it"
state = "idle"
created = "2026-12-18T00:21:17Z"
+++

Found by writing tt audit and running it: after tt accept, the board says no card carries a current review - because the acceptance is a transition, every transition clears the review, and the acceptance is the one transition that is evidence of the review having been used rather than of the card having changed under it. The card reads as accepted by nobody, and the audit has nothing to count, which defeats the reason the audit exists. The distinction the rule is missing: a reopen, a release or a force-release mean the work moved and the review is stale; a verify means somebody acted on the review and the review is spent. Both end its currency, but only the first ends its provenance. The fix is to keep reviewed_by, reviewed_at and the evidence on the card when the transition is a verify, and clear them on every other transition from done; is_review_current stays exactly as it is, so nothing that depends on currency changes, and the audit counts provenance rather than currency. Acceptance: verifying a reviewed card leaves the reviewer and the evidence in the file; reopening it clears them; the audit reports reviewed and accepted counts that survive acceptance; a table test covers every transition from done with the expected effect on provenance; and the message in check points a reviewer-less accepted card at this rule rather than looking like a bug in tt accept.

## Decisions

From 582fdd5 (feat(cli): audit the reviewers, and record the flaw the audit found):

tt audit prints, per reviewer, what they reviewed and what is waiting - a snapshot, not a
rate, and it says so: a review a later transition voided was cleared from the card, so
agreement needs the event log that file boards do not have.
Running it found the flaw rather than a number: acceptance is a transition, every transition
clears the review, so verifying a card erases the provenance of the review it leaned on and
the board reports it as accepted by nobody. The fix is a real design decision - currency
versus provenance - so it is carded as trailchart-0028 rather than smuggled in with three
tests asserting the old rule.
