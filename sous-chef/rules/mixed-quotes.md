# Project level — mixed quote characters

A project that types `"` 7,313 times and `“` 1,330 times has two keyboards or
two editors behind it. No single site is wrong, so the finding names the
project, not a place: each mark, how often, and in which books.

```text
Bemba   Double Edge     " 7,313 · '' 2,455 · “ 1,330 · ” 983
Bemba   Single Inside   ' 503 in 38 books · ` 5 in 2KI, EZK
en_ulb  Single Inside   ' 2,933 in 64 books · ’ 2 in LEV, JOS
BSB     Single Inside   ʼ 2,066 in 61 books · ’ 6 in SNG, LAM
```

Judge: [`../core/src/project.rs`](../core/src/project.rs). Wire:
[`../core/src/codec/README.md`](../core/src/codec/README.md), "The project
section". Messages and identity: `describeProject` and `projectIdentity` in
`galley/`.

## The shared contract, answered once

1. **Observation:** every quote mark of verse text, in two groups from the
   `confusables.txt` skeletons (UCD 17). Single is the skeleton of `'`, and
   Double is the skeleton of `''` plus `"`. A run of exactly two `'` counts as
   one Double `''` rather than two Singles. The one hand-listed exception,
   `MODIFIER_APOSTROPHES`: `ʼ` (U+02BC) and `ʻ` (U+02BB) are letters, so
   confusables leaves them out. They join Single inside a word only, where
   they do the apostrophe's job. At a word's edge `ʼ` is often a real final
   glottal stop beside `'` quotes, so it is not compared there. The substrate
   counts them in its `apostrophes` lane, a letter on both sides, after the
   walk; a chapter without one costs a `memchr`.
2. **Claim:** "this project spells one quote two or more ways."
3. **Not established:** which spelling is right, or that a mix is wrong. A
   project may quote a source verbatim. Inside a word and at a word's edge are
   compared apart, since `don't` and `'Go'` are different decisions.
4. **Conditioning:** group × placement (Inside means a letter on both sides,
   Edge is anything else). Every curly mark of a group (`‘ ’ ‛`, `“ ” ‟`) is
   one style, because a text that opens with one closes with another. Every
   other member is its own style. A finding needs two styles. There is no
   band and no floor.
5. **Map/fold/judge:** the judge reads each book's substrate pairs (a scalar
   with its neighbours' classes), faced runs and `apostrophes`, and the `''`
   stretches come from the runs. Counts add up across chapters,
   so an edited chapter rebuilds to the cold result.
6. **Config:** none. A host suppresses a finding by its identity,
   `v1:pq:<Group>:<inside|edge>`.
7. **Wire:** one entry per (group, placement), with its members ordered by
   count, then atoms. Each member carries its code points, its count and its
   books. There are no sites, so a consumer searches for the marks itself.
   The entry has a kind byte, so mixed normalization can join it later
   without a wire change.
8. **Pinned:** `project/tests.rs` pins the curly among straight, inside
   against edge, `''` as Double, `ʼ` inside but never at an edge and across
   a chapter seam, curly alone silent, one member silent, chapters composing,
   and each group as its skeleton.
   `corpus/tests.rs` pins the round trip and refusals. The galley churn
   alphabet carries `' ’ " “` so resident publication equals cold.
