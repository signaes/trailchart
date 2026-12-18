+++
id = "trailchart-0035"
title = "One hundred and four clones, and which of them own something"
state = "idle"
created = "2026-12-18T01:02:10Z"
+++

Evidence: src carries 104 clone calls. RUST-12 is blunt about why that is a smell rather than a style preference: a clone is how the borrow checker is satisfied without deciding who owns the value, and over-cloning fakes a garbage collector. Some of the 104 are real - a second owner that outlives the borrow, a value crossing a thread - and the work is to tell those from the ones that exist because a function took a reference it could have taken by value, or returned a borrow it could have owned. Work: enable clippy::pedantic's needless_pass_by_value and redundant_clone for the crate, triage what fires, and treat each as a question about ownership rather than a lint to silence. The interesting ones will be at the boundaries: the backend trait returns owned values, the reconciler takes snapshots, and the file writer clones what it serialises. Acceptance: the lint enabled with zero outstanding hits or a written reason per exception; the 104 becomes a number somebody can defend; no API change forced by the exercise, since a clone removed by widening a lifetime is a better answer than one removed by making a caller own a value.
