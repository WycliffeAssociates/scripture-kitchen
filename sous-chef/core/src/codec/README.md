# `sous_core::codec` and the corpus envelope

The hot transport for findings: a versioned fixed-width snapshot designed from
day one, not a serialized Rust struct and not an array of JS objects. The rich
in-memory finding model may carry typed evidence; these lanes are a compact
representation of it, never the analysis truth.

## The 16-byte record

Little-endian, headerless. The surrounding container declares the coordinate
space.

| bytes | field | contract |
| --- | --- | --- |
| 0..4 | `from: u32` | start in the book coordinate space the container declares |
| 4..8 | `to: u32` | end in that space, exclusive |
| 8..10 | `book_idx: u16` | index into the snapshot's ordered book table |
| 10 | `code: u8` | union tag into the code table |
| 11 | `flags: u8` | representation flags; only `SATURATED` is valid |
| 12..14 | `i16` lane | meaning owned by the rule code |
| 14..16 | `i16` lane | meaning owned by the rule code |

`book_idx` is the caller's snapshot-local array index, not a canonical book
id: a USFM file and a vref corpus may both supply the book, and the caller
owns the addressing space. `u16` is ample without spending four bytes per
finding.

## The code table

Dense, hand-assigned, append-only. No reserved ranges, no retired entries.
Removing or renumbering a code requires a new wire version rather than leaving
a tombstone.

| code | kind | lane 12..14 | lane 14..16 | `SATURATED` means |
| --- | --- | --- | --- | --- |
| 0 | `LengthProportionality` | signed Q8.8 book-scope deviation; `i16::MIN` unavailable | signed Q8.8 project-scope deviation; `i16::MIN` unavailable | a deviation was clamped |

| 1 | `Hygiene` | low byte the `HygieneClass` discriminant, high byte the `HygieneSite` | run length in code points, `1..=i16::MAX` | the run exceeds `i16::MAX`; the lane reads exactly `i16::MAX` |
| 2 | `Convention` | pattern-table index, `u16` bits in the signed lane | `Reasons` bitmask over the ladder rungs the site matched, the word rungs included | never set |
| 3 | `SourceCopy` | consecutive target words the paired source verse also holds, `1..=i16::MAX` | eligible target words in the unit, `1..=i16::MAX` | one of the two lanes clamped; which one is not said |
| 4 | `Presence` | `PresenceKind` discriminant | consecutive verse keys the row covers, `1..=i16::MAX` | the run exceeds `i16::MAX`; the lane reads exactly `i16::MAX` |

### The hygiene site

A hygiene span is the run widened to atom edges, so it may hold more than the
run: a stray ZWNJ's span takes the letter before it. Lane A's high byte says
where the run is, so a fix deletes the run and nothing else.

| bits | field |
| --- | --- |
| 0..3 | `Placement`, judged on the scalars just outside the exact run, first that holds: 4 `Alone` (none either side), 1 `AtEdge` (none on one side), 0 `BesideSpace`, 3 `BesidePunctuation` (no white space), 2 `BetweenLetters` (letter or mark both sides), 5 `Other`; 6 and 7 refused |
| 3..5 | `Anchor` of the run in `from..to`: 0 `Exact`, 1 `AtStart`, 2 `AtEnd`, 3 `Neither` |
| 5 | `ONE_UNIT`: every scalar of the run is one UTF-16 unit, so `run` is its UTF-16 length |
| 6 | `LONE_IS_SILENT`: the run repeats one scalar, and that scalar alone between the same neighbours is no finding |
| 7 | refused; it is lane A's sign bit |

```text
"\u{62a}\u{200c} \u{62a}"   lane A 0x3008   MisplacedFormat · BesideSpace · AtEnd · one unit
"a\u{a0}\u{a0}b"           lane A 0x6209   NoBreakSpace · BetweenLetters · Exact · one unit · lone silent
"\u{915}\u{94d}\u{200c} x"  lane A 0x3808   MisplacedFormat · BesideSpace · Neither   // the virama seals both edges
```

An anchor is stated in the published coordinate space. Galley publishes a
span crossing removed markup as its bounding raw range, and there it restates
the anchor as `Neither`: the run may not be one piece of the raw text.

The record is a discriminated union in Rust: `PackedFinding` carries a
`FindingKind`, and `code`, `flags`, and both lanes are *derived* from it. A
caller cannot set a code that disagrees with its payload.

Each code's lane codec lives in its own `codec/<rule>.rs` with a matching
`lanes()` / `from_lanes()` pair, so `mod.rs` never becomes a dumping ground for
payload shapes.

Every assigned code is emitted. `Presence` took 4 out of order so that
`SourceCopy`, already specified against 3 before P1 landed, could keep it; U1
took 3 and the table is dense again. `SourceCopy` is the one code whose lane
ships OFF by default (`LengthConfig::source_copy`), so a default publication
carries none — `galley/tests/goldens/sous/knobs.bin` is where the wall and the
JS reader see one. Code 0 is
`sous_core::proportionality`, which
publishes BOTH lanes on every row: a book scope and a project scope, and
`i16::MIN` where a scope did not judge. That sentinel is also, by construction,
the under-`min_verses` flag — a book with too few paired verses is judged by
the project alone — so no flag bit says the same thing twice
([`../proportionality.md`](../proportionality.md)).

## Fail-closed rules

Decoding refuses rather than guesses:

| rejected | error |
| --- | --- |
| a buffer that is not exactly 16 bytes | `InvalidLength` |
| a code outside the table | `UnknownRuleCode` |
| any flag bit outside `SATURATED` | `UnknownFlags` |
| `from > to` | `ReversedSpan` |
| `to` past the selected book's published length | `SpanOutOfBounds` |
| a `book_idx` with no directory entry | `InvalidBookIndex` |
| a record whose `book_idx` is not its section's book | `BookIndexMismatch` |
| `i16::MIN` read as a proportionality value | `MissingDeviationSentinel` |
| a hygiene class discriminant past the table | `UnknownHygieneClass` |
| a hygiene site byte naming placement 6 or 7, or setting bit 7 | `UnknownHygieneSite` |
| a hygiene run of zero or negative | `EmptyHygieneRun` |
| `SATURATED` on a hygiene row whose lane is not exactly `i16::MAX` | `UnknownFlags` |
| a presence kind discriminant past the table | `UnknownPresenceKind` |
| a presence key count of zero or negative | `EmptyPresenceRun` |
| `SATURATED` on a presence row whose lane is not exactly `i16::MAX` | `UnknownFlags` |
| a source-copy run of zero, negative, or longer than its eligible count | `InvalidSourceCopyRun` |
| `SATURATED` on a source-copy row with NEITHER lane at exactly `i16::MAX` | `UnknownFlags` |
| a convention reasons lane of zero | `EmptyReasons` |
| a convention reasons bit outside the table | `UnknownReasons` |
| `SATURATED` on a convention row | `UnknownFlags` |
| a convention `pattern_idx` at or past `pattern_count`, or a direct `pattern(index)` call past the table | `PatternIndexPastTable` |
| a `flags` bit other than `LOOKALIKE`, or `LOOKALIKE` on a row that is not `Rarity` or names no usual | `InvalidPattern` |
| a facing byte on a row that is not `ExactNeighbor`, past `4`, or disagreeing with whether the pair holds a directionless quote | `InvalidPattern` |
| a pattern channel, key, band, or share outside its table | `InvalidPattern` |
| a `Casing` key byte of `Uncased` | `InvalidPattern` |
| a Placement side 2 with a class other than `Letter`, or naming a usual; a BookRate side 2 | `InvalidPattern` |
| a `Doubled` key byte above 1 | `InvalidPattern` |
| a `BookRate` row with a band, `books` other than 1, an `Edge` class, or a book past `book_count` | `InvalidPattern` |
| a `LetterRun` key byte outside `2..=8` | `InvalidPattern` |
| a usual lane a channel does not use holding anything, or a usual outside its channel's domain | `InvalidPattern` |
| a pattern `books` of zero on a row with a numerator, or past the header's `book_count` | `InvalidPattern` |
| a `pattern_offset` that is not the running cursor | `PatternSectionOutOfOrder` |
| a `cluster_offset` that is not the running cursor after the pattern table | `ClusterSectionOutOfOrder` |
| a cluster naming a row past the table or not `RunShape`, atoms that cannot be its shape, low flag bits outside `RECURRING \| TRUNCATED`, a facing past `4` or disagreeing with whether its atoms hold a directionless quote, a zero count, or an entry out of order or the ninth of a row | `InvalidCluster` |
| a `terminal_offset` that is not the running cursor after the cluster section | `TerminalSectionOutOfOrder` |
| a terminal entry whose glyph is no scalar, whose context or pad bits are set, whose `cased` is zero or below `upper`, or whose `(glyph, context)` is not strictly after the last | `InvalidTerminal` |
| a `project_offset` that is not the running cursor after the terminal section | `ProjectSectionOutOfOrder` |
| a project entry whose kind or key is unknown, with fewer than two styles, a member the key does not admit, a zero count, books empty, unsorted or past `book_count`, members out of order, or keys not strictly ascending | `InvalidProject` |
| more than 65,535 patterns | `PatternCountOverflow` |

`i16::MIN` cannot be constructed as a `QuantizedDeviation`, and a zero run
cannot be constructed as a `HygieneDigest`, a `PresenceDigest`, or a
`SourceCopyDigest`, so the
invalid states are unrepresentable on the way in as well as rejected on the way
out.

## The corpus envelope

One complete corpus publication replaces the previous one. It promises no
independently reusable per-book buffers and no finding patches: a change in one
chapter may move a project denominator and thereby add or remove findings in an
untouched book.

```text
  header  72 bytes   SOUS magic · format version · coordinate flags ·
                     book count · record stride (16) · total findings ·
                     pattern count · absolute pattern offset ·
                     opaque 16-byte SnapshotId · cluster count ·
                     absolute cluster offset · terminal count ·
                     absolute terminal offset · project count ·
                     absolute project offset
  directory          one 20-byte row per book, in caller order:
                     3 BookKey bytes + zero terminator · published length ·
                     absolute section offset · finding count ·
                     absolute id offset
  id strings         one per book, directory order, each a u16 little-endian
                     byte length followed by that many UTF-8 bytes; the
                     section is zero-padded to a 4-byte boundary
  pattern table      contiguous 36-byte rows in emission order, corpus-level
                     and not per book; a row is 4-byte aligned, so the
                     sections behind it stay aligned however many fired
  cluster section    the exact runs each RunShape row lists, one entry of
                     8 bytes plus 4 per atom, so it stays aligned too
  terminal section   what the corpus hands off to after each mark, one
                     16-byte entry per mark and context
  project section    facts about the whole project, one entry per key
                     with its members, 4-byte aligned
  sections           contiguous 16-byte records, no incidental padding
```

### The pattern table

The judge's output, one row per firing pattern. It is the corpus's evidence,
and a `Convention` record carries only a position in it plus the reasons that
position matched — so ten thousand sites of one convention cost ten thousand
16-byte records and *one* 36-byte row of argument.

| bytes | field |
| --- | --- |
| 0..4 | `glyph: u32` (`ScalarKey` raw; `u32::MAX` is the pooled digit key) |
| 4..8 | `neighbor: u32` (the G3 key; 0 on every other channel) |
| 8 | `channel: u8` (`Channel` discriminant, finest grain first) |
| 9 | `key: u8` (Placement and BookRate: `side << 4 \| OuterClass`, side 0 prev, 1 next, and on Placement only 2 both with `Letter`, a mark inside a word; RunShape: `pure << 4 \| bucket`; PooledNeighbor: `Pool`; Casing: `Form`; WordLength: whole deviations above the mean; Doubled: 0 adjacent, 1 separated; LetterRun: run length `2..=8`; SentenceStart: 0; else 0) |
| 10 | `band: u8` (staircase step index; `0xFF` = none, which only `Rarity` and `BookRate` carry) |
| 11 | `flags: u8` — bit 0 `LOOKALIKE`, on a `Rarity` row only: its usual is the glyph's lookalike; every other bit refused |
| 12..16 | `numerator: u32` |
| 16..20 | `denominator: u32` |
| 20..22 | `share_bp: u16`, at most 10,000 |
| 22 | `books: u8` — books holding part of the numerator; books-possible is the header's `book_count` |
| 23 | `facing: u8` — `ExactNeighbor` only: the pair's `Facing`, 0 when neither mark is a directionless quote, else 1 `Opening`, 2 `Closing`, 3 `Inside`, 4 `Unknown`; 0 on every other channel |
| 24..28 | `usual: u32` — what is usual instead, per channel (below) |
| 28..32 | `usual_count: u32` |
| 32..36 | `other_count: u32` |

### What is usual instead

The three lanes at 24..36 answer "what does this corpus do instead", and each
channel owns their meaning exactly as it owns the key byte. A lane a channel
does not use is 0 and the decoder refuses anything else there; a value outside
the channel's domain is `InvalidPattern`. Rust reads them as `Pattern::usual`
(`judge::Usual`), the generated reader as `pattern.usual`, a union on `kind`.

| channel | `usual` | `usual_count` | `other_count` |
| --- | --- | --- | --- |
| `Placement` | the `OuterClass` most common on that side, `Edge` excluded; 0 for side 2, whose usual is the rest of the denominator | its count, at most the denominator; 0 for side 2 | 0 |
| `ExactNeighbor` | the scalar that most often follows the glyph in a run | its in-run positions, at most the denominator | the row's pair reversed (neighbour then glyph) in runs, only runs facing the row's way when byte 23 names one |
| `RunShape` | the glyph's most common shape as a key byte, `(pure << 4) \| bucket` | its runs, at most the denominator | 0 |
| `Rarity` | with `LOOKALIKE`, the most common mark sharing the glyph's `confusables.txt` skeleton (`'` for `’`); else the most common other mark in the glyph's `Pool`. Never a letter, space, digit, or U+0000; 0 for a letter, for a mark with no lookalike in `Pool::Other` (letters, spaces and unlisted marks), or when neither holds anything else | its corpus count; 0 with a `usual` of 0 | 0 |
| `Casing` | the word's most common `Form` in free positions, never `Uncased` | its count, at most the denominator | 0 |
| `BookRate` | the median rate of the other judged books, basis points, at most 10,000 | how many other judged books, at least 3 | the book, a directory position under `book_count` |
| every other channel | 0 | 0 | 0 |

Ties go to the smallest value. `ExactNeighbor`'s `other_count` is the swap
signal: `.»` against `».` says the period usually goes inside the quote. A
directionless quote (`"`, `'`, general category `Po`) cannot say which way it
faces, so its position does, and byte 23 carries the answer
(`../judge.md`, "Facing"):

```text
GEN 48:20  Manasseh'."   ''' then '.'  facing 2 Closing   other_count 974   `.'` Closing
NUM 21:14  "... Zahab    '"' then '.'  facing 4 Unknown   other_count 1     one Closing, one Unknown: a tie
```

`other_count` counts only runs facing the way byte 23 says, so a Closing
`'.` is compared with Closing `.'` and never with an opening one. The
generated reader carries the list as `DIRECTIONLESS_QUOTES`, from
`unicode::is_directionless_quote`, derives `directionless` on an
`ExactNeighbor` key (glyph or neighbour) and on a cluster (any atom), and
reads byte 23 as `usual.facing`, `null` exactly when `directionless` is
false.

A lookalike beats the pool: a reader who wrote `’` once meant `'`, not the
project's most common quote, `"`. The skeletons are UTS #39 `confusables.txt`
at the pinned UCD version, restricted to punctuation and symbols
(`unicode::lookalike_of`, a binary search over 586 rows run for `Rarity` rows
only). `–` is drawn like `-`, not like `—`, which Unicode draws like `―`.

The generated reader checks every rule here but one: whether a `Rarity` usual
shares the glyph's pool or skeleton, which needs tables only Rust carries. It
checks the letter, space and digit rule with `\p{Alphabetic}`, `\p{White_Space}`
and `\p{Nd}`.

**Channel 9 `SentenceStart` is an ordinary glyph row with an empty key:** the
glyph field carries the run terminal as a `ScalarKey`, the neighbor field is
zero, and the key byte is zero, because the claim needs nothing beside the
glyph. Unlike `Rarity`, which is the other zero-key channel, it carries a band.
It judges the substrate's `follows` lane rather than its pairs or runs, so
`Channel::is_word` and `judged_by_words` are both false and `Substrate` owns
its sites.

**Channel 8 `LetterRun` comes out of the same word walk and is NOT one of
them:** it judges a real scalar, so bytes 0..4 carry the folded letter as an
ordinary `ScalarKey`, the neighbor field is zero like every other non-`G3`
channel, and the key byte is the run length `2..=8`, the last saturating.
`Channel::is_word` is false for it and `Channel::judged_by_words` is true;
the reader's own `word` predicate names the three, not the four.

**The three word channels, 5 `Casing`, 6 `WordLength`, and 7 `Doubled`, read
bytes 0..8 as one thing:** the u64 word hash, little-endian, low half where a
glyph would be and high half where a neighbor would be. They judge no scalar,
so `ScalarKey::from_raw` is not applied to the glyph field there and a decoder
returns `ScalarKey::NONE` for it. The key byte is a `Form` discriminant `0..4`
on `Casing`, with `Uncased` refused; a saturating sigma on `WordLength`, where
every value is legal; and `0` (adjacent) or `1` (separated) on `Doubled`, with
everything above refused. Every other channel still refuses a nonzero neighbor.
`Pattern::word_hash` reads the pair back on all three, and the generated reader
decodes it as a `bigint`. Why a hash and not the bytes: `../words.md`.

`Reasons` **is the full `i16` lane B, not its low byte.** Bit 7,
`WORD_LENGTH`, was the last one a `u8` could hold; W2 spent bits 8 and 9 on
`DOUBLED_BARE` and `DOUBLED_SEPARATED`, W4 bit 10 on `LETTER_RUN`, W5 bit
11 on `SENTENCE_START`, and version 2 bit 12 on `BOOK_RATE`, which cost nothing
on the wire because the lane was always sixteen bits and both readers always
read it as one — Rust holds `Reasons` in a `u16` and the generated reader calls
`getUint16`. Three bits are left, and `KNOWN_BITS` is the whole of what is
legal: bit 13 is refused, which `convention_refuses_unknown_reason_bits` pins.

**Channel 10 `BookRate` is a `Placement` key in one book.** The key byte is
Placement's, the band byte is `0xFF`, `books` is exactly 1, and the book the
row names rides `other_count`, where the decoder refuses a position past the
header's `book_count`. Rust carries the book in `PatternKey::BookRate`, because
two books breaking the same way are two rows and a row's identity has to tell
them apart.

A word channel's glyph field carries the low half of the word hash, so "a
`Casing` row with a glyph" is not a state the wire can express: the decoder
hands back `ScalarKey::NONE` for it and reads those bytes as the hash. The
typed check that a word-channel `Pattern` carries no scalar lives in
`Pattern::validate`, on the way in.

`books` is dispersion, and dispersion is information: only `BookRate` gates on
it. A row with a numerator names at least one book, and no row may
name more books than the publication has. It is a `u8` that **saturates**: a
publication of more than 255 books reports 255 for a pattern every book holds,
and no reader may read the lane as an exact count past that.

`pattern_count` is capped at `u16::MAX`, because a `PatternIndex` is a `u16`.
What the channels mean, and the order the rows arrive in: `../judge.md`. Who
emits the code-2 rows that name these, and why one maximal run is one of them:
`../sites.md`.

Directory position *is* `BookIndex`, so a consumer seeks by index, by key, or
by the host's id and lazily decodes one book:

```ts
const snapshot = FindingsSnapshot.open(buffer);
const mark = snapshot.book("MRK");
mark.length;
mark.at(0);
snapshot.findingsFor("books/mrk.usfm");
```

### The cluster section

A `RunShape` row says "`;` rarely sits in a cluster of two"; its clusters say
which: `);`×8, `';`×7 and `";`×6 recur and are conventions, and `;'`×3 and
`;"`×2 are what the row counts. The swap is `;'` beside `';`.

| bytes | field |
| --- | --- |
| 0..2 | `pattern: u16` — the `RunShape` row this run is of |
| 2 | `atom_count: u8` — atoms stored, `1..=16` |
| 3 | `flags: u8` — bit 0 `RECURRING` (the run occurs at least `support_floor` times, or its sequence with the sentence-ending marks read as one does), bit 1 `TRUNCATED` (the run was longer than 16 atoms), bits 4..8 the run's majority `Facing` byte (0 when it holds no directionless quote; a tie is 4 `Unknown`) |
| 4..8 | `count: u32` — corpus occurrences of exactly this run |
| 8.. | `atom_count` scalars, `u32` each |

Entries are sorted by pattern index, then count descending, then atoms
ascending. A row lists at most 8: its novel runs most frequent first, then its
recurring ones, with 3 slots kept for recurring runs while more novel ones
wait, and either side lending the other what it leaves unused. The header's
`cluster_offset` is the running cursor after the pattern table and
`cluster_count` the number of entries. Rust reads them as
`CorpusSnapshot::clusters`, the generated reader as `pattern.clusters` on a
`RunShape` row only, each with `facing` (`null` for a run holding no
directionless quote).

The section is a discriminated union the format enforces: an entry naming a
row that is not `RunShape`, or naming one past the table, or out of order, is
refused. So is one whose atoms cannot be that row's shape: an untruncated run
must hold the glyph at that purity and length bucket; a truncated one holds
exactly 16 atoms on a bucket-6 row, since its tail is gone.

### The terminal section

The word channels split capitals a mark forces from free ones with a terminal
table the judge learns from the corpus (`judge::TerminalTable`). The section
publishes the counts behind it, so a Casing message can say what this project
does after the mark in front of the word:

```text
JOB 12:23  …and he also destroys them; He enlarges nations…
           (';', bare)   upper 524 · cased 4,891
           → After ;, the next word is lowercase 4,367 of 4,891 times.
```

| bytes | field |
| --- | --- |
| 0..4 | `glyph: u32` — the mark, a scalar; never the pooled digit key |
| 4 | `context: u8` — bit 0 `QUOTED` (a quote stood between mark and word), bit 1 `BRACKETED` (a closing bracket did) |
| 5..8 | pad, 0 |
| 8..12 | `upper: u32` — handoffs to an uppercase letter |
| 12..16 | `cased: u32` — handoffs to a cased letter, never 0, at least `upper` |

One entry per `substrate::FollowKey` the corpus handed a cased letter off
from, ascending by glyph then context, which is `FollowKey` order. The counts
are raw: no threshold decides which entries exist or what they say, so the
section reads the same whatever `terminal_upper_share_bp` or any other knob is
set to. The header's `terminal_offset` is the running cursor after the cluster
section and `terminal_count` the number of entries. Rust reads them as
`CorpusSnapshot::terminals` (`judge::TerminalCount`), the generated reader as
`snapshot.terminals()` and `snapshot.terminal(glyph, { quoted, bracketed })`,
a binary search.

A consumer finds the mark before a word in its own verse text (markers
removed) with the engine's ride rule, `substrate::ride_of`: walking back from
the word, white space is skipped, a quotation mark rides and sets `quoted`, a
closing bracket rides and sets `bracketed`, an opening bracket rides and
marks nothing, and the first other mark is the glyph; a letter or a digit
first means there is none. `markBefore` in `galley/sous-messages.ts` is that
walk.

```text
them; He        (';', bare)
said, "Name     (',', quoted)
forever.) to    ('.', bracketed)
said "Go        none
```

### The project section

A project finding names the project rather than a place
([`rules/mixed-quotes.md`](../../../rules/mixed-quotes.md),
[`rules/number-shapes.md`](../../../rules/number-shapes.md)):

```text
MixedQuotes Double Edge   " 6,032 in [0] · '' 2,527 in [0] · “ 1,284 in [0]
NumberShapes 4            9,999 63 in [0] · 9999 4 in [0] · 9.999 1 in [0]
```

| bytes | field |
| --- | --- |
| 0 | `kind: u8` — 0 `MixedQuotes`, 1 `NumberShapes` |
| 1 | `key: u8` — `MixedQuotes`: `group << 4 \| placement`; group 0 Single, 1 Double; placement 0 Inside, 1 Edge. `NumberShapes`: the digit count, 2..=16 |
| 2 | `member_count: u8` |
| 3 | pad, 0 |

Each member follows its entry:

| bytes | field |
| --- | --- |
| 0..4 | `count: u32`, never 0 |
| 4 | `atom_count: u8`, 1..=16 |
| 5 | pad, 0 |
| 6..8 | `book_count: u16`, never 0 |
| 8.. | `atoms: u32 × atom_count`, then `books: u16 × book_count` ascending, zero-padded to 4 bytes |

A `NumberShapes` member's atoms are a template: `9` per digit, `0` for a
leading zero, and one separator (`, . ' ’` or a space separator) between
digits, holding exactly the key's digits.

Entries ascend by (kind, key), and members by count descending, then atoms.
The section has no sites. The kind byte leaves room for later project facts
such as mixed normalization. Rust reads it as `CorpusSnapshot::projects`, the
generated reader as `snapshot.projects()`. The reader checks everything above
except that each quote atom belongs to its group, which only Rust's
confusables table knows.

### The id string table

The host's opaque `BookId` — a file path in practice — travels in the wire so a
consumer can address a book the way it registered it. It is also the only
unique identity a publication has: **two books may carry the same `BookKey`**,
because two files may carry the same `\id`, and both are published as
independent rows. A repeated *id* is refused on the way in and on the way out.

Each id offset is absolute into the buffer, like the section offset beside it,
and must be exactly the running cursor, so the strings cannot overlap,
reorder, or hide bytes. The length prefix means an id needs no forbidden byte
and no scan. The 4-byte padding after the section keeps every record section
aligned for a typed-array view.

Version 5 added the `NumberShapes` kind. A version 4 reader would refuse the
whole section at kind 1, so the version is what it checks.

Version 4 grew the header from 64 bytes to 72 for the project section.

Version 3 put the hygiene site in lane A's high byte. The row layout did not
move, but a version 2 reader would read the whole lane as the class and
refuse or misname every hygiene row, so the version is what it checks.

Version 2 grew the pattern row from 24 bytes to 36 for the usual lanes and the
header from 48 bytes to 64 for the cluster and terminal sections. Sefer, the one consumer,
reads only through the generated reader, so a version 1 buffer is refused at
`open` rather than migrated. The charter's rule stands: a layout change means a
new wire version.

Sous analysis emits projected-book UTF-8 ranges; `galley::sous` composes the
producer locator with UTF-8-to-UTF-16 conversion and publishes raw-book UTF-16
for JS. A projected range that maps to discontinuous raw spans publishes the
declared **bounding** range — first retained raw byte through last — as its
navigation span. That is the documented contract, not a silent contiguity
pretense; the exact retained run set stays reachable through the typed-detail
path.

## The generated TypeScript reader

Rust owns the schema. `reader.ts` is generated and committed:

```sh
cargo run -p sous-core --bin codegen     # reader.ts.tmpl → two identical outputs
```

ONE generator, TWO outputs: `sous-chef/reader.ts` is the reader's home, and
`galley/sous-reader.ts` is the copy the `usfm-galley` package exports as
`./sous-reader` — a package cannot export a path above its own directory.
`checked_in_reader_is_fresh` pins both. `sous-chef/reader.test.mjs` tests the
sous-chef copy; `galley/tests/sous_conformance.mjs` imports the galley one.

`corpus::generated_reader_ts()` substitutes `@@NAME@@` placeholders in
`sous-chef/core/reader.ts.tmpl` with the Rust constants — every offset, the magic,
the format version, the UTF-16 flag, and the `HygieneClass`, `PresenceKind`,
`Channel`, `OuterClass`, `Pool`, and `Reasons` name lists. The
freshness test `corpus::tests::checked_in_reader_is_fresh` compares the
committed file against a fresh render, so a constant that moves without a
regenerate fails the suite. `sous-chef/reader.test.mjs` (`npm test`) decodes
the same golden buffers the Rust tests use, so both readers are pinned to one
set of bytes.

## Adding a code

1. Append the variant to `RuleCode` with the next free `u8`. Never renumber.
2. Add its payload type in a new `codec/<rule>.rs` with `lanes()` /
   `from_lanes()`, making the invalid lane values unconstructible.
3. Add the variant to `FindingKind` and to `code()`, `flags()`, `encode()`,
   and `decode_wire()`.
4. Add a golden-vector test and a fail-closed test beside the payload.
5. If the payload adds a name list the reader needs, add a `@@PLACEHOLDER@@`
   to `reader.ts.tmpl` and its substitution in `generated_reader_ts()`, then
   re-run the codegen bin.
6. Add the row to the code table above and to `charter.md`.

A new code, reason bit, or channel is **fail-closed for an old reader**: a
reader built before `BOOK_RATE` refuses that bit and channel 10 rather than
misreading them. That is the right failure and still a compatibility break, so
each one means a new wire version; `BookRate` arrived with version 2.

## Stable identities

A consumer that saves a finding (a suppression, a note) names it by the
identities `galley/sous-identity.ts` builds from a decoded row, never by a
record's position or a pattern's index, which move with every republish. The
format is a persisted contract, versioned `v1`; what it holds and why is
`galley/sous-messages.md`, "Stable identity".
