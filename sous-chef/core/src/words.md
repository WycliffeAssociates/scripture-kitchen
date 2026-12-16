# `sous_core::words`

The Level 2 walk. What the counts are *for* is
[`../../rules/word-conventions.md`](../../rules/word-conventions.md); this file
is the word rule, what the row records instead of a verdict, the row's shape,
and the two arguments behind them.

## Layout

`mod.rs` holds `Form`, the rows, the aggregate, and the `Words` pass.
`walk.rs` is the per-chapter scan; `fold.rs` merges chapter rows into a book;
`totals.rs` merges books into the corpus tally judging reads, and keeps it
current one book at a time; `verdicts.rs` keeps the last judge's rows so a
publication re-decides only the keys that moved; `sites.rs` is what a book
fires and where those rows sit in its text; `tests/` covers them all through
the public surface. The four channels this walk feeds live beside the other judges in
[`judge.md`](judge.md), and so does the terminal table three of them read.

One walk fills **three lanes**: the casing lane keyed by `(hash, Before)`, the
doubles lane keyed by hash alone, and the letter-run lane keyed by the folded
letter. They are described in that order below. Beside them the row carries
the word-shape hygiene sites (`DigitInWord`, `DigitBeforeCapital`,
`SpaceInNumber`, `HeldShift`) in chapter coordinates, which the fold rebases
and every judge path pushes as rows; what they claim is
[`../../rules/hygiene.md`](../../rules/hygiene.md), "Word shapes". It also
carries every paired bracket of verse text with its verse ordinal; the fold
concatenates them and the judge pairs them
([`../../rules/delimiter-pairing.md`](../../rules/delimiter-pairing.md)),
and the count of each number shape (`9,999`, `099`) of verse text, which the
fold merges and the judge compares by digit count
([`../../rules/number-shapes.md`](../../rules/number-shapes.md)).
A word that opens with a held Shift (`LEsa`) is hygiene's: the casing lane
counts it nowhere and `DoubleCount::uncased` takes it instead, so a reviewer
sees one finding and the doubled denominator stays whole.

## What a word is

```text
"He said. \u{201C}Go,\u{201D} said don't-3rd \u{5d0}\u{5d1}\u{5d2} a--b 12,345"
   He        Title    Start        the chapter's first word
   said      Lower    None
   Go        Title    Glyph('.' quoted)   the quote rides and marks the context
   said      Lower    Glyph(',' quoted)
   don't     Lower    None         the apostrophe has a letter on both sides
   3rd       Lower    None         a digit rides a letter, so `-` joins nothing
   \u{5d0}\u{5d1}\u{5d2}       Uncased  \u{2014}            dropped: no cased letter, no convention
   a, b      Lower    None, Glyph('-')   `--` is two atoms, so it joins nothing
   (nothing)                      a digit run holding no letter is not a word

"word,word a\u{2013}b"
   word, word                     a comma is no joiner
   a, b                           nor an en dash, nor `/` `;` `:` `.` `\u{1361}`
```

The rule is `mise::words`, named and versioned `words/1`, so whatever else
splits scripture — alignment first — sees the words sous counts. A word is a
**maximal run of letters and glue, extended through ONE joiner that has a
letter immediately on both sides**, and a joiner is one of nine scalars
(`mise::words::is_joiner`): the apostrophes `'` and `\u{2019}`, the hyphens `-`,
`\u{2010}` and `\u{2011}`, the Hebrew maqaf, the Armenian and Canadian syllabics
hyphens, and the middle dot. Glue is the UCD's marks and extenders plus the
scalars the fleet writes inside words (`mise::words::is_word_glue`): the soft
hyphen, U+A789 modifier letter colon (a length mark, `mo\u{a789}mo\u{a789}dakiyo\u{a789}`),
the superscript tone digits `\u{b9}` `\u{b2}` `\u{b3}` `\u{2074}` `\u{2075}` (`s\u{e1}a\u{b3}o`,
`coon\u{b2}\u{b9}`) and the subscript ones `\u{2081}`..`\u{2085}` (`A\u{2082}la\u{2082}`,
`ja\u{2081}le\u{2081}ton\u{2085}`), and U+2060 word joiner — glue, not joiners, because each can end a word. `ng'ombe`, `don't`, `mother-in-law` and
`col\u{b7}lecci\u{f3}` are one word each; `a--b` is two, because the second
atom confirms nothing; every other nonletter closes the word. **A digit beside
a letter joins the word** — `3rd`, `1Ki` — since splitting there would invent a
word that is in no text; **a run of digits with no letter is not a word at
all**, so `12,345` contributes nothing.

Joiners keep a word together because many heart languages write their clitics
with hyphens, and Austronesian reduplication is one word: `anak-anak`
("children") is not `anak` twice. UAX #29 would count it so, which inflates
`anak` and hides the real variants of `anak-anak`. MACULA and the WLC split at
the maqaf where `words/1` joins; that is fine, because `words/1` runs on
translations, not on the Hebrew source.

There is no dictionary and no UAX #29 at runtime. Eight corpora cannot justify
that, so `examples/word_breaks.rs` compares this rule against
`unicode_segmentation`'s word breaks over the 1,504-corpus fleet and records
the disagreement per script in [`../../evidence.md`](../../evidence.md).
`mise/tests/word_break_conformance.rs` names every difference over Unicode's own
`WordBreakTest.txt`, which holds no hyphen. Scripts
written without spaces — Thai, Lao, Khmer, Burmese, Han, Kana, Tibetan — defeat
both rules without a dictionary, and the word lanes abstain there rather than
pretend.

## The case fold, and what it costs

The hash is xxh3-64 over the word's scalars, each replaced by the first scalar
of `char::to_lowercase`. That is a **simple fold**, so `\u{df}` stays itself
and `\u{130}` loses its dot: `STRASSE` and `Stra\u{df}e` are two words here.
For a convention check that is the right trade — a full fold is a collator's
job, and neither case ever decides a finding on its own.

Words fit a `u64` only 12-23% of the time outside Latin (evidence.md,
2026-09-02), so the key is the hash and not the bytes. A hash cannot give a
length back, so the row carries the scalar count in one byte beside it: mean
and standard deviation over a corpus come from that alone, and hapax rate is a
fold over the same rows. Neither judges anything yet.

## What stood before, and who decides

A casing claim may only use positions where the *word* chose the capital. The
walk does not decide that. It records what stood in front of each occurrence —

```text
Before::None        a word, or space and then a word
Before::Start       the first word of the chapter, or of a verse
Before::Glyph(k)    the handoff context in front of it: the last glyph that is
                    not a quote or bracket, and whether a quote or a closing
                    bracket stood between
```

— and the judge asks the corpus's own **terminal table** what each context
does. `k` is the substrate's own `FollowKey`, so the table is learned on
exactly what is read here:

```text
He said. \u{201C}Go        Glyph('.' quoted)
he said, \u{201C}Name      Glyph(',' quoted)
he said, name        Glyph(',' bare)
one. (Two            Glyph('.' bare)      an opening bracket rides and marks nothing
forever.) To him     Glyph('.' bracketed) the period closed the parenthetical
said \u{201C}Go            None                 a word closes the chain
```

Whitespace rides too.

The table is `TerminalTable`, learned in [`judge.md`](judge.md) from the
substrate's `follows` lane: for each glyph, `upper / (upper + lower)` of the
letters it hands off to across the corpus. A glyph **forces** when that share
reaches `casing.terminal_upper_share_bp` (8,000 = 80%) on at least
`shared.floor` cased handoffs, and is **mixed** — no evidence either way —
while it stays over `casing.terminal_lower_share_bp` (2,000). `Start` always forces;
`None` is always free; everything else is the corpus's answer.

This is why there is no punctuation allow-list and no rule per script. Over
the committed tier the tables learned are (`q` = through a quote, `b` =
through a closing bracket):

```text
WA-en-ulb   '!' '!'q ','q '.' '.'q '.'qb ':' ':'q '?' '?'q   // '.'b is 33 of 54: PSA 136's refrain
francl      '!' '!'q '*' '.' '.'q '.'b '.'qb ':'q '?' '?'q '—'q '…'q
grcsr       '.' ';'                      // the Greek question mark
nya         '!'q '.' '.'q '.'b '.'qb ':'q '?' '?'q  // ','q is 7,653 bp: speech is not always capitalized
spaRV1909   '.' '.'b ':'b '?' '¡'        // the inverted opener, not '¿'
swhulb      '!' '!'q ','q '.' '.'q '.'b '.'qb ':'q '?' '?'q '`'q
amh, hin2017  (nothing forces — the script is uncased)
```

and the mixed ones, whose words casing leaves unjudged:

```text
WA-en-ulb   '-' '.'b ';'q '—'q          // '.'b: `Anakim.) Then the land`
francl      ':' '–' '—' '…'
grcsr       '⸆'
nya         '!' '*' '+' ','q '-'q ':' ';'q '`'
spaRV1909   '!' ','b ':' ';' ';'b '¿'   // ':' 7,922 of 14,345: `dirán: Su mujer`
swhulb      ':' ';'q '`'
```

and the `he said, \u{201C}Name` case answers itself: **en_ulb's bare comma is
not in that table** — 4,841 capitals in 47,299, 1,023 bp — **and its comma
through a quote is**, at 6,748 in 7,156, 9,429 bp. So `Name` after `, "` is the
punctuation's capital there, `name` after a bare comma stays free, and nya,
whose `, "` capitalizes three times in four, holds it mixed and judges no word
after it.

The verse clause is an **abstention, not a discourse claim**. Charter invariant
1 says a verse start is an address rather than a sentence boundary and that
word and adjacency state *may* cross a verse seam — and here it does: the scan
keeps its chain, its open word, and its joiner across the seam. All the clause
does is drop evidence at a position where nearly every translation capitalizes
regardless, which removes a numerator rather than adding a claim.

The doubles lane is the one place a verse seam ends something: each word
carries the `VerseKey` it starts in, and two words with different keys are
never a pair. Two segments of one verse share a key and still pair.

## The casing row

One `WordRow` per chapter, one `WordCount` per distinct
`(case-folded word, Before)`, sorted by that pair. `size_of::<WordCount>()` is
still **24 B**:

| field | bytes | answers |
| --- | --- | --- |
| `hash: u64` | 8 | the key; there is no packed alternative outside Latin |
| `counts: [u16; 4]` | 8 | Lower, Title, Upper, Mixed under this `Before` |
| `before: u32` | 4 | the packed `Before` |
| `len: u8` | 1 | scalar count, for the length channel and a hapax fold |

`Before` packs into four bytes because a `ScalarKey` is a code point and two
sentinels one past the last one spell `None` and `Start`. That is what keeps
the row at 24 B and makes `(hash, before.raw())` the sort key.

Widening the key costs rows, not bytes per row, and only at book grain: over
the committed tier a cased Bible's merged aggregate goes from 2.70-4.47 MB
keyed by hash alone to 3.35-5.25 MB keyed by the pair, **+17% to +24%**
(evidence.md, W3). Chapter grain barely moves — a chapter's vocabulary mostly
appears under one `Before` anyway.

Two shapes are deliberate:

- **A word with no cased letter is skipped by this lane entirely.** It cannot
  hold a casing convention, so `Form::Uncased` is counted nowhere here and
  refused on the wire. The price is that `Channel::WordLength` abstains in an
  uncased script too: a long uncased word is in no casing row to judge. What
  such a word is *not* absent from is the doubles lane below.
- **Counts saturate at `u16`.** A chapter is not where a word reaches 65,535
  occurrences, and the aggregate widens to `u32` immediately.

## The doubles lane

The second lane the same walk fills, one `DoubleCount` per case-folded word,
sorted by hash. **32 B**, and keyed by the hash alone — a double is a double
whatever stood before it, so `Before` has no business here.

| field | bytes | answers |
| --- | --- | --- |
| `hash: u64` | 8 | the key, the same xxh3-64 the casing lane uses |
| `uncased: u16` | 2 | occurrences the casing lane refused: uncased, or a held Shift |
| `bare: u16` | 2 | followed by itself, whitespace only between |
| `separated: Box<[(FollowKey, u16)]>` | 16 | followed by itself, nonletters between, one entry per distinct separator context |

`bare` and `separated` are two claims and never one: `na na` and `na, na` have
different denominators and different reasons to be a slip
([`../../rules/word-conventions.md`](../../rules/word-conventions.md)). The
comparison is by the case-folded hash, so `The the` is a double.

**`separated` is keyed by the separator's handoff context, not by a bare
count, because a comma-separated pair and a period-separated one are not the
same claim.** A real Bible's separated rows are half sentence-boundary
coincidence — `go. Go home.` is the end of one sentence and the start of the
next, not a doubled `go` — and the walk cannot tell the two apart; it does not
read the terminal table. The judge does: it sums only the glyphs
[`TerminalTable::forces`](judge.md) says NO to, so a separator whose last
glyph forces a capital contributes nothing to the numerator, and a word whose
EVERY separated pair forces never gets a row at all. `Words::locate` reads the
same table before it sites a separated pair, so the counts and the sites never
disagree about which pairs are real. This is learned per corpus like
everything else the terminal table decides — no punctuation allow-list, and a
`.` that does not force in one corpus can still force in another. Measured on
`en_ulb` (evidence.md, W2): 33 doubled rows fall to 28, because five words —
`go`, `in`, `there`, `up`, `all` — had no separated pair whose separator was
anything but a forcing glyph, while a word like `Israel` (both a comma pair
and a period pair) keeps its row at a smaller count, since the pattern key is
still `(hash, separated)` and not per glyph.

**A pair rides through nothing.** Only a letter, glue, or digit between the two
occurrences disqualifies them — and each of those means the walk dropped a
token there, since a digit run holding no letter is no word at all. So
`na 3 na` is not a double, and `go--go` is a separated one, because `a--b` is
already two words.

`uncased` is the lane's other job, and it is what lets an uncased script be
judged for doubling at all. The two lanes **partition** a word's occurrences —
a cased occurrence is counted by `WordCount`, an uncased one by
`DoubleCount::uncased` — so the doubled channel's denominator is their sum and
needs no special case per script.

**This is where "uncased scripts pay nothing" stops being true, on purpose.**
The walk now hashes every word, and an uncased chapter holds one doubles row
per distinct word instead of an empty casing row. Measured over the tier
(evidence.md, W2), per Bible: a cased corpus's doubles lane is 1 KB to 17 KB of
chapter rows against 2.0-9.6 MB of casing rows — under 0.3% — because only a
word that actually doubled gets a row. An uncased corpus pays the whole lane:
amh 1.09 MB of chapter rows and a 1.04 MB aggregate against ~0 before, hin2017
4.96 MB and 2.35 MB. That is the price of the channel in an uncased script, and
hin2017 fires 14 doubled rows for it while amh fires none.

**The seam rule is the fold's own.** The walk is per chapter, so a chapter seam
ends a pair and there is no carry — the same ruling `substrate.md` makes for a
run. A **verse** seam does not: the scan keeps its state across one, which is
charter invariant 1 (a verse start is an address, not a sentence boundary).

## The letter-run lane

The third lane, and the only one whose key is a scalar rather than a word: one
row per **letter this chapter ever repeated inside a word**, sorted by that
letter, with seven counters for run lengths `2..=8+`.

```text
"Shout joyfullly to God"    'l' [0, 1, 0, 0, 0, 0, 0]   one run of three
"the tree stood"            'e' [1, 0, …]  'o' [1, 0, …]
```

`(ScalarKey, [u16; 7])` is **20 B**, and there is one row per letter, not per
word: a corpus has at most a few dozen letters it ever doubles, so the lane is
bounded by the script's alphabet and never by the vocabulary. Measured over the
tier (evidence.md, W4) a whole Bible's merged lane is **7-33 KB**, against
1.4-5.3 MB for the other two.

Three rules, each one the walk already applies elsewhere:

- **Glue rides its base** (charter invariant 8), so a combining mark neither
  breaks a run nor lengthens it: `e\u{301}e` is a run of two.
- **The fold is the hash's own**, the first scalar of `char::to_lowercase`, so
  `Ee` is a run of two and the key is the lowercase letter.
- **Anything else breaks the run** — a digit, and the joiner a word rides
  through — because each of those is a real boundary inside the word.

**Uncased scripts count here.** A word with no cased letter is refused by the
casing lane and counted whole by this one, so a Hebrew or Devanagari repeat is
a repeat like any other and no script needs a rule of its own. A script that
never repeats a letter produces an empty lane and pays nothing.

Lengths saturate into the last lane, so a run of eighty `a`s and a run of eight
are one key. Nothing in the corpus tier reaches it.

## The fold

`WordAggregate` is the book's rows merged by hash with `u32` counts — all three
lanes, each in its own key order — plus `cased: bool`, whether the book holds a
cased letter at all. **A word never
crosses a masked `\c`**: the chapter seam is an edge of text for a word exactly
as it is for a nonletter run, which is the ruling `substrate.md` already makes.
So there is no seam state here, no carry, and the fold is a plain merge whose
result cannot depend on the order rows arrive in — which is what makes a
cached row and a fresh one indistinguishable.

## The corpus tally

`WordTotals` is the fold one level up: every book's `WordAggregate` merged by
`(hash, before)` into one row per pair, carrying the four form lanes and how
many books hold the pair at all. `WordTotals::by_word` hands the judge one
word's rows at a time, and the judge sums whichever `Before`s the table left
free.

```text
merge([GEN, MRK])   hash(david) None [2, 40, 0, 0]  holders 2
remove([old MRK])   hash(david) None [2, 38, 0, 0]  holders 1
add([new MRK])      hash(david) None [2, 39, 0, 0]  holders 2
```

The doubles and letter-run lanes ride the same tally and the same two updates,
keyed by hash and by letter, and the doubles lane answers one more question
there: `WordTotals::doubling_share_bp` is
the **recusal statistic** — distinct words doubled twice or more, over the
union of the two lanes' vocabularies, in basis points. It is a share and never
a count, so Jonah and a whole Bible answer the same way.

The before dimension has to survive into the tally: which positions are free
is a *judging* decision, and a host must be able to move
`terminal_upper_share_bp` and re-judge without re-walking a chapter. For the
same reason dispersion is no longer carried here — a row's `books` is counted
at judge time from the aggregates, because it counts books holding part of a
numerator whose shape the config decides.

The point of the two updates is that a resident host does not merge 66 books
again on every publication — 4.7 ms of a 4.9 ms warm republication before this
existed (evidence.md, W1). `add` and `remove` are one tandem walk over two
hash-sorted sequences, and the result is exactly `merge` over the books left:
`holders` is why, since a row whose lanes the table later reads as forced is
still a row a fresh merge holds, and only its last book leaving takes it away.

`Words` is therefore retained at BOOK grain — `RETAIN_CHAPTERS = false`, and
`release` puts the chapter's row back to its 24-byte default, flagged
`released`, once the fold has read it. The flag is what `is_released` reads:
an uncased chapter's row is empty too, and it is whole. A host re-walks a whole
edited book instead of one chapter and keeps 3.4-5.3 MB per Bible instead of
7.5-9.6 (evidence.md, W1 grain and W3); only this member re-walks, because the
tuple's `remap` leaves its neighbours' retained rows alone. A host is free to
exempt a few books it expects the next keystroke in — `galley::sous::Expediter`
exempts two, and pays `observation_bytes` for them — which buys back the
one-chapter walk for the book being typed in without buying the whole Bible.
The seam is `galley/src/sous/expediter.md`.

## Judging, and placing

`Words::judge` merges the tally and calls the word channels
([`judge.md`](judge.md)); `Words::judge_resident` calls the same channels over
a tally a host already holds, which is the only difference between the two. A
corpus whose aggregates are all `cased == false` emits no casing and no length
row; the doubled and letter-run channels judge it anyway.

`Words::judge_kept` calls them over the keys `moved_keys` named alone, merging
what it judges into the patterns a host kept — equal to `judge_resident` row for
row, which a debug build asserts against a whole judge.

All three read the terminal table out of the sink, where `Substrate::judge` put
it — `Doubled` does not use it, but it abstains with the others rather than make
`Words` alone into a pass that publishes.
That is a real order: `Brigade` judges the substrate first, and **`Words`
alone abstains** rather than invent a forced rule of its own — pinned by
`words_alone_abstain_because_nothing_published_a_terminal_table`. The table is
corpus evidence the substrate already holds, and merging its follow lane a
second time inside the word pass would be the same numbers computed twice.

`Words::firing` names the table positions whose word this book's own counts
hold, so a book without the word reads no text. It walks each lane with its own
cursor, because the doubled rows come after the casing rows and restart at the
lowest hash; a letter-run row is a probe into its own lane, which is dozens of
rows long and not thousands. On the casing lane it is deliberately **position-blind**: it asks
whether the book holds the `(hash, form)` at all, not whether it holds it free.
A superset costs a rescan that finds nothing; reading the terminal table there
would put a judging decision inside a site cache key. On the doubles lane there
is no free/forced split to be blind about, so a book claims a doubled row
exactly when it doubled that word that way.

`Words::locate` rewalks the book with the same scan, reads the same table, and
sites what the counts named — a casing row's free occurrences, a length row's
every occurrence, a doubled row's every pair, a letter-run row's every run —
one `Convention` row per span, carrying `Reasons::CASING`,
`Reasons::WORD_LENGTH`, or both when one word fires both. A doubled pair is its
own span and its own row, because the span covers **both words and the
separator** and so is not the word's span at all; it carries
`Reasons::DOUBLED_BARE` or `Reasons::DOUBLED_SEPARATED`.

A letter-run row's span **is** the word's, since the run sits inside it, so a
word this channel and the casing channel both name is ONE row carrying both
bits and the finer channel's index — the same merge casing and length already
make. The count is runs and not words, so the rare word holding two firing runs
emits a row per run, and the first of them is the one the merge absorbs.

The walk restarts at every chapter — a word chain and a doubled pair both end
at a seam — so one chapter's rows are the rows a whole-book rescan finds there.
`Words` therefore answers yes to `ChapterPass::CHAPTER_SITES`, places nothing in
`locate_book`, and puts every row in `locate_chapters`, which a host may call
for one chapter and replay the rest of the book from a cache.

The rescan is the same walk over the same table, so it must agree with the
counts exactly: `tests/casing_agree_with_counts.rs` is that equality over a
synthetic sweep and, ignored, over every chapter of the 8-corpus tier, one
channel at a time. It is why `locate` takes the book's verse rows — the map
read them to record `Before::Start`, and a rescan that could not read them
would place occurrences it never counted.
