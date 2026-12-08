# Project level — number shapes

A Bible that writes `1,000` sixty-three times and `1000` four times has a
number typed two ways. As with quotes, no one site is wrong, so the finding
names the project: each shape, how often, and in which books.

```text
Bemba   4 digits   9,999 63 in 13 books · 9999 4 in NUM, EZR, JER · 9.999 1 in EZK
Bemba   3 digits   999 190 in 19 books · 099 4 in 1SA, 1KI, 1CH, EZR
en_ulb, BSB, bdf_reg, en_ult-fixtures: silent
```

Bemba's `099`s are `50, 070`, `470, 000`, `100, 000` and `1, 017`: a space
typed after the thousands comma, which ends the number at the comma.

Scanner: [`../core/src/words/numbers.rs`](../core/src/words/numbers.rs).
Judge: `number_shapes` in [`../core/src/project.rs`](../core/src/project.rs).
Wire: [`../core/src/codec/README.md`](../core/src/codec/README.md), "The
project section", kind 1. Messages and identity: `describeProject` and
`projectIdentity` in `galley/`.

## The shared contract, answered once

1. **Observation:** every number of verse text with two or more digits, as a
   template. A number is a maximal run of decimal-digit groups joined by one
   separator from `,` `.` `'` `’` or a space separator (ASCII space, NBSP,
   thin, narrow NBSP). A `:` or `-` ends it, so `3:16` is `3` and `16`. A
   separator with no digit after it is not part of it. `9` stands for any
   digit, `0` for a leading zero, and a separator is itself:

   ```text
   1,000 → 9,999    1000 → 9999    1 000 → 9 999    007 → 099
   12 5  → 99 and a lone 5   (a space before a group not 3 long splits)
   ```

   The split keeps `SpaceInNumber`'s sites (hygiene) out of this lane, so a
   site is reported once.
2. **Claim:** "this project writes numbers of this many digits more than one
   way."
3. **Not established:** which shape is right. A text may switch convention
   on purpose (a year beside a count); a lone shape is never compared.
4. **Conditioning:** digit count. Only numbers of the same count are compared
   (`12,000` and `1000` never meet). A count fires when it has two or more
   shapes and one of them falls under the shared ladder's share for that many
   numbers (support floor 5; `DEFAULT_STEPS`). The finding lists every shape.
5. **Map/fold/judge:** the word walk maps each chapter's template counts,
   closing a number at every verse start; the fold merges them per book; the
   judge merges books by template and groups by digit count.
6. **Config:** the shared ladder re-judges it; nothing re-maps. A host
   suppresses a finding by its identity, `v1:pn:<digits>`.
7. **Wire:** one project entry per digit count, members ordered by count then
   template, each with its count and books. A consumer searches each template
   as a regex (`\p{Nd}` per `9`, no digit group joined on either side).
8. **Pinned:** `words/numbers.rs` pins the scanner (groups and separators,
   `:` and `-`, leading zero in any script, trailing separators, the space
   split). `project/tests.rs` pins `1000` among `1,000`s firing, `10,000`
   with `1000` silent, a space-grouped convention alone silent, `007` among
   unpadded firing, `3:16` no four-digit number, and the floor.
   `corpus/tests.rs` and `reader.test.mjs` pin the round trip and the
   refusals; the galley goldens carry one (GEN 3:16, `5000` after four
   `1 000`s).
