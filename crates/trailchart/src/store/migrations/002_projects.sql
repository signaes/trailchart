-- Projects partition the board. Every card belongs to exactly one, and the
-- default project keeps boards created before this migration working unchanged.
CREATE TABLE IF NOT EXISTS projects (
    id         INTEGER PRIMARY KEY,
    slug       TEXT NOT NULL UNIQUE,
    title      TEXT NOT NULL,
    created_at INTEGER NOT NULL
);

INSERT OR IGNORE INTO projects (id, slug, title, created_at)
VALUES (1, 'default', 'Default', 0);

-- No REFERENCES clause: SQLite refuses to add a column that is both NOT NULL and
-- a foreign key, and the alternative is rebuilding `cards`. The store resolves
-- the project before every write, and the index keeps the column useful.
ALTER TABLE cards ADD COLUMN project_id INTEGER NOT NULL DEFAULT 1;

CREATE INDEX IF NOT EXISTS cards_project ON cards(project_id, state);
