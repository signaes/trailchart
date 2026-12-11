-- Creation used to live only on the card (`created_at`), so every history started
-- at the first transition. Record it as the event it always was.
--
-- `version` 0 never collides with a transition (which starts at 1) and sorts
-- before all of them; `system` is the honest actor, because the board wrote this
-- row on behalf of nobody in particular.
INSERT INTO card_events (event_id, card, kind, actor, at, from_state, to_state, reason, version)
SELECT 'backfill:created:' || c.id, c.id, 'created', 'system', c.created_at,
       'idle', 'idle', NULL, 0
FROM cards c
WHERE NOT EXISTS (
    SELECT 1 FROM card_events e WHERE e.card = c.id AND e.kind = 'created'
);
