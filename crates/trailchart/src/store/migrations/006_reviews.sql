-- Review is an annotation on a done card, not a fifth state.
--
-- The card keeps its state and version; the review records who read it, when,
-- which version they read and the evidence they offered. A later transition
-- bumps version and clears these columns, so a stale review can never be
-- mistaken for a current one.
ALTER TABLE cards ADD COLUMN reviewed_by TEXT;
ALTER TABLE cards ADD COLUMN reviewed_at INTEGER;
ALTER TABLE cards ADD COLUMN reviewed_version INTEGER;
ALTER TABLE cards ADD COLUMN evidence TEXT;

-- A review event annotates the version it read without moving that version,
-- so the transition to done and the review share one (card, version) pair. The
-- old UNIQUE(card, version) would refuse the annotation, so rebuild the event
-- table without it; UNIQUE(event_id) still makes retries idempotent.
CREATE TABLE card_events_new (
    seq        INTEGER PRIMARY KEY AUTOINCREMENT,
    event_id   TEXT NOT NULL,
    card       TEXT NOT NULL REFERENCES cards(id),
    kind       TEXT NOT NULL,
    actor      TEXT NOT NULL,
    at         INTEGER NOT NULL,
    from_state TEXT NOT NULL,
    to_state   TEXT NOT NULL,
    reason     TEXT,
    version    INTEGER NOT NULL,
    UNIQUE(event_id)
);
INSERT INTO card_events_new (seq, event_id, card, kind, actor, at, from_state, to_state, reason, version)
SELECT seq, event_id, card, kind, actor, at, from_state, to_state, reason, version
FROM card_events;
DROP TABLE card_events;
ALTER TABLE card_events_new RENAME TO card_events;
CREATE INDEX IF NOT EXISTS card_events_card ON card_events(card, seq);
