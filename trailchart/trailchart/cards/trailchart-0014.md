+++
id = "trailchart-0014"
title = "A commit that stages paths can sweep another agent's index"
state = "idle"
created = "2026-12-11T01:26:27Z"
+++

4799793 was meant to commit one card file. It ran git add <path> followed by git commit, and git commit writes the whole index - which the child working in the same worktree had already filled with 61 staged renames. The result is a commit that does not build on its own: the renames without the new crate manifest. The next commit fixes the tree, but the intermediate one stays red for anyone bisecting or trusting a per-commit CI. Resolution: 1) make the rule explicit and enforceable - when you mean only these paths, commit with a pathspec (git commit -- <paths>), which bypasses the index instead of flushing it; 2) a shared worktree is a shared index, so a parent must not commit while a child is working, or the child must use a separate worktree; 3) record both in AGENTS.md next to the rule that work starts on a card, because this is the same failure in a different coat: the repository told a story that was not true. Not doing: rewriting the commit, which is the standing rule.
