# `sous_core::substrate`

The Level 1b walk. What the counts are *for* — the G0–G3 ladder, run history,
rarity — is [`../../rules/character-inventory.md`](../../rules/character-inventory.md);
this file is the observation's shape and the two arguments behind it. It
implements charter invariants 2–4, 7, and 8, and the roadmap's Stage 3 rule of
thumb: **one scalar walk per chapter**.

## Layout

`mod.rs` holds the keys, the row, `Substrate`, and `BookAggregate`. `walk.rs`
is the per-chapter scan; `fold.rs` merges chapter rows across a seam;
`tests.rs` covers both through the public row/aggregate surface.

## The row

One `ChapterRow` per chapter, every lane a sorted vector of plain scalars.
Nothing borrows, nothing hashes, nothing carries a coordinate.

| lane | key | value | bytes/entry | answers |
| --- | --- | --- | --- | --- |
| `scalars` | `ScalarKey` (a scalar, or the pooled `DIGITS`) | count | 8 | absolute rarity, the dense census, every denominator |
| `pairs` | `(ScalarKey, prev outer, next outer)` | count | 12 | G0 placement, and G1 once conditioned by `runs` |
| `runs` | the run's scalar sequence, digits excluded, and its `Facing` when it holds a directionless quote, or `Inside` when it is mixed and between letters | count | 16 + 4/atom | run composition, G2/G3 neighbours inside a run, which reversal is comparable, a run inside a word |
| `follows` | `FollowKey`: the last glyph that does not ride, and whether a quote or a closing bracket stood between | upper/lower/uncased | 16 | the terminal table the word channels read, and `Channel::SentenceStart` reading it the other way |
| `hygiene` | — | one `HygieneFinding` per site | 16/site | hygiene's four scalar classes, with exact spans |
| `spaces` | — | one `SpaceRun` per interior run of 2+ spaces, and the mark before it | 24/site | `DoubleSpace` and `DoubleSpaceAfterSentence` sites |
| `spacing` | the handoff's glyph | single, double | 12 | the sentence-spacing vote |
| `verses` | `VerseKey` | grapheme count + the projected span | 20/verse | the target half of the source comparison ([`proportionality.md`](proportionality.md)) |
| `lead`, `trail` | — | one open edge each | 24 each | the seam (below) |
| `apostrophes` | `ʼ`, `ʻ` | each between two letters | 8 | the one hand-listed member of the mixed-quotes Single group (`rules/mixed-quotes.md`) |
| `scalar_count`, `word_count` | — | — | 8 | denominators and the Stage 4 word seam |

`size_of::<ChapterRow>()` is 208 B; the rest is what the lanes own.
Measured over the committed tier (the ignored oracle in
`tests/substrate_reference.rs` prints it): median **1,020 B**, p90 **1,348 B**,
per-corpus medians 884 B (Spanish) to 1,720 B (Greek). The budget is 1.5 KB
median, 2 KB p90. The facing byte is most of the last 40 B of median: a run
entry is 16 B, not 12, and a quoted sequence seen two ways is two entries.

Seven shapes are deliberate:

- **Letters are counted.** A Hawaiian `z` has to be able to reach the rarity
  roster, so the census is dense. It is also the single biggest lane —
  Greek's 107 distinct scalars per chapter are 856 of its 1,768 bytes.
- **A handoff is credited to the last glyph that does not ride.**

  ```text
  a, B         (',', bare)       upper 1
  c, \u{201C}D        (',', quoted)     upper 1    the quote rides and marks it
  D, (e        (',', bare)       lower 1    an opening bracket rides and marks nothing
  e.) f        ('.', bracketed)  lower 1    a closing bracket rides and marks it
  e \u{201C}f g\u{2019}h    nothing                     a letter closes the chain
  ```

  Each slot decides once whether it rides, off `unicode::Pool` and
  `unicode::closes`; a digit or a mark clears the chain. The key packs
  `glyph << 2 | bracketed << 1 | quoted`, so a lane sorted by key is sorted by
  glyph first. That is the claim [`sites.md`](sites.md)'s
  sentence-start rule has to reproduce exactly, since the count oracle
  compares the two.
- **A run holding `"` or `'` records which way it faces.** The run's outer
  context decides, so no language is named:

  ```text
  Manasseh'."⏎    Letter · Edge      Closing
  "...Zahab       Space · Letter     Opening
  don't           Letter · Letter    Inside
  \q "... Zahab   Edge · Space       Unknown
  ```

  A run of two or more distinct marks with a letter on each side is
  `Inside` whatever it holds, since only the run knows it sits in a word; any
  other run without a straight quote has no facing:

  ```text
  mbu,;Sinjila    Letter · Letter    Inside
  he said, Go     Letter · Space     none
  c,,d            Letter · Letter    none (one mark)
  ```

  One sequence seen with two facings is two entries that share their atoms.
  A chapter edge reads `Edge`, the way a run never straddles a seam, so the
  fold merges runs by sequence and facing and resolves nothing.
- **`run_lengths` is derived, not stored.** The rule wants each glyph's own
  run history; the run *sequences* already carry it exactly, so
  `ChapterRow::run_lengths()` decomposes them on read rather than the row
  paying ~260 B a chapter to say the same thing twice.
- **The `verses` lane is the second exception to "sites are absent", and the
  cheapest one.** Length proportionality needs each verse's grapheme count and
  the span a row over it would name. Both are free here — the walk already has
  the chapter's text and `ChapterInput::verses` — and neither can be
  reconstructed later without reading text again, since a reference retains
  none. The lane is 20 B per verse, about 620 KB over a whole Bible's 31k
  verses; a chapter with no verse rows carries an empty box and 16 inline
  bytes. Counting is the shipped atom rule (`unicode::atoms::count_atoms`),
  the same one the reference side uses, so the two never disagree about what a
  grapheme is.
- **The `hygiene` lane is the one exception to "sites are absent".** Every
  other lane is a count, and D2 rescans retained text for the spans behind a
  count. Hygiene cannot: deciding that a mark is *free* or a format character
  *misplaced* needs the neighbour classes the walk already holds, so a rescan
  would repeat that logic, and a count-only row would flag every Indic chapter
  — marks are everywhere — and rescan them all, which is the second walk the
  roadmap forbids. The claim is deterministic and config-free, hits are rare
  (11 sites over the whole committed tier), and an empty lane costs the row 16
  inline bytes. `hygiene::ScalarSites` is the machine; `hygiene.md` has its
  semantics.
- **Digits pool wherever a scalar is a key, and are never run atoms.** Charter
  invariant 7 is one judging lane, so `12,345` and `१२,३४५` are the same pair
  triple. But a digit *breaks* a run and joins none, so `600,000` is a lone
  comma with `prev = Digit next = Digit` rather than a mixed run of six, and
  `130.` is a period standing alone rather than a mixed run of four. `runs`,
  `run_lengths`, G1, and G3 never see a digit; `scalars`, `pairs`, `follows`,
  and `OuterClass::Digit` all still do. `is_run_atom` is that narrower
  predicate, beside `is_nonletter`, which still defines the inventory.

Glue is the mirror rule: a Mark or extender is never a scalar, a pair member,
or a run atom (charter invariant 8), but it still *reads* as `Letter` when a
neighbour asks, because it rides its base.

## Why intern, and why the table is per call

The walk counts pairs, runs, and follows into arrays indexed by a dense
chapter-local id, then resolves ids back to scalars once, at the end. The
alternative is hashing a `(scalar, prev, next)` triple per nonletter, which is
a hash and a probe on the hot path instead of `slots[id].pairs[prev * 5 +
next] += 1`.

Interning is cheap because it is only over *nonletters*: 5–13 distinct per
chapter across the tier. ASCII nonletters take a `[u32; 128]` direct table,
the pooled digit lane a single slot, and only non-ASCII punctuation reaches an
`FxHashMap`.

The dense *inventory* — every scalar, letters included — is a different
problem: 48 distinct per English chapter but 132 for Amharic and 107 for
Greek, and every scalar touches it. It is a `[u32; 128]` ASCII array plus a
512-slot open-addressed table that never fills past half, so a probe lands
first try and an empty slot always ends the chain. What the table declines
once it is half full falls back to an `FxHashMap`. Measured: that table is
worth ~14% on Amharic and nothing on Latin.

All of it is allocated per call and dropped at the end of `map`. `map` takes
`&self` and the pass must be `Sync`, so a thread-local or a `RefCell<Scratch>`
would either be a lie about sharing or a lock on the parallel path. The cost
of allocating per call is measured, not assumed: **~11 allocations and ~16
allocator operations per chapter**, most of them the output lanes. If
that ever shows, the smallest fix is a `map_with(&mut Scratch)` on a separate
trait method that a serial host may call and the parallel path ignores — not
hidden shared state.

The hot per-scalar state is a separate small `Hot` local rather than fields on
the counter struct. Every counter write goes through a heap pointer, and a
compiler that finds the walk state behind the same `&mut` reloads all twelve
fields after each one. Hoisting it out was worth 20–27% on every corpus.

The eight-byte SWAR ASCII lane has hysteresis: it re-arms only after 32
consecutive ASCII scalars. Without that, non-Latin text pays the chunk test on
every chunk and loses more than the chunk saves — the failure mode measured in
[`../../evidence.md`](../../evidence.md) and kept in
[`../../experiments/`](../../experiments/). Inside that lane the site machine
is reached through one branch, `ScalarSites::pending()`, because no ASCII
scalar is a mark, a format character, a noncharacter, or U+00A0.

## The seam, and the two open edges

A chapter map may not read its neighbours (charter invariant 4), but three
facts genuinely straddle a `\c`:

```text
chapter k  "… good."          chapter k+1  "Then he …"
                    └── trail ──┴── lead ──┘
  pair    ('.', Letter, Edge)      →  ('.', Letter, Letter)
  follow  ('.', bare) open         →  ('.', bare) upper 1
  word    "good" ended             →  no join; two words
```

So the row records two open edges and the fold resolves them:

- `outer` — the edge scalar's own class, which is all the neighbour needs.
  A line break reads `Edge` ([`OuterClass::of`](mod.rs)), so a side whose
  neighbour is one already holds its answer and the seam moves no pair
  there; the follow still crosses, `one.\n | Two` hands `.` a capital.
- `open_pair` — the edge scalar when it is a nonletter, with the one neighbour
  class it already knows. The fold decrements the triple that names `Edge`
  and increments the resolved one.
- `open_follow` (trailing) — the handoff context still waiting for a letter
  at the chapter end.
- `edge_case` (leading) — the casing of the first scalar that is neither
  whitespace, quote, nor bracket, when it is a letter. Paired with the
  previous chapter's `open_follow`, that is the follow the seam swallowed.
- `edge_marks` (leading) — whether a quote or a closing bracket stood before
  that letter, so the follow arrives marked: `one, | \u{201C}Two` is
  `(',', quoted)` and `one. | ) two` is `('.', bracketed)`, as unsplit.
- `blank` (trailing) — the chapter held only whitespace, quotes, and brackets,
  so the previous chapter's `open_follow` survives it, marked by whatever
  quote or closing bracket it held.

The fold carries that trailing edge, `Default` at every book — seam state is
the fold's own and nothing crosses a book. Two cases need saying: an **empty**
chapter is not a neighbour at all, so the carried edge passes through it
untouched; and a **one-scalar** chapter is its own lead and trail, so the
trailing edge inherits the `prev` its leading fix just resolved.

One thing is deliberately *not* stitched: a nonletter run that straddles the
seam stays two runs. That is the same ruling hygiene makes for a control run
abutting a masked `\c`, and it is what `a_run_straddling_a_seam_stays_two_runs`
pins.

`fold_book` merges every counting lane by sorted merge — one pass, no hashing,
and the same result whether a row came from a cache or from this call, which is
what makes an incremental analysis equal a cold one. It rebases the `hygiene`
lane by each chapter's projected start and joins nothing: a chapter edge is an
edge of text for a site, which is what keeps the lane equal to the
whole-chapter scan it replaced.

`Substrate::judge` publishes that lane off the `BookAggregate`, one book at a
time in `BookIndex` order, then judges the counts beside it into the corpus's
pattern table. `Substrate::locate` follows: it rescans each book's current text
for the patterns that book's own counts hold and pushes one `Convention` row
per matching run. That is the other half of "sites are absent from stored
observations" — the rescan is the site lane every counting lane goes without,
and `sites.md` is the machine.
