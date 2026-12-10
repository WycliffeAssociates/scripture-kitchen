# Level 3 — number integrity (planned)

**Claim.** *This verse's source writes the number 42 and the target verse has no 42*, or
*the target verse writes 42 and its source verse, which writes its numbers as digits, has
no 42.*

Planned, not built, and not asked to ship (Will, 2026-12-10). Borrowed from Aquilla's
number-integrity check at the word-alignment thread's request; it needs verse pairing only,
no alignment.

**Direction since (2026-12-10), waiting on how the word-alignment work lands.** The
digits-against-the-source design below checks only ~390 numbers a Bible against en_ulb,
which spells its numbers out. The reshaped rule:

- **Source of numbers:** the original, through recipe. MACULA marks numerals (Hebrew
  `type` "cardinal number", 6,391 tokens; Greek Louw–Nida 60, 1,225) but not their values,
  and its Hebrew tag also catches homonyms (H8336 linen, H8141 year, Beersheba), so a
  hand list of numeral Strong's numbers (singular/plural for Hebrew) is the filter.
  Verses map through canon's versification.
- **Learning:** each project learns which of its words (digits included) go with each
  numeral by verse co-occurrence, as `--names` learns spellings. On BSB, with no aligner:
  δύο→two 93% of its verses, ἑπτά→seven 97%, δώδεκα→twelve 92%, τρεῖς→three 97%.
- **Flag:** a verse whose original holds a numeral (not one) when none of its learned
  words appear. A converted unit is flagged too. On BSB, 2,784 of the 3,016 verses whose
  original holds a number show one; the rest are mostly "both" for two (45), the homonyms
  above, and verse-numbering offsets. The 14 BSB digits with no original numeral are all
  verse-numbering offsets.
- **Values:** compared only for digits, later; Hebrew compounds (Gen 5:5's "nine hundreds
  years and thirty years") need a composition rule first.

Lands after recipe-2026-12 merges.

```text
GEN 5:5   source  930 years        target  "939 ans"     → 930 missing, 939 has no source
NUM 1:46  source  603,550          target  603.550       → agree (one value)
EZK 40:5  source  6                target  ٦             → agree (Arabic-Indic 6)
JHN 21:11 source  153              target  "cent cinquante-trois"   → abstains: the target writes numbers as words
```

## What it needs to be true

- **Pairing.** The source verse comes through the [Level 3 pairing law](length-proportionality.md#pairing):
  the same key and occurrence ordinal, or a bridge against the exact contiguous run of its
  verses on the other side. A partial overlap or one-sided key abstains and stays an
  `AlignmentFact`, as for presence and length. No new seam is needed: sous already pairs
  a target with its declared source.
- **Numbers.** The scanner [number shapes](number-shapes.md) already uses
  (`core/src/words/numbers.rs`): a maximal run of `\p{Nd}` groups joined by one separator
  from `,` `.` `'` `’` or a space separator (ASCII, NBSP, thin, narrow NBSP), ended by `:`
  or `-`. Its value reads each digit by its Unicode numeric value, so `४२`, `٤٢` and `42`
  are all 42. A joined number's value is its groups concatenated when every group after
  the first is three digits long (`603,550`, `1 000`); otherwise each group is a number of
  its own (`3.5` is 3 and 5). Verse text only: `\v`, `\c`, footnotes, cross-references and
  other notes are not verse text, as for every sous lane.
- **Values, not shapes.** `1,000`, `1.000` and `1000` are one value here. Which shape a
  project uses is the number-shapes finding's job, and a mixed project is not reported
  twice.

## What it does NOT model

- **Numbers written as words.** `forty` and `40` never meet: reading number words needs a
  grammar per language, which sous does not have. This is why the rule is narrow on
  English gateways. ULB spells out almost every number. Of en_ulb's 31,001 verses, 363
  hold a digit, so against en_ulb the rule has roughly 390 numbers to check in a whole
  Bible. BSB writes more digits (1,781 verses, about 6,900 numbers).
- **Legitimate differences.** Each of these looks like an error and none is excused:
  - a different source edition counting differently (the LXX's ages in Genesis 5);
  - a translation that turns a number into a phrase ("a dozen") or a unit conversion
    ("40 kilometres" for "25 miles");
  - a footnote that carries the number instead of the text;
  - a reordered verse bridge.

  The finding says the two verses disagree, not which one is right.
- **Order and position.** The two sides are compared as multisets per verse. Which 3 is
  which, and where it sits, is not claimed.

## The shared contract, answered once

1. **Observation:** per verse, the multiset of number values in verse text, with each
   number's span, on both sides. The source side retains values only: a few bytes a
   number, about 1.5 KB for en_ulb and 28 KB for BSB.
2. **Claim:** a *missing* number (source value with no equal target value, counting
   multiplicity) or an *unmatched* number (a target value with no source counterpart).
   Each names the verse and both multisets as evidence.
3. **Not established:** which side is right; anything about numbers written as words.
4. **Conditioning and abstention:** the per-verse signal is exact, so the only judgment
   is whether each direction can speak for this pair.
   - *Missing* speaks only when the target writes numbers as digits. Its gate is a
     corpus fraction: of the paired verses whose source holds a number, the share whose
     target holds any number. It must clear the shared ladder's share for that many verses
     (support floor 5, `DEFAULT_STEPS`), as the convention lanes do. A Bible that writes
     numbers as words has a share near 0 and the direction is silent.
   - *Unmatched* speaks only for a verse whose source holds at least one number. A target
     digit against a source that spells its numbers out is a convention difference, not
     evidence. Measured on en_ulb, this direction would otherwise fire on almost every
     target number.
5. **Map/fold/judge:** the map collects each chapter's numbers per verse for whichever
   side it walks. The fold keeps them per book, as the source-compared lanes do. The judge
   pairs units, takes the corpus fraction for the gate, then diffs each pair's multisets.
6. **Config:** an on/off switch for the lane and the shared ladder. The ladder re-judges
   without re-mapping. A source registered before the lane existed holds no numbers; it
   reports as waiting on its text, as source copy does.
7. **Wire:** one row per verse pair with any disagreement, holding the missing and
   unmatched values plus their target spans (the unmatched ones). The values themselves
   are the digest; a consumer can't recover them from the text. New finding code
   `numberIntegrity` with two message ids (`numberIntegrity.missing`,
   `numberIntegrity.unmatched`); group `numbers`, scope `verse`.
8. **Pinned, synthetic by construction:**
   - a changed number (`930` → `939`) gives one missing and one unmatched;
   - a dropped number gives missing only, and an added one gives unmatched only;
   - `1,000` against `1000`, `१०००` and `1 000` all agree;
   - `3:16` reads as 3 and 16, and `3.5` as 3 and 5;
   - a target that writes numbers as words: missing is silent below the gate and fires
     above it;
   - a source verse with no digits: unmatched is silent;
   - a bridge `\v 1-2` against verses 1 and 2 pools both;
   - a partial overlap abstains;
   - a footnote number and a `\v` number are not counted;
   - cold publish equals edit-by-edit.

## Measure before building

- On `bdf_reg` and `examples.bsb` against `en_ulb`, and on `bdf_reg` against `examples.bsb`:
  the gate's fraction, rows per direction, and the first twenty rows read by eye.
- Planted changes in en_ulb against itself, to confirm every plant is found and nothing
  else fires.
- Whether the source side's retained values change the source's cost enough to matter
  (expected: no; source copy's word hashes are 2.77 MB).

## Open

- A number with three-digit groups after a point (`1.500`) is 1500 here. A project that
  writes decimals that way (`1.500` meaning one and a half) would misread; none of the test
  corpora does. Decide if one turns up.
- Which source when a project declares more than one: each pair is judged on its own, as
  for length, unless the measurements say otherwise.
