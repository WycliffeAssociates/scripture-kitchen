# recipe

The Greek and Hebrew texts every translation is cooked from, as two packs read in place:
MACULA's tokens (lemma, morphology, class, role) in verse order, and TIPNR's people and
places on the name tokens. One pack per testament, `org` versification. A full pack
(`nt.full.recipe`, `ot.full.recipe`) is the same pack plus every other MACULA TSV column per
token: surface text, what follows it, glosses, Louw–Nida, SDBH, frames and referents.

## API

```rust
let nt = Recipe::open(&bytes)?;          // checks every bound and code once; copies nothing
nt.meta()      → Meta { testament: New, schema: 3, versification: "org", licences: [..],
                        tokens: 137741, verses: 7939, lemmas: 5441, morphs: 1372, entities: 4248 }

nt.verse(VerseId::parse("LUK 3:36")?)    // None if the pack has no such verse
  → … Token { index: 32216, lemma: 1546, morph: 3, class: "noun", role: "",
              content: true, name: true, gentilic: false, entity: Some(2195),
              macula: MaculaId { word: 8, morpheme: 0, implied: false } } …
nt.find(VerseId::parse("LUK 3:36")?, MaculaId { word: 8, morpheme: 0, implied: false })  → Some(32216)
nt.lemma(1546)  → Lemma { strong: "3575", gloss: "Noah", lemma: "Νῶε", count: 8, group: 1546 }
nt.morph(3)     → Morph { tag: "N-PRI", dims: [("number", "singular"), ("gender", "masculine"), ("case", "genitive")] }
nt.entity(2195) → Entity { ustrong: "H5146", name: "Noah", dstrongs: ["H5146", "G3575"] }

nt.occurrences_of_lemma(1546)  → [MAT 24:37, MAT 24:38, LUK 3:36, …, 2PE 2:5]  verse ids, ascending; scans the lemma column
nt.occurrences_of_group(id)    → every verse of any lemma in the group; scans the lemma column
nt.occurrences_of_entity(2195) → the same eight; scans the names
nt.verse_ids() / nt.token(i) / nt.verse_of(i) / nt.dimensions()

let full = nt.full()?;                   // None on a slim pack; nt.has_full() → bool
full.verse_text(VerseId::parse("JHN 1:1")?)
  → Some("Ἐν ἀρχῇ ἦν ὁ λόγος, καὶ ὁ λόγος ἦν πρὸς τὸν θεόν, καὶ θεὸς ἦν ὁ λόγος.")
let i = nt.find(VerseId::parse("JHN 1:1")?, MaculaId { word: 5, morpheme: 0, implied: false })?;
full.text(i)      → Some("λόγος")        full.after(i)   → Some(",")
full.gloss(i)     → Some("Word")         full.english(i) → Some("word")
full.lemma(i)     → Some("λόγος")        this token's own spelling, beside its lemma id's
full.get(i, Field::Ln)      → Some("33.100")       full.get(i, Field::Domain) → Some("033006")
full.get(i, Field::Type)    → Some("common")       Hebrew: e.g. Some("cardinal number"), from the morph
full.get(i, Field::Frame)   → Some("")             MAT 1:2 ἐγέννησεν: "A0:n40001002001 A1:n40001002004"
full.get(i, Field::Sdbh)    → None                 a column this testament's TSV does not have
full.fields()               → ["text", "after", "normalized", "lemma", …]   pack order
```

The full columns, by testament (`Field::name` is the TSV's column name):

| | NT (MACULA Greek) | OT (MACULA Hebrew) |
|---|---|---|
| words | `text` `after` `normalized` | `text` `after` `transliteration` |
| lexicon | `lemma` `english` `gloss` `mandarin` | `lemma` `english` `gloss` `mandarin` `sensenumber` `greek` `greekstrong` |
| semantics | `type` `domain` `ln` | `lexdomain` `contextualdomain` `coredomain` `sdbh` `extends` (`type` is a morph dimension) |
| syntax | `frame` `subjref` `referent` | `frame` `subjref` `participantref` |

- Every other column is a slim one, or a copy recipe-gen checks row by row and refuses
  when it differs: Hebrew `stronglemma` is `lemma`, and `ref`'s `!n` is the `xml:id` word.
  Strong's needs no column: the lemma table is keyed by the TSV's own `strong` /
  `strongnumberx` string.
- Values are as MACULA writes them, NFC, `""` where it leaves a cell empty: an implied
  article's `text` is `""`. NFC changes Greek `after` in 963 rows (`;` U+037E becomes `;`, and
  the ano teleia U+0387 becomes U+00B7), Greek `text` in 32 and `lemma` in 102, and in
  Hebrew `text` 148,765, `lemma` 127,894, `greek` 111,947, `transliteration` 195.
- `lemma` is per token because 307 Greek and 6,355 Hebrew tokens spell it otherwise than their
  lemma id (`Μαριάμ` under `Μαρία`, unpointed `הלך` under `הָלַךְ`).
- `verse_text` joins text and after, with a space between two MACULA words whose after ends
  in neither whitespace nor a maqaf: MACULA Greek writes `,` where the text has `, `, and 831
  Hebrew words end in `""` (`בִּֽישׁוּעָ֫תֶ֥ךָ` then `אָשִׁ֥ירָה`, PSA 13:6). `after` itself is
  never changed.
- Hebrew `contextualdomain` and `extends` are empty in every row at this pin; they are kept,
  at no bytes a token.

- `VerseId` is PSRC0001's `u32`: `canonical_rank(book) << 16 | chapter << 8 | verse`, with
  `TryFrom<canon::Verse>`, `From<VerseId> for canon::Verse`, `from_u32` and `get`. Only a
  book in mise's table, chapter 1–255 and verse 1–255 make one: MACULA has no chapter or
  verse 0 (a Psalm title is verse 1 in `org`). recipe never maps
  versification at read time; callers map to `org` with canon first.
- Lemma 0 is the NULL an aligner links to. Lemma ids are given in order of first occurrence
  by Strong's number, exactly as the lab's PSRC0001 builder gives them, and token order is
  the same, so an aligner trained on PSRC0001 reads the NT pack unchanged.
- `macula` is the token's MACULA `xml:id` within its verse: the word number, and in
  Hebrew the morpheme (1–5) and whether it is an implied article, the `ה`-suffixed token a
  prefixed preposition carries (`o010010050031ה`, 6,435 in the OT). It stays the same
  across recipe and MACULA versions where `index` does not, so key links on it; `find`
  turns it back into a token. Stored, not derived: Hebrew word numbers skip (1,251 places)
  and an implied article repeats its preposition's number. Greek has no morphemes (0).
- `group` is the lowest lemma id counted as the same word. Greek: every id whose lemma
  string is the same, since Strong's numbers some inflected forms apart (εἰμί has 17 ids:
  ἦν 2258, ὤν 5607, ἐστί 2076…). Hebrew: the id itself, since one pointed lemma can cover
  homonyms with their own numbers (אֵת, object marker and "with"). Key per-word counts on it.
- Lemma and gloss strings are NFC. MACULA spells 51 Greek lemmas with Greek Extended
  accents (U+1F7x), so λέγω and δέ came in two byte forms, and 3,737 Hebrew lemmas with
  their points in non-canonical order.
- `content`: nouns, verbs, adjectives, adverbs and numbers, without negation, affirmation
  or demonstratives. OT: `pos` noun, verb, adjective or adverb (MACULA Hebrew's `class` calls
  לֹא an adverb). NT: `class` noun, verb, adj, adv or num, less Louw–Nida domain 69 (οὐ, μή).
- `name` is MACULA's `type = proper`; `entity` is the TIPNR entity that verse and Strong's
  number resolve to, when exactly one does. `gentilic` is a people or place named by an
  adjective or common noun (Israelite, Nazarene): OT `type = gentilic`, NT Louw–Nida domain
  93 when not proper. A names check reads `name || gentilic`.
- Entity ids are TIPNR record order and are the same in both packs, so Noah in Genesis and
  Noah in Luke are one id.
- `OpenError`: `Magic`, `Schema { found, supported }`, `Length { stated, actual }`,
  `Section { section, problem }`.

## Layout (schema 3)

All integers little-endian. Every section starts at a multiple of 4; the bytes between
sections are zero; the sections tile the file in this order. A full pack's header word at
48 is 3: its section table has 19 rows, its body starts at 216, and fields, values and cells
follow the slim sixteen.

```text
0      header           64 B
64     section table    16 × (offset u32, length u32)
192    strings          UTF-8, every string in the pack, interned
       licences         Str × licences
       tables           u32 × (3 + dims + 1): where each code table starts in `codes`
       codes            Str × …: classes, roles, dimension names, then each dimension's values
       lemmas           (strong Str, gloss Str, lemma Str, count u32, group u16, pad u16) × lemmas
       morphs           (tag Str, u8 code × dims, zero pad to 4) × morphs
       verses           u32 verse id × verses, ascending
       starts           u32 × (verses + 1): first token of each verse, then the token count
       lemma column     u16 × tokens
       morph column     u16 × tokens
       class/role       u8 × tokens: class code in bits 0–3, role code in bits 4–7
       flags            u8 × tokens: bit 0 content, bit 1 name, bit 2 gentilic; the rest zero
       MACULA column    u16 × tokens: word << 4 | morpheme << 1 | implied
       names            (token u32, entity u16, pad u16) × names, ascending by token
       entities         (uStrong Str, name Str, first dStrong u32, dStrong count u32) × entities
       dstrongs         Str × …
full:  fields           (name Str, first value u32, values u32, width u32, cells offset u32) × columns
       values           Str × …: each column's values, `""` first then strictly ascending
       cells            per column, 4-aligned: a value index × tokens, `width` bytes (0, 1, 2, 4)
```

In a full pack the slim sections hold what they hold in the slim pack, and the strings
section is the slim one with the full values appended, so every slim read is the same.
A width-0 column is all `""`.

A `Str` is `(offset u32, length u32)` into `strings`.

### Header

| offset | size | field |
|---:|---:|---|
| 0 | 8 | magic `RECIPE\0\0` |
| 8 | 2 | schema (u16) = 3 |
| 10 | 1 | testament: 0 Old, 1 New |
| 11 | 1 | morph dimensions |
| 12 | 4 | versification, NUL-padded ASCII: `org` |
| 16 | 4 | tokens |
| 20 | 4 | verses |
| 24 | 4 | lemmas, NULL included |
| 28 | 4 | morphs |
| 32 | 4 | entities |
| 36 | 4 | names |
| 40 | 4 | licences |
| 44 | 4 | file bytes |
| 48 | 4 | full sections: 0, or 3 in a full pack |
| 52 | 12 | reserved, zero |

### Codes

Each table is sorted, so `""` (no value) is code 0 wherever a column can be empty.

| table | NT (MACULA Greek) | OT (MACULA Hebrew) |
|---|---|---|
| class (≤ 16) | 11 values | 14 values |
| role (≤ 16) | 10, `""` included | `""` only (no role column) |
| dimensions | person number gender case tense voice mood degree | lang stem pos person gender number state type |

A morph id is a distinct (tag, dimension values) pair in order of first occurrence; the TSV
columns are the truth and the tag is kept beside them.

### Opening

`Recipe::open` refuses a pack whose magic or schema differ (naming both schemas), whose
length is not the header's, whose reserved bytes, flag bits or morph padding are not zero,
whose sections do not tile the file, that has no NULL lemma, a lemma whose group is not a
lower or equal id heading its own group, or a lemma pad that is not zero, a MACULA id with no word (or a Greek one with a morpheme, a Hebrew one without), whose class, role or dimension
value table is not strictly ascending, whose verse ids are not ascending or name no verse,
or whose counts, strings (bounds and UTF-8), codes, lemma and morph ids, starts or names are
inconsistent. In a full pack it also refuses a column that is named twice, has a width
its value count does not fit, is out of order in the cells, has values that are not `""` then
strictly ascending, or a cell past its values. Every offset sum and length product is
checked, so a crafted pack is an `OpenError`, never a panic or an out-of-bounds read. A
reader from before full packs refuses one: its reserved bytes are not zero.

## Numbers

`recipe-gen packs target/recipe-src target/recipe` (release, 4.9 s with the read-back):

| pack | bytes | gzip -9 | tokens | verses | lemmas | morphs | entities | name tokens | with an entity | gentilic tokens |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nt.recipe | 1,738,988 | 631,831 | 137,741 | 7,939 | 5,441 | 1,372 | 4,248 | 4,626 | 4,584 | 304 |
| ot.recipe | 4,904,536 | 1,627,852 | 475,911 | 23,213 | 9,371 | 892 | 4,248 | 33,966 | 26,581 | 1,785 |

The token columns are 8 bytes a token, 75–80 % of each slim pack. Of the OT's 7,378 name
tokens without an entity, 6,825 are the divine name (H3068, H3069), which TIPNR does not list.

| full pack | bytes | gzip -9 | columns | cells | value records | strings |
|---|---:|---:|---:|---:|---:|---:|
| nt.full.recipe | 7,435,930 | 2,938,938 | 13 | 3,305,810 (24 B a token) | 999,760 | 1,586,678 |
| ot.full.recipe | 28,286,450 | 9,877,767 | 18 | 15,229,178 (32 B a token) | 2,830,552 | 5,560,836 |

Cells take 2 bytes a token for most columns, 1 for `after`, `type` and `sensenumber`, and 4
for Hebrew `text` (88,981 values). Mostly-empty columns (Hebrew `frame` is 85 % `""`) still
cost their width on every token; see the sparse-columns follow-up.

In the NT, 103 lemma ids fall into 58 groups of two or more: εἰμί's 16 ids, ἐγώ's 10, σύ's 8,
λέγω with εἶπον and ἐρῶ. Grouping by string also joins two true homonyms, ῥέω "speak" and
"flow" (one verse), and Ἀμώς, which is both Amon and Amos. For names, the entity still tells
such people apart.

## Building

```sh
recipe/gen/fetch.sh                                  # downloads data/sources.toml's inputs, checks sha256
cargo run --release -p recipe-gen -- packs target/recipe-src target/recipe
cargo run -p recipe-gen                              # rebuilds fixtures/{nt,ot}{,.full}.recipe
```

Every build reads each full pack back: every cell against the TSV's NFC (NT 1,790,633 cells,
OT 8,566,398), and every token, lemma, morph, entity and verse against the slim pack's.

Tests never fetch. They read `fixtures/`: MACULA excerpts (MAT 1:1–6, LUK 3:36; GEN 5:28–32,
GEN 32:1, NUM 26:33, 1CH 1:4, PSA 13:6) and `tipnr.txt`, synthetic records in TIPNR's format written
for the tests, never STEPBible text. A test fails when the committed fixture packs, slim and
full, differ from a fresh build.

How recipe-gen builds a pack:

- Rows whose `ref` is no verse are skipped; a field past a short row's end is `""`.
- Lemma ids, glosses and token order follow PSRC0001: verses keep their row order within and
  are sorted by id (MACULA is already in order), then lemma ids go by first occurrence in
  that token order. The gloss is the most common `english`, ties to the lexicographically
  smallest.
- Names: a token is matched by (verse, Strong's number without its letter, ordinal in the
  verse) against TIPNR's references mapped from English versification to `org` through
  canon. The letter goes because MACULA and STEPBible split homographs differently (MACULA's
  Laban is `3837`, TIPNR's `H3837a`). A reference with a letter (`Gen.5.32b`) names one
  occurrence; without, any. A letter survives only a verse that maps one-to-one; across a
  merged or split verse the reference names any occurrence. A token's candidates are the
  lettered claims for its occurrence and every unlettered claim for its verse and number;
  more than one entity among them means none (OT: 7 tokens).

## Sources and licences

Pinned in `data/sources.toml` (repo, commit, path, sha256). Each pack carries its sources'
licence lines in its `licences` section.

- MACULA Greek (SBLGNT) and MACULA Hebrew (WLC): © Biblica, Inc., CC BY 4.0. "Contains data
  from MACULA Greek and MACULA Hebrew, © Biblica, Inc., CC BY 4.0."
- TIPNR, Translators Individualised Proper Names with all References: Tyndale House,
  Cambridge, STEPBible.org, CC BY 4.0. The packs carry entity ids, uStrong, dStrongs and
  the English unified name only, never TIPNR's text, and the licence line says so. TIPNR
  itself is never committed or shipped.

See `NOTICE`.

## The name

"recipe" is the original recipe every translation is cooked from. Not "source" (every
crate has sources) and not "macula" (one of its inputs, not the thing). Will's call.

## Next

Follow-ups (galley door, syntax trees, sparse columns, npm packages, wasm, disputed flag) are in
`planning/items/2026-12-08-recipe-next-slices.mdx`.
