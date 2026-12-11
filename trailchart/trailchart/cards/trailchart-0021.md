+++
id = "trailchart-0021"
title = "check-leaks delegates to leakguard instead of reimplementing it"
state = "idle"
created = "2026-12-11T13:58:35Z"
+++

scripts/check-leaks.sh reimplements, in shell and grep, the generic detectors that leakguard now implements with tests: private IPv4 literals, absolute home paths, token-shaped strings, plus a private denylist read from a file outside the repository. Two implementations of one rule is two answers, and the one in CI is the one nobody tests. This card makes the gate call leakguard and keeps no second opinion. It is blocked on leakguard being able to be told what is not a leak: its own checkout fails its own scan with 24 findings, every one a fake address in a test fixture, and a repository with a 127.0.0.1 in a Dockerfile will fail the same way. Until there is an exemption for fixture paths and for loopback addresses, wiring the gate to it makes the gate red for the wrong reason, and the first thing anyone does with a gate that cries wolf is disable it. So the order is: leakguard gains the exemption, then this card lands. Acceptance: the gate runs leakguard over the tree and over the history, the shell detectors are deleted rather than left alongside, a deliberately planted fake address still fails the build, and the denylist path stays outside the repository.
