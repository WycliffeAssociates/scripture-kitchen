# Level 1b — character inventory

One shared observation substrate counts every scalar a chapter holds. The
census covers letters too, so a stray letter in a small alphabet reaches the
rarity roster; placement, directed neighbors, run shape, and dispersion are
recorded for punctuation, symbols, digits, and nonletter grapheme atoms only,
and never as occurrence lists. These are views over one model, not twenty
independent rule implementations. Convention-learned lane.

Status: substrate walk landed (`sous_core::substrate`); judging landed
(`sous_core::judge`), so a project's patterns are on the wire; sites landed
(`sous_core::sites`, D2b), so each pattern's matching runs are on the wire
beside it as `Convention` rows. D3 completed the ladder with G2's pooled
neighbours and put books-touched on every row.

## Evidence questions

### Placement and neighbor ladder

Ask where a glyph or run sits, from coarse to fine:

| grain | comparison | example for comma |
| --- | --- | --- |
| G0 | outer class: letter, space, digit, nonletter | attached versus spaced |
| G1 | outer class conditioned by run composition | attached inside a digit-bearing run |
| G2 | pooled neighbor category | followed by a quote of any spelling, or by a sentence terminal of any script |
| G3 | exact nonletter neighbor | followed specifically by `.` |

Letters are never individuated as neighbors. Fine grain is used only when its
opportunity count clears the evidence floor; otherwise judgment falls back to
the coarser pool rather than becoming silent.

G2's pools are derived from Unicode properties, never from an ASCII list:
`Quotation_Mark`, then `Ps | Pe | Pi | Pf`, then `Dash`, `Sentence_Terminal`,
`Terminal_Punctuation`, `Nd`, symbol, other — first match wins, so `«` is a
quote and not a bracket, Ethiopic `።` and danda `।` are terminals beside `.`,
and the Arabic comma `،` is a separator. G2 and G3 share a denominator, so
they are entitled together: G2's contribution is that it names a *kind* of
neighbour, gathering three spellings of one convention into one row. A pool's
share is never under a member's, so a G2 row never fires alone; the channel is
off by default and the pool table is kept for grouping and later rules.

Directed pairs belong to their first member and are described as logical
start/end relationships, never visual left/right.

A **book edge** is the fifth outer class the substrate records and the one G0
never convicts on: the neighbour a glyph has at the start or end of a file is a
fact about the file, not about the language. The edge occurrence stays in the
denominator, and the glyph is judged by its other side.

### A run inside a word

A mark between two letters is one placement claim; two or more different marks
between two letters are the same claim, credited to the run's terminal:

```text
mbu,"Sinjila     ',' sees a letter and '"'; '"' sees ',' and a letter
                 the run sees a letter on each side  → '"' both=Letter
abc"def          '"' both=Letter, as before
c,,d             one mark repeated: run length's question, not this one
```

The terminal is judged against its own occurrences: lone marks inside a word
alone, and runs together with them. So a translation whose `"` never sits in a
word flags `,"Sinjila`, and one whose `'` lives in `ng'ombe` does not flag
`,'Inzu`; a habit of runs (`للناس:"ما`, 109 times) never hides a lone
`abc"def` (judge.md, "Placement").

Measured before → after:

| corpus | joint rows | joint occurrences | sites | read |
| --- | --- | --- | --- | --- |
| lto_reg at 164e295 | 1 → 1 | 14 → 31 | 167 → 183 | +17 `,"` `?"` `."` `?,"`, all fixed by the reviewer; 16 `,'` silent beside 317 `ng'` |
| lto_reg at 7c82ce2, 9e44e29 | 0 → 0 | 0 → 0 | unchanged | the reviewer's fixed text |
| en_ulb NT | 0 → 1 | 0 → 2 | 117 → 117 | `man—"I tell`, `confessed—"I am`: typography, already sited by `—` next=Nonletter |
| test tier, 8 corpora | 5 → 10 | | | en_ulb `—"` ×6 and `."(`, francl `Jésus-(Christ)`, grcsr `—⸂` ×2, nya `,”Iwe` |
| fleet, 1,504 corpora | 356 → 715 | 2,860 → 4,668 | | none lost; added per corpus p50 0 / p90 3 / p95 7 / max 45 |

The fleet's top additions read as slips: `ahi,”ati` ×25 (tczchongthu), `yu,'Sapos`
and `olsem,''God` (tpi), `wuma.>>Adama` ×37 (asg), `dijo:"¿De` and
`tierra?¿No` (es-419), `re,<<Seenge` ×21 (eka). Judging runs on their own share
instead flagged every Chinese `」，`, the tone digits of Chinantec `²³`, and
Lao's zero-width runs: 9,787 occurrences, so the runs stay pooled.

### Run length and composition

Run length is judged against that glyph's own run history and is conditioned
by composition. Same-glyph continuations and mixed runs remain distinguishable
in retained observations.

A **digit breaks a run** and is never a member of one, so `12,345,678` is two
lone commas each between two digits rather than one mixed run of nine. The G0
pair says what a reviewer would say — a comma between digits — and G1 is left
to describe punctuation pile-up, which is what it is for. Digits still pool
into the census under one key, still form G0 pairs, and are still an outer
class; only the run lanes stop seeing them.

### Absolute rarity

A very low corpus count produces a roster for review. Rarity is a list, not a
claim that a glyph is wrong. Accepted glyphs use suppression, not a threshold
distortion.

**Letters are in the roster.** A Hawaiian translation uses thirteen letters;
a stray `z` is exactly the kind of slip a rarity roster should surface, and
the `scalars` lane counts every scalar. The neighbor ladder still never
individuates letters; this is the census only.

Abstention for large letter inventories is **ruled**: `letter_roster_bound`
defaults to 500 distinct letters, above which letters leave the roster and the
report says so. The fleet census found every alphabet under 300 distinct
letters and every logographic corpus above 3,000, with an empty band between
(see the inventory census row in [../evidence.md](../evidence.md)). A second
floor, `letter_roster_min_letters` (default 5,000, about two chapters), keeps a
ten-verse draft from rostering `q`, `x`, `z` by sample size; nonletters have no
such floor. `LetterRoster::Auto | Always | Never` overrides both.

### The capital a glyph hands off to

The `follows` lane records, per run terminal, the case of the letter it hands
off to. Two rules read it, and they are opposite questions on one count.

`terminal_upper_share_bp` (80%) decides **forced from free** for a word: above
it, the punctuation chose the capital, so that position is no evidence about
the word's own habit ([word-conventions.md](word-conventions.md)).

`sentence_start_upper_bp` (98%) decides **whether every exception is worth a
look**: a glyph that hands a capital off 98% of the time or more is held to
that, and each lowercase letter after it is one site for review. The row is
`lower / cased`, so the fraction a reviewer reads is the exception's own. A
glyph that never slipped fires nothing, and a glyph followed only by uncased
letters has no denominator and abstains — so an uncased script pays nothing
here, as it pays nothing for word casing.

The bar is high on purpose. At 80% this would flag every lowercase word after
a comma in a corpus that reports speech; at 98% it flags only what the
translation itself treats as a near-certainty, which is why the committed tier
fires a mean of 0.9 rows per corpus (see the sentence-start row in
[../evidence.md](../evidence.md)).

The atom credited is the run's **terminal**, not the glyph a reader would name:
`.\u{201d} he` is the closing quote's handoff. That is what the counts say, and
the sites must agree with the counts.

### Dispersion

Books-touched rides on the pattern row and books-possible is the publication's
book count; there is no gate. Genre can legitimately cluster punctuation and
the project's book set is not the engine's business, so nothing thresholds,
flags, or suppresses on dispersion — it is annotation and ranking only. A
small "forgiven but clustered" review group may surface above-band patterns
without turning dispersion into a gate.

## Observation

`sous_core::substrate` is the one walk every question above reads from. One
`ChapterRow` per chapter, each lane a sorted vector, seams resolved in the fold
(shape and argument: [`../core/src/substrate.md`](../core/src/substrate.md)).
What the counts are judged into — the entitlement rule, the ladder, and the
emission order — is [`../core/src/judge.md`](../core/src/judge.md).

| lane | answers |
| --- | --- |
| `scalars` | absolute rarity, the dense census letters included, and every denominator |
| `pairs` | G0 placement: the outer class either side of a nonletter |
| `runs` | run composition — the exact scalar sequence, so G1 conditioning and the G2/G3 in-run neighbours are reads, not a second walk; a digit breaks a run and is never a member |
| `run_lengths` | run length against that glyph's own history, derived from `runs` rather than stored twice |
| `follows` | the casing a run terminal hands off to |
| `lead`, `trail` | the two open edges a masked `\c` would otherwise swallow |

Dispersion and per-book occurrence are fold products over these, not stored
rows. Sites are absent by construction: nothing here records a position.

## Fraction bands

The initial readable staircase is a shipping candidate, not an eternal
constant:

| opportunity count | minority share eligible for review |
| --- | --- |
| under 5 | abstain; rarity owns the roster |
| up to 10 | 25% |
| up to 100 | 10% |
| up to 1,000 | 3% |
| up to 10,000 | 1% |
| above 10,000 | 0.3% |

Judging expresses these in basis points, so 0.3% is exact and every step is a
config field (`sous_core::judge::Staircase`). A key fires when its share is
strictly under its rung.

Fleet evidence found this approximates `0.8 / sqrt(n)` and sits in a broad
valley between slip-shaped minorities and competing conventions (see the band
sweep row in [../evidence.md](../evidence.md)). Keep the five explicit bands
for speakability. A master sensitivity control, if later needed, moves a
calibrated global mapping; it does not fit itself to the open project.

Each evidence channel judges independently. A site fires when any entitled
channel passes. The UI may headline the strongest reason, but the finding
retains every independently sufficient reason and one run still yields one
finding.

## Required examples

- `ng'` used 851 times across books is learned as convention and stays silent.
- 818 letter-attached commas in only three books become one pattern row in the
  "forgiven but clustered" group, not 818 findings and not silence.
- `word?.` can fire on the exact pair when its specific opportunity set is
  strong even though the individual glyphs are common.
- `mbu,"Sinjila` fires through its terminal `"` although `,"` closes speech
  hundreds of times, and `sent?—As` stays silent where `—` lives inside
  words.
- `,..,` can fire on run length when its outer placement is ordinary.
- `600,000` is a lone comma between two digits, not a mixed run of six, and
  `130.` is a period standing alone: a digit breaks a run.
- `...` in an ellipsis-writing corpus is excused by its entitled run history.
- A strange comma/backtick pair fires through the rare member when the common
  comma has no entitled exact-pair evidence.
- French guillemet spacing, Amharic `::`, uncased Amharic, and a glottal-stop
  apostrophe convention self-abstain without allow-lists.
- In a ten-verse draft, a 1-of-6 comma pattern is a cheap review rather than a
  small-sample silence.
- Low Line used 28 times across six books reads "rare but dispersed"; `}` used
  once or twice appears in the rarity roster.
- A question mark before `”`, `"`, and `’` is one pooled-quote row, not three
  exact pairs a reviewer has to add up.
- ZWJ/ZWNJ in Indic text never enters the inventory (charter invariant 8).
- A corpus that writes a capital after 500 of 502 periods flags the two
  lowercase words, and the site is the word, not the period.
- A comma a tenth of whose handoffs are capitals says nothing about the
  lowercase words after it.

## PO checklist absorbed by this lane

The substrate covers spacing around punctuation, free-floating spacing-clone
marks, orphaned punctuation, repeated punctuation, punctuation/quote order,
phrase-ending marks at logical seams, word-medial punctuation, unexpected
glyphs, lowercase after a learned terminal, and digit-lane census shapes.
These are catalog views and reasons, not separate hot-loop rules.
