+++
id = "trailchart-0004"
title = "verify takes no --as, unlike every other verb"
state = "idle"
created = "2026-12-10T22:03:25Z"
+++

Every verb accepts --as so the audit log names the actor; verify hardcodes the human actor instead. Either accept it and compare it against the token identity (403 on mismatch, like claim does) or document that human-only verbs are the deliberate exception.
