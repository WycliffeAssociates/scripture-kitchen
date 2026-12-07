# Level 1a — deterministic hygiene

Hygiene finds text states that are mechanically suspect independent of
language convention. It walks projected content at high speed and coalesces
maximal same-class runs. Deterministic lane: enable or disable, no bands, no
support floor, save `DoubleSpaceAfterSentence`, which a corpus vote gates.

Scan implementation: [`../core/src/hygiene.md`](../core/src/hygiene.md).
Wire lanes: [`../core/src/codec/README.md`](../core/src/codec/README.md).

## The shared contract, answered once

1. **Observation:** maximal same-class runs of the checks below, in projected
   content.
2. **Claim:** "this content contains bytes that are mechanically suspect."
3. **Not established:** intent. A tab-separated table or an escaped-backslash
   convention is content the reviewer may accept.
4. **Conditioning:** none. Every hit is its own evidence.
5. **Map/fold/judge:** the scan over one chapter's masked text is the whole
   observation; the fold only rebases it and carries no seam state, so a run
   is maximal within its chapter and a run abutting a masked `\c` marker is
   two findings by design. Judging is unconditional.
6. **Config:** none changes observations; enablement only filters.
7. **Wire:** class and site ride lane A, run length lane B; the span is the
   run, snapped out to grapheme-atom edges, and the site says where in it the
   run sits (`../core/src/codec/README.md`, "The hygiene site").
8. **Pinned:** the tests named in each row below.

## Checks

Every emitted span is snapped out to grapheme-atom edges, so a finding never
splits a rendered grapheme (charter invariant 6). A run whose scalars hang off
a base therefore publishes a span one atom wider than its code-point count.

### Byte-pattern checks — no Unicode data

| check | observation | silent when | pinned by |
| --- | --- | --- | --- |
| `C0Control` | a C0 control run | tab, LF, and the CR of a valid CRLF pair | `two_hundred_twenty_three_nuls_produce_one_finding_spanning_the_run`, `tab_and_lf_pass_while_other_c0_and_del_are_runs_by_class` |
| `Delete` | U+007F | — | `tab_and_lf_pass_while_other_c0_and_del_are_runs_by_class` |
| `C1Control` | U+0080..=U+009F | the `C2` lead introduces any other scalar | `c1_and_replacement_runs_confirm_their_continuation_bytes` |
| `ReplacementChar` | U+FFFD | the `EF` lead introduces any other scalar | `c1_and_replacement_runs_confirm_their_continuation_bytes` |
| `StrayCarriageReturn` | CR not followed by LF | inside CRLF | `crlf_is_silent_and_a_stray_cr_is_reported` |
| `StrandedBackslash` | a backslash in content | Onion masked it out as a marker | `backslashes_in_content_are_reported_as_a_run` |
| `ConflictMarker` | a line-initial run of three or more `<`, `=`, or `>`; the whole line is the span | mid-line, or a run shorter than three | `conflict_markers_are_line_initial_runs_of_three_or_more` |

### Classifier-dependent checks

These read `sous-core::unicode` bits rather than approximating them with byte
rules, and each makes only a deterministic claim. They ride the Level 1b
substrate walk rather than a scan of their own — one scalar walk per chapter —
and come out in the chapter row's `hygiene` lane; the tests below live beside
it in `core/src/substrate.rs`.

| check | observation | silent when | pinned by |
| --- | --- | --- | --- |
| `Noncharacter` | `U+FDD0..=U+FDEF`, every `U+xxFFFE`/`U+xxFFFF` | — | `noncharacters_are_reported_as_runs` |
| `FreeCombiningMark` | a `Mark` whose preceding scalar is absent, whitespace, a control, or a non-glue format character | the mark has a base — a decomposed grapheme is ordinary text | `a_decomposed_graphemes_combining_mark_is_not_a_free_mark`, `a_bare_combining_mark_after_a_space_or_at_the_start_is_reported` |
| `MisplacedFormat` | a `Cf` scalar outside any glue position | ZWJ/ZWNJ or ZWSP between letters, or a Prepend introducing what follows it — each is doing its defined job (ZWSP is the word space of scripts written without spaces) | `zwj_and_zwnj_between_letters_are_silent`, `a_zero_width_space_between_letters_is_a_word_break`, `a_stray_byte_order_mark_mid_text_is_reported` |
| `NoBreakSpace` | U+00A0 beside other whitespace, or at an edge of the analyzed text | NBSP inside a phrase, which is convention rather than damage | `nbsp_speaks_only_where_the_claim_is_deterministic` |

### Space runs

Two or more U+0020 in a row with a non-space scalar on each side, found in
the substrate walk's chapter text (`core/src/hygiene/spaces.rs`). The fix
keeps one space (`lone_is_silent` is always set).

| check | observation | silent when | pinned by |
| --- | --- | --- | --- |
| `DoubleSpace` | an interior run not after a sentence's end | the run touches a line break, a tab, an NBSP, a chapter edge, or a verse edge (`\v 2  text` is onion's `delimiter-single`, a run before `\v` its `trim-text-edges`); galley also drops a run that crosses removed markup (`word \f …\f* next`) | `a_double_space_mid_sentence_fires_and_keeps_one`, `a_run_touching_a_verse_edge_or_a_line_break_is_not_interior`, `spaces_beside_a_no_break_space_are_left_to_no_break_space`, `a_space_run_across_a_marker_publishes_nothing` |
| `DoubleSpaceAfterSentence` | the same run after `. ? ! :` or a glyph the terminal table forces bare, through any closing quotes and brackets | the corpus's own doubles there are not its minority: doubles over single plus double spaced handoffs from those glyphs to a letter reach `sentence_spacing.max_bp` (2,000), or singles are under `sentence_spacing.singles_min` (20); off with `sentence_spacing.enabled` | `a_double_space_after_a_sentence_fires_where_one_is_the_habit`, `a_corpus_that_types_two_spaces_after_every_sentence_is_silent` |

```text
according to the  will of God          DoubleSpace
elders,  your brothers                 DoubleSpace       // a comma ends no sentence
'A hundred baths of olive oil.'  He    DoubleSpaceAfterSentence, in en_ulb (one space is the habit)
Go now.  Then come.  Why?  So it is.   silent: two spaces are the habit
```

The one hygiene class with settings, so the one whose code has a check
(`SentenceSpacing`). A character marker's text is unwrapped into the
projection, so `\w word\w*  next` reads as `word  next` and fires. A tab or
U+3000 is no member and no interior neighbour.

### Word shapes

Shapes no orthography writes on purpose, found inside the word walk's words
and letterless digit runs (`core/src/hygiene/shapes.rs`, driven from
`core/src/words/walk.rs`) and published from the `Words` pass. A host that
proves a language writes one (tone digits, Dutch `IJ`) suppresses it. A site
whose word or number a verse edge cuts is silent; galley drops a held Shift
whose two capitals removed markup splits. None has a fix.

| check | observation | silent when | pinned by |
| --- | --- | --- | --- |
| `DigitInWord` | a run of `Nd` digits with a letter on both sides in one word; the span is the digits | the digits open or close the word (`3rd`, `ab12`); a superscript or subscript tone digit is glue, not `Nd` | `a_digit_between_two_letters_of_a_word_fires_on_the_digits`, `a_digit_at_either_end_of_a_word_is_not_inside_it`, `a_superscript_tone_digit_is_glue_and_not_a_digit` |
| `DigitBeforeCapital` | a digit run opening a word, then a capital (`Lu`, `Lt`) and one more letter; the span is the digits | a lowercase letter follows (`1st`, `2e`, `1er`), the capital is the word's last letter (`3K`), or a letter precedes the digits, which is `DigitInWord` | `a_number_run_into_a_capitalized_word_fires_on_the_number`, `a_number_before_a_lowercase_ending_or_a_lone_capital_is_silent`, `a_number_inside_a_word_before_a_capital_is_a_digit_in_a_word` |
| `SpaceInNumber` | two digit runs with exactly one `Zs` scalar between them, the second not three digits long (`1 2345` fires); the span is the space | the second group is three digits (`1 000`, `12 000 000`), the gap is two scalars, a line break or a tab, or the second run holds a letter (`12 5th`) | `a_space_before_a_group_not_three_digits_long_fires_on_the_space`, `a_thousands_group_two_spaces_or_a_line_break_is_silent` |
| `HeldShift` | a word whose first two letters are capitals and third lowercase (`LOi`); the span is the two capitals, so the site text is the key a host suppresses by (`hygieneSubjectIdentity`, `v1:hs:HeldShift:IJ`) | all capitals (`LORD`, `MOSes`), three capitals before a suffix (`DILAVAule`, how bdf writes the divine name), a word of two capitals (`IJ`), title case, `McDonald`, or an uncased script | `two_capitals_then_a_lowercase_letter_fire_on_the_capitals`, `all_caps_title_and_mcdonald_shapes_are_silent`, `three_capitals_before_a_suffix_and_a_two_capital_word_are_silent`, `a_held_shift_span_takes_the_mark_riding_the_second_capital` |

```text
ukuti temibe3le yandi        DigitInWord         "3"
\v 33 33No bufumacumi        DigitBeforeCapital  "33"   // the verse number typed twice
1 23   12\u{a0}5              SpaceInNumber       " "  "\u{a0}"
YAwe  LOi  IJsland           HeldShift           "YA"  "LO"  "IJ"
1st  1 000  LORD  McDonald   silent
```

A held-Shift word is in no casing row, so the casing lane's `Mixed` row on
`LEsa` steps aside for the one `HeldShift` finding; the word still counts
toward its doubled denominator
(`a_held_shift_is_left_to_hygiene_and_no_casing_row_counts_it`).

Verse text only: through the Onion producer a note, a cross reference and a
heading never reach the walk, so `\x - \xt 1Sam 3:4\x*` is silent
(`word_shapes_fire_in_verse_text_and_never_in_a_note_a_cross_reference_or_a_heading`,
`a_site_reaching_across_a_verse_edge_is_silent`).

Cross-cutting: `clean_multilingual_text_is_silent` and
`every_emitted_span_lies_on_atom_boundaries`.

### Bracket pairing

`UnclosedBracket` and `UnopenedBracket` pair Unicode's brackets across a
book, within a verse cap. They are the one stack-shaped check:
[`delimiter-pairing.md`](delimiter-pairing.md).

## Required examples

- 223 contiguous NUL bytes produce one finding spanning the run.
- CRLF is silent; a stray CR is reported.
- A backslash in masked-out USFM markup is silent; a stranded backslash in a
  content span is reported.
- A line-initial `<<<<<<< ours` line is reported; the same text mid-line is
  not.
- A decomposed grapheme's combining mark is not mistaken for a free mark; a
  bare U+0301 after a space is reported.
- ZWJ and ZWNJ between Indic letters are silent; a joiner with nothing to
  join is reported.
- U+FDD0 is reported; U+FFFD keeps its own class.
- A stray U+FEFF mid-verse is reported; NBSP inside a French phrase is not.

## Deferred

- **NBSP leading or trailing a *verse*.** The walk sees one chapter, so "edge"
  currently means the edge of that chapter's text. The verse-grained form
  waits for a verse-aware walk.

## Not hygiene's job

Marker validity, empty marker structure, chapter/verse ordering, and metadata
consistency are Onion/editor responsibilities — see
[outside-sous.md](outside-sous.md). Through the Onion producer this includes
any lone backslash: Onion lexes it as a marker, well-formed or not, and masks
it out, so only a `\\` pair reaches Sous as content. A vref producer keeps
every backslash as content. "Empty verse content" may become a Sous check only
when Onion has already established a valid verse anchor and exposes an empty
analyzable unit.
