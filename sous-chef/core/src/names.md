# `sous_core::names`

```text
sous --names --source testData/exampleCorpora/en_ulb ~/Downloads/bem_reg
  Possible name spellings: names one edit apart, or two when long. 1137 confirmed, 13 unconfirmed, 1013 dropped by the source.
  Israeli (2281)   ← 15 spellings   GEN 32:28, GEN 32:32, GEN 33:20
      Isreali (269)   confirmed   GEN 43:11, EXO 1:1, EXO 1:7
      Israele (34)   confirmed   1KI 8:43, 2KI 10:36, 2KI 14:24
  Aaroni (207)   ← 3 spellings   EXO 4:14, EXO 4:27, EXO 4:28
      Aroni (139)   confirmed   LEV 1:5, LEV 1:7, LEV 1:8
      Aarone (16)   confirmed   LEV 3:5, LEV 3:13, LEV 13:1
      Aaron (10)   confirmed   LEV 10:4, LEV 16:17, NUM 2:1
  Pelishiti (112)   ← 8 spellings   GEN 21:32, GEN 21:34, GEN 26:1
      Filishiti (11)   confirmed, two edits   1SA 22:10, 1CH 10:1, 1CH 10:2
  Dropped: the source names someone else in their verses.
      Abramu (55) ≠ Aramu (152)
      Adamu (19) ≠ Aramu (152)
      Saulo (149) ≠ Paulo (215)
      Daidi (1) ≠ Davidi (760)
```

`--typos`'s sibling, for names only: an action a reviewer asks for. It
publishes nothing and is never judged, and the Expediter's publish path never
runs it. `sous --names <target> [--source <dir>]` reads USFM or vref, and so
does galley's `names()` on the handle (`wasm.md`).

## A likely name

A case-folded word is a likely name when its free occurrences are at least
90% Title (`share_bp` 9,000) and at least one is (`min_free`). A free
occurrence is one the casing lane counts: it is not a verse or chapter start,
and it does not follow a mark the corpus's own terminal table holds forcing
or mixed.

```text
na Aaroni aile ×2, Aaroni aile ×3     aaroni   free 2 of 2 Title     a name
bamo kuli aile ×3, na Kuli aile ×2    kuli     free 2 of 5 Title     no name
Kula aile ×3                          kula     no free occurrence    no name
```

A target spelling under four scalars (`min_scalars`) is never compared.

## Variants

Two spellings are variants when they are one Damerau edit apart: an insert, a
delete, a substitute, or a swap of two adjacent scalars (optimal string
alignment). Two edits are allowed only when both spellings hold at least eight
scalars (`long_at`).

```text
Aaroni / Aroni          1    variants
Egypto / Egytpo         1    a swap
Pelishiti / Filishiti   2    variants, both nine long
Manasse / Manaseh       2    seven long, not compared
```

Each spelling, commonest first, joins the commonest head within reach. A
spelling that reaches no head becomes one. Groups are ordered by head count
and then text, and variants the same way.

Pairs come from symmetric deletes. Each name is indexed under itself and
every string one delete away, or two for a long name. Pairs that share a key
are then checked with a bounded OSA distance. Two other methods gave the same
pairs and lost (`evidence.md`, 2026-12-07):

| corpus | names | deletes | all pairs, length ±2 | neighbourhoods over the alphabet |
| --- | ---: | ---: | ---: | ---: |
| en_ulb | 3,004 | 12 ms | 189 ms | 6.8 s |
| Bemba | 4,982 | 27 ms | 544 ms | 9.4 s |
| nya | 5,400 | 32 ms | 623 ms | 16.1 s |

The walk costs more than the pairing: about 100-250 ms per Bible.
`names/tests.rs` pins deletes against every pair compared.

## The source filter

With a source, each spelling's verses pair to source verses with the same
law the length lane uses (`pair_keys`, or `pair_keys_across` given a
crosswalk). In those verses, the spelling's top set is the source's likely
names that occur in the most verses. Each name counts once per target verse.

```text
Aroni's verses     → {aaron}           head Aaroni → {aaron}   confirmed
Adamu's verses     → {adam}            head Aramu  → {aram}    dropped
Egupto, past the source's last verse → {}                     unconfirmed
an uncased source (Hebrew, Hindi)    → no source names        unconfirmed
```

- **Confirmed:** the head's top set and the variant's top set share a name.
- **Dropped:** both sets have names and share none. That is two people, not
  two spellings.
- **Unconfirmed:** no source was given, the source is uncased, or neither
  spelling's verses paired with any source name.

Nothing is excluded for being common: a name in every verse of both sets is
in both top sets, and it confirms. A variant seen in one verse has a top set
of every name in that verse.

A source that inflects the name defeats this. `David's` is another word, so
`Daidi` (2SA 12:18) is dropped.

## The source lane

`SourceNames::of(book)` keeps, per verse, the hashes of the words written in
Title case. It drops words the book itself writes lowercase where the capital
is free (`The`, `And`), using the book's own terminal table. It also keeps
`(hash, free Title, free cased)` for each word it holds, so the query can
apply the 90% rule over the whole source. Over en_ulb it is 0.57 MB, about
1.7 names per verse, against 2.77 MB for the word lane. Galley keeps it only
for a reference registered after `keep_reference_names(true)`
(`galley/src/pantry.md`).
