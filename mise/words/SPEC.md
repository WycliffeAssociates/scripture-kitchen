# words/1

Where a word starts and ends in scripture text, and how a word is folded for
comparison. Every kitchen crate that splits text into words uses this rule:
sous-chef counts by it, galley's whole-word find matches by it, and an
alignment pack's target words and verse hashes are cut by it. A pack records
`words/1` as its `words_target`, so any reader can split a verse the same way
and check the pack's hash against it.

The reference implementation is `mise::words` (`for_each_word`, `fold`). The
cases in `conformance.tsv` are its answers; another implementation conforms
when it gives the same spans and folded words for every case.

## Classes

Each Unicode scalar is classified from **UCD 17.0.0**:

| Class | Scalars |
|---|---|
| letter | `Alphabetic` (DerivedCoreProperties), or glue |
| glue | General_Category `Mn`, `Mc`, `Me`; Grapheme_Cluster_Break `Extend`, `SpacingMark`, `ZWJ`; and the word glue below |
| digit | General_Category `Nd` |
| joiner | exactly the scalars listed below |

Word glue: soft hyphen U+00AD, modifier letter colon U+A789, superscript
digits ¹ ² ³ ⁴ ⁵ (U+00B9, U+00B2, U+00B3, U+2074, U+2075), subscript digits
₁ to ₅ (U+2081 to U+2085). These sit inside or at the end of words in real
texts: soft hyphens for line breaking, ꞉ and the digits as tone marks.

Joiners: apostrophes `'` U+0027 and `’` U+2019; hyphens `-` U+002D, `‐`
U+2010, `‑` U+2011; Hebrew maqaf `־` U+05BE; Armenian hyphen `֊` U+058A;
Canadian syllabics hyphen `᐀` U+1400; middle dot `·` U+00B7.

## The rule

A **word** is a maximal run of letters and digits that holds at least one
`Alphabetic` scalar, where the run may continue through a single joiner if
the scalar just before the joiner is a letter and the scalar just after it is
a letter.

So:

- `don't`, `father-in-law`, `בֶּן־הֲדַד`, `col·lecció` are one word each.
- A digit after a joiner does not continue the run: `a-3rd` is `a` and `3rd`.
- Two joiners in a row end the run: `a--b` is `a` and `b`.
- Glue counts as a letter on either side of a joiner, so a tone-marked
  `na³-ka` is one word.
- A run of digits alone is no word: `12,345` has none. Digits inside a word
  stay: `3rd`, `1Ki`, `x2`.
- Everything else splits, including commas, periods, colons, en and em dashes,
  slashes, quotation marks other than the two apostrophes, the backtick,
  geresh, ano teleia, the Ethiopic wordspace, U+2060 word joiner, no-break
  space and emoji.
- A mark with no letter before it starts the word that follows it.
- Scripts written without spaces (Thai, Chinese, Japanese, Myanmar, Khmer,
  Lao, Tibetan) are not segmented: a run between spaces or punctuation is one
  word. Word counts mean little there, and the check should abstain on them.

Spans are reported as byte offsets in UTF-8 (the reference implementation)
and as UTF-16 code units (`conformance.tsv` gives both, for JavaScript).

## The fold

A word is compared after folding each scalar to the first scalar of its full
lowercase mapping. This is a simple fold, per scalar, with no context:

- `ß` stays `ß`.
- `İ` becomes `i` (its combining dot is dropped).
- Final sigma is not special: `ΣΟΦΙΑ` folds to `σοφια`.

There is no Unicode normalization. Text is taken as written, so a precomposed
`é` and `e` + U+0301 are different words.

## Versions

Changing any of the following is `words/2`, because it moves word boundaries or
folded forms, and with them every verse hash in every alignment pack:

- the joiner set
- the glue set
- the digit rule
- the fold
- the UCD version
- adding normalization

A new version gets a new name, a new `conformance.tsv` and a recorded
measurement, and readers refuse a pack whose `words_target` they do not
implement.

Candidates are tracked in the planning item "words/2: the measured
candidates". One example: some Hindi, Marathi and Gujarati texts type an
ASCII colon for the visarga (`दु:ख` beside `दुःख`). The colon splits the word,
and the conformance file records that.
