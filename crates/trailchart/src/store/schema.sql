-- trailchart schema. Applied idempotently on every open.

CREATE TABLE IF NOT EXISTS cards (
    id               TEXT PRIMARY KEY,
    title            TEXT NOT NULL,
    body             TEXT,
    state            TEXT NOT NULL,
    owner            TEXT,
    lease_expires_at INTEGER,
    blocked_on       TEXT,
    blocked_reason   TEXT,
    depends_on       TEXT,
    attempts         INTEGER NOT NULL DEFAULT 0,
    reopens          INTEGER NOT NULL DEFAULT 0,
    version          INTEGER NOT NULL DEFAULT 1,
    verified_at      INTEGER,
    created_at       INTEGER NOT NULL,
    updated_at       INTEGER NOT NULL
);

CREATE TABLE IF NOT EXISTS card_events (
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
    UNIQUE(event_id),
    UNIQUE(card, version)
);

CREATE TABLE IF NOT EXISTS tokens (
    token_hash TEXT PRIMARY KEY,
    agent      TEXT NOT NULL,
    scope      TEXT NOT NULL,
    created_at INTEGER NOT NULL,
    revoked_at INTEGER
);

CREATE INDEX IF NOT EXISTS card_events_card ON card_events(card, seq);
CREATE INDEX IF NOT EXISTS cards_state ON cards(state, lease_expires_at);
