+++
id = "trailchart-0009"
title = "The local database path: sensible defaults, overridable"
state = "idle"
created = "2026-12-10T23:42:39Z"
+++

Something has to answer where a database lives when one is requested and no path is given. Precedence: 1 --db <path> (and --db :memory:), 2 TT_DB, 3 <repo>/.trailchart/trailchart.db when the directory is inside a repo that has trailchart/ (a derived cache, gitignored, deletable), 4 XDG_DATA_HOME/trailchart/trailchart.db on Linux, ~/Library/Application Support/trailchart/ on macOS, %LOCALAPPDATA%/trailchart on Windows, 5 ~/.local/share/trailchart/trailchart.db as the fallback and the place today's database already is, never moved silently. Tier 3 is what makes the database an index over the files instead of a second board, and it only makes sense once files are primary; it needs tt reindex --dir . to rebuild from them so deleting the cache is always safe. Tests: a table over the tiers with the filesystem faked, and one that the fallback equals the path existing users already have.
