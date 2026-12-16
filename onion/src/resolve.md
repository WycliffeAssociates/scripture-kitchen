# Resolve: an address to its place in one text

```text
toc.resolve(source, GEN)          → found 0..len
toc.resolve(source, GEN 0)        → found 0..8          the front matter (the intro), chapter row 0
toc.resolve(source, LUK 1:2)      → found over `\v 1-2`, covers LUK 1:1-2
toc.resolve(source, LUK 1:2)      → missing verse within 1's span, when the text has `\v 1,3`
toc.resolve(source, LUK 30)       → missing chapter
toc.resolve(source, LUK 3)        → ambiguous [first \c 3, second \c 3]
```

```rust
Toc::resolve(&self, source: &str, address: &Address) -> Resolution

Resolution::Found { span, opening, covers, coarser, para }
Resolution::Missing { missing: Intro | Chapter | Verse, within: Option<span> }
Resolution::Ambiguous(Vec<Candidate { span, opening, para }>)
```

Every answer comes from the one text's `Toc`, never a silent nearest. The
address's book is the caller's to match: resolve answers for this text.
Offsets are UTF-8 bytes into `source`, half-open. The cases, as data any
language can run, are `testData/resolve/cases.json`; every rule below is one or
more of them, named in quotes.

Spans follow the `Toc`'s verse TILES. A verse's tile starts at its opening (the
paragraph marker and any heading before its `\v`, below) and runs to the next
verse's opening, or the end of its chapter. So a heading before verse 4 is
verse 4's, never verse 3's:

```text
\v 3 c\n\s1 Head\n\p\n\v 4 d     LUK 1:3 → from \v 3, to \s1
                                 LUK 1:4 → from \v 4, opening \s1
```

`from..to` starts at the `\v`, for a caller that reads the verse's own text;
`opening..to` is the whole tile, for one that shows it with its heading and
paragraph. The walk is done once, when the `Toc` is built
(`VerseAnchor::start`, `Toc::open_paras`), so resolve never re-lexes.

A verse that starts mid-paragraph has no paragraph in its tile, so `para`
names the marker open there, for a caller that shows the verse in that
paragraph's style:

```text
\p \v 1 a \v 2 b                 LUK 1:2 → from \v 2, opening \v 2, para \p
\q1 \v 1 one\n\q2 two \v 2 x     LUK 1:2 → from \v 2, opening \v 2, para \q2
\q1 \v 1 one\n\q2 two \v 2 x     LUK 1:1 → from \v 1, opening \q1, no para
\c 1\n\v 1 a \v 2 b              LUK 1:2 → no para: none is open
```

`para` is the marker alone (`\q2`, not its text), and only a verse answer has
one: a chapter starts at its `\c` and a title at its `\d`. "para: a verse
mid-line names the poetry marker open there", "para: a verse its own line opens
has none", "para: no paragraph open is none", "para: a chapter closes the
paragraph"

## The rules

**A book** is the whole text. "the book is the whole text"

```text
\id GEN\n\c 1\n…\v 1 Thus.\n     GEN → found 0..74, covers GEN
```

**An intro** is chapter row 0, the bytes before the first `\c`. It is missing
when that row is empty. "the intro is the front matter", "an empty intro is
missing"

```text
\id GEN\n\mt1 Genesis\n\c 1…     GEN 0 → found 0..21
\c 1\n\p\n\v 1 a\n               GEN 0 → missing intro
```

**Chapters** span their rows, first to last. A number two `\c` rows carry is
ambiguous, with both rows. "one chapter runs to the next", "a chapter range
spans its rows", "two chapter 3s are ambiguous", "a chapter the text lacks is
missing"

```text
\c 1 … \c 2 … \c 3 …             GEN 1-2 → found \c 1 .. \c 3
\c 3\n\p a\n\c 3\n\p b\n         GEN 3   → ambiguous [0..10, 10..20]
```

**A verse** is the one `\v` covering it, to the next verse's opening or the
`\c`. A range spans its two ends, across a chapter if it says so. "a verse
runs to the next verse or chapter", "a verse range spans both ends", "a range
may cross a chapter", "a heading before the next verse is the next verse's",
"a verse opens at the heading that introduces it"

**Verse 0** is the chapter's title: a `\d` before its first verse (a Psalm's
superscription), as SRS spells it (`PSA 7:0`). Its tile takes the headings
above it, and verse 1's tile starts after it. A chapter with no title is
missing verse 0. "verse 0 is the chapter's title", "a heading above a title
opens verse 0", "a range from verse 0 covers the title", "verse 0 without a
title is missing"

```text
\c 7\n\s1 Prayer\n\d A Shiggaion\n\q1\n\v 1 O   PSA 7:0 → from \d to \q1, opening \s1
                                          PSA 7:1 → from \v 1, opening \q1
```

**A bridge** covers each verse it joins, and `covers` says what was found. "a
verse in a bridge covers the bridge"

```text
\v 1-2 a b\n\v 3 c               LUK 1:2 → found \v 1-2 .. \v 3, covers LUK 1:1-2, not coarser
```

**A list** covers its members and not its holes. Found, it covers its hull,
because an address is one range and cannot say "1 and 3". "a verse a list
skips is missing", "a verse a list names covers its hull"

```text
\v 1,3 a\n\v 4 b                 LUK 1:2 → missing verse within chapter 1
                                 LUK 1:3 → found \v 1,3 .. \v 4, covers LUK 1:1-3
```

**A segment** the text does not divide is found COARSER: the whole verse, said
so. A whole verse the text divides spans its first segment to its last. A
segment the text divides is exact. "a segment the text does not divide is
found coarser", "a whole verse the text divides spans its segments", "a segment
the text divides is exact"

```text
\v 3 a                           LUK 1:3a → found \v 3, covers LUK 1:3, coarser
\v 3a a\n\v 3b b\n\v 4 c         LUK 1:3  → found \v 3a .. \v 4, covers LUK 1:3a-3b
                                 LUK 1:3b → found \v 3b .. \v 4, covers LUK 1:3b
```

**Two units covering one place** is malformed text, and ambiguous with every
candidate, in source order. So is a whole verse asked of units that overlap
inside it, though together they would span it: `\v 3a` and `\v 3a-3b` both
hold 3a. "two anchors for one verse are ambiguous", "a part and a whole for one
verse are ambiguous, in source order", "overlapping segments for a whole verse
are ambiguous", "a bridge into a segment overlaps that segment", "a verse in a
repeated chapter is an ambiguous chapter"

```text
\v 3a a\n\v 3 b\n\v 4 c             LUK 1:3 → ambiguous [\v 3a, \v 3]
\v 2-3a a\n\v 3a b\n\v 3b c         LUK 1:3 → ambiguous [\v 2-3a, \v 3a, \v 3b]
```

**A missing verse** names the chapter it would be in (`within`), so a caller
can choose to stop there. A range with either end missing is missing that end.
A verse in a chapter the text lacks is a missing chapter. "a missing verse
names its chapter", "a range with a missing end is missing", "a range ending
in a list gap is missing", "a verse in a missing chapter is a missing chapter"

**A range checks only its two ends**, as `locate.ts` does: a gap between them
is not looked for, and `covers` is the earliest start and latest end of every
unit the span touches. A reversed range spans the same verses. "a range checks
only its ends", "a reversed range spans the same verses", "lists that
interleave cover their joint hull"

```text
\v 1,3 a\n\v 4 b                 LUK 1:1-4 → found, though 2 is in no unit
\v 1,3,5 a\n\v 2,4 b             LUK 1:1-2 → found, covers LUK 1:1-5
```

**A reference without its text** answers a book, an intro and chapters from
its `Toc` alone (`Toc::resolve_rows`): the chapter rows tile the source, so the
book is `0..` the last row's end. A verse needs the text.

## Opening

`opening..to` is what a multibuffer clips; `from..to` is what a check reads.
`opening` is where the run of OPENERS directly before the first `\v` starts. It
equals `from` mid-paragraph, and for every answer that is not a verse.

```text
\v 1 a\n\p\n\v 2 b               opening at \p
\v 1 a\n\s1 A heading\n\p\n\v 2  opening at \s1
\q1 \v 1 one\n\q2 two\n\q1 \v 2  opening at the second \q1; `\q2 two` is verse 1's
\q1 \v 1 a\n\b\n\q1 \v 2 b       opening at \b
\v 2 a\n\n\s5\n\v 3 b             opening at \s5
\p \v 1 a \v 2 b                 opening == from
\c 1\n\p\n\v 1 a                 opening at \p, never \c
\c 1\n\cl Psalm 1\n\p\n\v 1 a    opening at \p
\c 3\n\d A psalm of David.\n\q1 \v 1   opening at \q1; the title is verse 0's
\d \zaln-s |…\*\w A\w*\zaln-e\* psalm.\n\q1 \v 1   verse 0 is the whole \d; a milestone is transparent
\s1 Head\n\ts\*\n\p\n\v 2        opening at \s1
\c 1\n\ms Book One\n\cl Psalm\n\q1 \v 1   opening at \ms; \cl is passed over
\s1 Title\n\p\n\v 1 a\n\p\n\v 2  GEN 1:1-2 opens at \s1, where its first verse does
```

Walking back from the `\v`, never past the previous `\v` or the chapter's `\c`:

- A LINE OPENER, a paragraph marker of the table's `ParaBody`, `ParaPoetry` or
  `ParaLists` category (`\p`, `\m`, `\pi#`, `\nb`, `\b`, `\q#`, `\qc`, `\li#`,
  …), joins the run only when nothing but whitespace lies between it and the
  run. Text after one means the verse starts mid-paragraph.
- A HEADING, a paragraph marker of `ParaTitlesSections` (`\s#`, `\ms#`, `\mr`,
  `\r`, `\d`, `\sp`, `\sr`, `\sd#`, and `\z` markers registered as titles or
  sections), joins the run WITH its text, notes and character markup. So does
  `\qa`, the acrostic heading the table files under poetry. `\s` is a heading
  at any level, with or without text: the ULB marks chunks with an empty
  `\s5`, which the table has no row for.
- TRANSPARENT: milestones (`\ts\*`, `\zaln-s |…\*`, `\zaln-e\*`, `\qt-s`, …)
  and attribute lists, inside a heading's text or between openers; and the
  chapter-head markers `\cl`, `\cp`, `\ca`, `\cd` with their text. The walk
  passes over them without starting there.
- Not openers: `\mt#` and `\mte#` (a book's titles, not a verse's), a
  chapter's title `\d` (verse 0's own tile), and everything else. The walk
  stops at the first one.

A verse range opens where its first verse does. A whole verse the text divides
opens where its first segment does. An ambiguous candidate carries its own.

Consecutive verses clip without repeating a heading: `opening..to` of one
verse ends where the next one's opening starts.

## Where this departs from Sefer's `locate.ts`

- `opening` is new; `locate.ts` has no such field. Its rule above is a choice
  this module makes, from onion's marker table.
- A verse's `to` is the next verse's opening, not its `\v`, so a heading is
  never in the verse before it. `locate.ts` ends at the next `\v`.
- Verse 0 is the chapter's `\d` title. `locate.ts` has no verse 0.
- Segments order by their bytes (Rust `str` order). `locate.ts` orders them by
  `localeCompare(…, "en")`. The two agree on lower-case `a`-`z`, which is every
  segment the cases and the corpora hold; they differ on mixed case.
- A whole verse asked of units that overlap inside it (`\v 3a` and `\v 3a-3b`)
  is ambiguous. `locate.ts` joins the parts into one found span unless two of
  them name the same address; joining overlapping parts is a silent nearest.
- `Ambiguous` carries `{ span, opening }` per candidate, where `locate.ts`
  carries bare spans.
- Offsets are UTF-8 bytes here, UTF-16 in `locate.ts`. The galley door converts
  when asked (`utf16: true`).
- `locate.ts` reads a `TocView` adapted from the engine's rows; this reads the
  `Toc` and the source directly. The source is needed for segment letters,
  which the `Toc` holds as spans, and for the opening walk.
