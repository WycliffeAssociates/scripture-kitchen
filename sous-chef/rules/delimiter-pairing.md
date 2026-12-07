# Level 1a — bracket pairing

A bracket that never closes, or a close with no open, is usually a lost
keystroke. Unicode's `Bidi_Paired_Bracket` table says what pairs with what, so
the check needs no corpus vote. It is on by default and has no bands.

```text
[Jesus rose early ... signs.]   MRK 16:9–20, twelve verses   silent
[Then everyone ... sin no more.]   JHN 7:53–8:11, across a chapter   silent
uko[oma                         UnclosedBracket    "["
Selah)                          UnopenedBracket    ")"
( a [ b ) c ]                   UnclosedBracket "["   UnopenedBracket "]"
"a 「b ｢c «d                    silent: a quote is no bracket
```

Scan and stack: [`../core/src/hygiene/brackets.rs`](../core/src/hygiene/brackets.rs),
fed from the word walk (`../core/src/words/walk.rs`).

## The shared contract, answered once

1. **Observation:** every scalar of verse text that `Bidi_Paired_Bracket`
   pairs, as one mark: its span, its verse's ordinal, its pair and whether it
   opens. Pairs with a `Quotation_Mark` side (`「」 『』 ｢｣`) are left out, which
   leaves 61 (`testdata/ucd/BidiBrackets.txt`, generated into
   `unicode/pools.rs`).
2. **Claim:** "this bracket has no partner within the verse cap."
3. **Not established:** where the partner belongs. A crossed `( [ ) ]` names
   the inner open and the late close. That is one reading of two possible
   mistakes, and it is pinned.
4. **Conditioning:** none. A bracket is never learned per corpus. Quotes
   are out entirely, since their roles are ambiguous and apostrophes sit inside
   words.
5. **Map/fold/judge:** a chapter's observation is its marks in chapter
   coordinates, with ordinals from the chapter's verse rows. The fold
   concatenates them, rebasing spans and adding the verse rows of the chapters
   before. That composition is exact, so one edited chapter rebuilds to what a
   cold run publishes. The judge runs one stack over the book's marks:
   - A close searches the stack top-down for its pair. The opens above the
     match are unclosed, and the match pops.
   - A close with no match is unopened.
   - An open expires unclosed once a mark stands `max_verses` verses past it,
     and at the end of the book.
   - The stack holds `BRACKET_DEPTH` (8) opens. A deeper open drops the oldest
     open and stays silent about it, and an unmatched close is silent until that
     lost open would have expired. A truncated stack never names a bracket.
6. **Config:** `brackets.enabled` (on) and `brackets.max_verses` (20; a pair
   spans at most that many verses, its own included). Both act at judging, and
   neither changes the observation.
7. **Wire:** hygiene classes `UnclosedBracket` (17) and `UnopenedBracket` (18)
   on lane A. They are append-only, so `FORMAT_VERSION` stays. The span is the
   bracket. A host suppresses by pair: `hygieneSubjectIdentity` gives
   `v1:hs:Bracket:()`. The settings check is `Brackets`.
8. **Pinned:** the tests below.

## Checks

| check | observation | silent when | pinned by |
| --- | --- | --- | --- |
| `UnclosedBracket` | an open that no close of its pair meets before the cap, the book's end, or a close of an outer pair | its close comes within `max_verses` verses, across chapters too; its context was lost to the depth bound | `a_close_with_nothing_open_and_an_open_never_closed_are_named`, `a_stray_open_inside_a_pair_is_named_and_the_pair_still_closes`, `a_pair_twelve_verses_long_closes_and_an_open_expires_at_its_twenty_first_verse`, `an_open_carries_across_a_chapter_break` |
| `UnopenedBracket` | a close with no open of its pair on the stack | an open of its pair is anywhere on the stack; an open was dropped for depth and has not yet expired | `a_crossed_pair_names_the_inner_open_and_the_late_close`, `a_stack_past_its_depth_never_names_what_the_lost_open_decided`, `a_close_is_named_again_once_every_lost_open_has_expired` |

The rest of the behaviour is pinned by these tests:

- `nested_pairs_of_every_kind_are_silent`, `a_quote_is_no_bracket` and
  `switched_off_names_nothing`.
- `every_paired_bracket_but_a_quote_answers_with_its_pair` (the table).
- `a_bracket_pairs_across_a_chapter_and_never_in_a_note_or_a_heading` and
  `editing_one_chapter_names_the_brackets_a_cold_run_names` in galley.
- The identity test in `sous-chef/messages.test.mjs`.

Verse text only: a note, a cross reference and a heading never reach the word
walk, so a bracket in `\f`, `\x` or `\s` is neither an open nor a close.
