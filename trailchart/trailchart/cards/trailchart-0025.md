+++
id = "trailchart-0025"
title = "check refuses a board that still calls its project default"
state = "done"
owner = "hermes"
attempts = 1
created = "2026-12-15T20:35:09Z"
+++

After trailchart-0023 a database migrates itself, and a repository cannot: trailchart/default/ is a directory whose name is the prefix of every card id inside it, so renaming it rewrites ids, and rewriting ids is a decision a human makes with the diff in front of them. Which means the failure mode to design against is silence: a board sitting in trailchart/default/ that check accepts, that status shows, and that quietly reintroduces the name we just retired. So check names it: the directory, the name it should have, and the exact git mv that renames it, because the person reading the message has three seconds and wants the command. Where the rule lives is now known: not in ProjectDir::check, which is handed one project that already passed validation - a trailchart/default/ whose manifest says slug = default agrees with its directory name, so it walks through every existing check as a perfectly ordinary project. The rule belongs in the command that enumerates projects, before it walks them, and it is a statement about the root directory rather than about any one manifest. It must not offer to do it, and it must not adopt the directory as main: an id rewrite done by a tool on a hunch is how a log starts lying. Acceptance: check exits non-zero on a board holding trailchart/default/, printing the git mv and the card ids that will change; a board holding trailchart/main/ is silent; the message survives --json; and the same file with the same content under any other slug is untouched, so this is a rule about one name, not a general suspicion of directories.
