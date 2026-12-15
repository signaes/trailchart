-- The unnamed project is called main.
--
-- Renaming it is not cosmetic: the slug is the prefix of every card id, so the cards
-- and the events that name them move together or the log points at cards that are not
-- there. A repository holding `trailchart/default/` is a different problem, and a
-- human solves it with the diff in front of them; this migration only repairs the
-- database, where the ids are rows rather than filenames. The column that binds a
-- card to its project is `project_id`, an integer that keeps pointing at row 1, so
-- only the slug and the ids need to move.
PRAGMA defer_foreign_keys = ON;

UPDATE card_events SET card = 'main-' || substr(card, 9) WHERE card LIKE 'default-%';
UPDATE cards SET id = 'main-' || substr(id, 9) WHERE id LIKE 'default-%';
UPDATE projects SET slug = 'main', title = 'Main' WHERE slug = 'default';
