-- A token used to name only an agent; now it names an agent and, for agents, one
-- project. NULL is not "the default project": it means unbound, which is how
-- every token minted before this migration keeps working untouched. A human
-- token ignores the column, because a human spans the board.
ALTER TABLE tokens ADD COLUMN project TEXT;

CREATE INDEX IF NOT EXISTS tokens_agent ON tokens(agent, project);
