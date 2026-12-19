# canon

What a book is, before any text of it exists: its code, its two numbers, its
names in English and the gateway languages, and how each numbering tradition
counts its chapters and verses.

```rust
canon::book(MAT)                  // Book { usfm_number: "41", canonical_index: Some(40), .. }
canon::parse_book("1samuel")      // Some(1SA): a code in any case, an English name or alias
canon::books(Canon::Protestant66) // GEN .. REV, in canonical order
canon::usfm_file_name(MAT)        // "41-MAT.usfm"
canon::osis(ESG)                  // Some("EsthGr"); osis(FRT) is None
canon::book_from_osis("1Sam")     // Some(1SA), case-sensitively
canon::name(MAT, &["fr"], Form::Long)   // Some(Named { text: "Matthieu", locale: "fr", .. })
canon::parse_book_in("Éxodo", &["es"])  // Some(EXO): es is es-419; accents fold

canon::scheme("eng")?.chapters(MAL)       // Some(4); org has 3
canon::scheme("org")?.last_verse(PSA, 3)  // Some(9); org numbers the title
canon::scheme("ulb")?.last_verse(ACT, 19) // Some(40); eng has 41
canon::scheme("ulb")?.chapters(TOB)       // None: ulb is the 66
```

```ts
import { book, books, parseBook, usfmFileName } from "@wycliffeassociates/scripture-kitchen/canon";
import { chapters, lastVerse, verseCounts } from "@wycliffeassociates/scripture-kitchen/canon";

lastVerse("ulb", "ACT", 19); // 40

// One module per locale, so a bundle carries only what it imports.
import fr from "@wycliffeassociates/scripture-kitchen/names/fr";
name("MAT", "long", [fr]);   // { text: "Matthieu", locale: "fr", form: "long" }
parseBook("matthieu", [fr]); // "MAT"

// Which names module a UI's locale means: the same tag, else the same
// language (scripts must agree), else undefined.
localeFor("es-MX");          // "es-419", then import(`…/names/es-419`)
```

The source is `ts/`; the package ships `js/`, compiled from it with
declarations (`npm run --prefix tools/typecheck canon`), so plain Node can
import it from `node_modules`. CI rebuilds `js/` and refuses a stale one.

## Two numbers, never one

`canonical_index` is a book's place among the 66 (Matthew is 40).
`usfm_number` is the spec's file number (Matthew is 41; 40 is unused between
the testaments). The org's ~35 hand-kept book tables disagree on which one "the
number" is. Here both are named, and neither is "the" number.

## Where things are

| file | what | who writes it |
|---|---|---|
| `data/books.tsv` | one row per USFM book identifier, in spec order | by hand |
| `data/schemes/*.json` | one file per versification scheme (see its README) | vendored, and `ulb` measured |
| `src/tables.rs`, `src/scheme_tables.rs` | the Rust tables | `cargo run -p canon-gen` |
| `ts/tables.ts`, `ts/scheme-tables.ts` | the same tables for TypeScript | the same run |
| `src/books.rs`, `src/scheme.rs` | the Rust lookups | by hand |
| `ts/canon.ts`, `ts/versification.ts` | the TypeScript lookups | by hand |
| `src/map.rs` | `map`, `pairs`, `to_org`, `from_org`, `moves` (Rust only) | by hand |
| `src/shelf.rs` | `Shelf`: several texts, each under its own scheme (Rust only) | by hand |
| `fixtures/books.json`, `fixtures/schemes.json` | the cases both lookups must pass | by hand |
| `fixtures/map.json` | mapping cases (`tests/map.rs`) | from a prototype, then reviewed |
| `data/sniff/rules.json` | the TVTMS sniffing rules (see its README) | vendored |
| `src/sniff.rs`, `src/sniff_tables.rs` | `Inventory`, `sniff`; the generated rules | by hand; `canon-gen` |
| `data/names/<locale>.tsv` | a gateway language's book names, reviewed | `harvest-names`, then a person |
| `data/names/{hbo,grc}.tsv` | Hebrew and Greek titles of the OT and NT books; sources in each header | by hand |
| `data/names/GATEWAYS.tsv` | the gateway languages and the repos harvested | `gen/fetch-gateways.sh` |
| `src/names.rs`, `src/name_tables.rs` | `name`, `parse_book_in`; the generated names | by hand; `canon-gen` |
| `ts/names/<locale>.ts` | one module per locale | `canon-gen` |
| `src/fold_tables.rs` | what `fold` makes of each character (NFKD less accents) | `canon-gen` |
| `fixtures/names.json` | names and localized parsing, both languages | by hand |

The generator is `gen/`, a separate unpublished crate (`canon-gen`): it reads
the scheme JSON with serde_json, and canon's only dependency is `mise`. Its
test fails when a table is stale. `tests/fixtures.rs` (Rust) and
`ts/canon.test.mjs` (`npm test` here) run the same fixtures. A behaviour
change starts as a fixture change.

## Why TypeScript is plain TypeScript

The book table is data, and its lookups are a few lines. Shipping them as wasm
would make every book picker wait on `init()` and hold a handle. So the data
is generated as TypeScript from the same rows as the Rust, the lookups are
written once per language, and the shared fixtures keep them in agreement.
Mapping and sniffing are a different case: they have one implementation,
reached from JS through galley's wasm.

No serde and no runtime parsing. canon depends on `mise` and nothing else, so
onion can use it without gaining a dependency.

## Names and aliases

`parse_book` matches exactly, never by prefix: "phile" choosing Philemon is a
navigation box's policy, not the table's. A code wins over a name, so "Jon" is
Jonah, even in Tok Pisin, whose John is "Jon" (Sefer decides it the same way).
Every name and alias must fold to something no other book uses, and
`gen-canon` refuses a table where two do; in a locale's file, the same holds
within that locale.

The aliases include the SBL Handbook's abbreviations (Exod, 1 Kgs, Phil, Phlm)
and the usual shorter ones (Mt, Jn, Dt, 1 Pt). Left out:

| form | why |
|---|---|
| Pss | the code of the Psalms of Solomon, so it can't be SBL's Psalms |
| Jon, Jud | codes: Jonah, never John; Jude, never Judges or Judith |
| Jo | John, Job or Joel, and pt-br's Job |
| Ez | Ezra or Ezekiel |
| Ph | Philippians or Philemon |
| Is, Am | Isaiah and Amos, but English words first |

`fold` is Sefer's: NFKD, the combining accents dropped, lowercased, spaces
collapsed. canon has no Unicode library, so `canon-gen` writes each changed
character's answer into `src/fold_tables.rs` (Hangul is arithmetic).

## Names in the gateway languages

`canon::language_name(tag)` gives the English gateway name from
`GATEWAYS.tsv` using the same fallback as `locale_for`. For example,
`ar-EG` gives `Some("Arabic, Standard")` and unknown tags give `None`.

`name(code, locales, form)` tries each locale, then English: en_ulb's own
`\toc` names, then the book table's English. Within a locale `Short` falls
back to `Long`, and `Named` says which locale and form answered, so a UI can
mark a name it didn't find in the language it asked for. A project's own book
names come before any of this; canon is what stands behind them. Rust takes
locale tags (`"es"` finds `es-419`); TypeScript takes the imported tables.

The names are each translation's own. To refresh them:

```sh
canon/gen/fetch-gateways.sh                     # GATEWAYS.tsv from the BIEL API; clone the sources
cargo run -p canon-gen --bin harvest-names      # \toc1-3 into data/names/<locale>.tsv
cargo run -p canon-gen                          # the tables (twice if the fold table changed)
```

A language's source is one org text (the first of ulb, reg, avd, udb, blv,
nav), or its per-book Writer repos where it has no org text. A cell where
sources disagree holds every value, ` | `-separated, and `gen-canon` refuses
it until someone picks. A reviewed file is never overwritten: a re-harvest
goes beside it as `<locale>.tsv.harvested`. Each file's header lists what its
review changed. fa, pmy and zh have no Primary text yet, so they fall back to
English.

`hbo` and `grc` name the books of the original languages: the Hebrew OT
titles (בראשית, unpointed) and the SBLGNT's NT titles (ΚΑΤΑ ΜΑΘΘΑΙΟΝ). They are
typed in, not harvested, and hold long names only. `fold` drops Greek accents
and breathings but not Hebrew points, so a pointed title doesn't parse.

## Sources

The rows follow the USFM 3.1 Book Identifiers table
(`ubsicap/usfm` `docs/identification/books.rst`), in its row order, which is
also `mise::books::BOOK_CODES`'s order (a test holds them equal). English names
for the 66 follow Sefer's `packages/text/src/location/canon.ts`.

The versification schemes other than `ulb` are the Copenhagen Alliance files
(CC BY-SA 4.0); `NOTICE` carries their attribution, and
`data/schemes/README.md` says where each came from and how `ulb` was measured.
The sniffing rules (TVTMS-derived) and the gateway-language book names (from
the org's CC BY-SA texts) are attributed there too.

## OSIS ids

The 66 and most of the deuterocanon use the OSIS 2.1.1 manual's ids (its
Appendix C). The manual has none for Greek Esther, Greek Daniel, Psalm 151,
the Odes, the Psalms of Solomon or the additional books, so those are
CrossWire's, as SWORD modules spell them. `AddEsth`, `SgThree` and `Ps151` are
read but never written. `AddDan` names no book: USFM has the additions as S3Y,
SUS and BEL. PS3 (Psalms 152-155) has no id of its own.

`Esth` and `Dan` are EST and DAN. A Septuagint module also writes `Esth` and
`Dan`, for the Greek books; its reader decides that, not this table.

## Schemes

A scheme answers "which verses should this book have": `chapters`,
`last_verse`, `verse_counts` and `excluded`. What a text actually has is its
own TOC, in onion; comparing the two is coverage, below.

- `org` is the pivot every mapping goes through: BHS for the OT, UBS/NA for the NT.
- `eng`, `lxx`, `vul`, `rsc`, `rso`: English, Septuagint, Vulgate, and the
  Protestant and Orthodox Russian Synodal numberings.
- `ulb` is `eng` except in two chapters, where en_ulb numbers like `org`:
  Acts 19 ends at 40 and 2 Corinthians 13 at 13, each with a footnote
  about the other numbering.
- `lxx` has no NEH, DAN or EST, and `vul` no EST: Nehemiah is the back half
  of the Septuagint's EZR (2 Esdras), and Daniel and Esther are the Greek
  DAG and ESG.
- No built-in scheme excludes a verse. `MAT 17:21` and its kind are numbered
  everywhere and left to the text to footnote.

Scheme names are exact (`"org"`, not `"ORG"`).

## Mapping

`map(from, to, verse)` says where a verse numbered by one scheme is under
another, and `to_org`/`from_org` are the same with `org` on one side:

```rust
map(eng, org, GEN 31:55)  // Moved(GEN 32:1)
map(eng, org, PSA 3:0)    // Moved(PSA 3:1): eng's title slot is org's verse 1
map(org, lxx, NEH 1:1)    // Moved(EZR 11:1): the Septuagint's 2 Esdras
map(eng, org, PSA 13:5)   // Merged(PSA 13:6): eng 13:5 and 13:6 are both org 13:6
map(org, eng, PSA 13:6)   // Split([PSA 13:5, PSA 13:6])
map(eng, org, ACT 19:41)  // Merged(ACT 19:40): NA's 19:40 holds eng's 19:40-41
map(eng, org, GEN 51:1)   // Absent: eng has no Genesis 51
map(eng, vul, MAT 1:1)    // Same
```

Every mapping goes through `org`: a scheme's `mappedVerses` rows say where
its verses sit there, and a verse no row mentions keeps its number (the
format's rule, as Paratext applies it). So `eng`'s NEH 7:68, which the
Hebrew lacks, lands on `org`'s 7:68 beside `eng`'s 7:69, and comes back
`Merged`. The data says so; canon doesn't second-guess it.

- **Verse 0** is the slot before verse 1, where a Psalm's title sits in a
  scheme that doesn't number titles. It exists in every chapter.
- **Parts** come back on a target where the file names one (`ESG 4:17c`).
  The verse you ask about is always whole.
- **`moves()`** lists only the verses that differ from `org`, for pairing to
  rewrite just those keys.
- **`pairs(from, to, book)`** walks a whole book in step across two schemes,
  like zipping two lists. Each unit is the smallest set of verses on each side
  that map only to each other: `[PSA 3:0] ↔ [PSA 3:1]` (a title),
  `[PSA 13:5, PSA 13:6] ↔ [PSA 13:6]` (a merge), `[NUM 25:19] ↔ []` (org to eng). Word
  alignment and parallel views iterate these. Every verse on both sides lands
  in exactly one unit; a test checks that for every pair of schemes and every
  book.
- **No guessing.** A verse with no counterpart is `Absent`, never "nearest".

## A shelf of texts

Each text names its own scheme: a SWORD module's `.conf` has `Versification=`,
a Paratext project has a versification setting, and a person can choose
another, built in or reviewed (`SchemeBuilder`). `Shelf` puts such texts side
by side:

```rust
let shelf = Shelf::new([("mine", eng), ("ohb", org), ("lxx", lxx)])?;

shelf.at("mine", GEN 31:55)  // ohb [GEN 32:1]    lxx [GEN 32:1]
shelf.at("lxx", EXO 36:30)   // mine [EXO 39:23]  ohb [EXO 39:23]: the robe's collar
shelf.at("lxx", 1KI 20:5)    // mine [1KI 21:5]   ohb [1KI 21:5]: the LXX swaps 20 and 21
shelf.at("ohb", NUM 25:19)   // mine []           lxx [NUM 26:1]: eng has no such verse
shelf.at("nope", GEN 1:1)    // None: no such text
```

`verses(book)` is what a reader can step through, one row per passage:

```text
shelf.verses(GEN)   mine         ohb          lxx
                    GEN 31:54    GEN 31:54    GEN 31:54
                    GEN 31:55    GEN 32:1     GEN 32:1
                    GEN 32:1     GEN 32:2     GEN 32:2

with mine and ohb only:
shelf.verses(NUM)   NUM 25:18    NUM 25:18
                    -            NUM 25:19
                    NUM 26:1     NUM 26:1
```

Rows follow the first text's order, so put the text being read first. A row
only other texts have follows the verse before it in its own text. Both calls
return `Passage`s: each text's name with its verses, empty where it has none.

A shelf holds schemes and no texts, so "has" means the scheme numbers the
verse. Two texts with one name, or two different schemes with one name, are
refused.

## Sniffing

`sniff(&inventory)` says which built-in scheme a text follows, when it never
said. An `Inventory` is plain facts: which verses, parts and bridges a text
has per chapter, and each verse's length in characters. canon doesn't parse
USFM, so galley builds one from onion (`galley::versification::sniff`) and
anything else can too.

```text
en_ulb   ulb  Decided   251 votes: ulb 251-0, eng 250-1, org 146-105
BSB      eng  Decided   247 votes: eng 245-2. Dissent: 3Jn.14:15, Rev.12:17-13.1a
bdf_reg  eng  Leaning   7 votes (a New Testament alone)
```

The rules are TVTMS's, via nida (`data/sniff/README.md`). Each votes once.
A scheme agrees when it fits a column the text passes, and disagrees when it
fits only others. The ranking is fewest disagreements, then most agreements.
`Decided` needs 20 votes and the winner wrong on at most one in ten.
`Undetermined` (no votes, or a tie) means use the project's default. A rule
abstains where a missing or misplaced verse would fool it, so a draft with
gaps still sniffs as what it means to follow. A text that follows no
tradition at a passage reports that passage as dissent or unmatched. It
never becomes a new scheme.

For a complete Malachi, alone or with other books, the chapter break supplies one vote even
when the verse lengths tie. Three chapters ending at 3:24 support the
org pattern, four ending at 4:6 the eng pattern. Several schemes share
each pattern. `sniff.tied` lists the joint leaders when at least one rule votes
and two or more schemes share the top score. A complete eng Genesis ties
eng, rsc, rso and ulb. With no votes, `best()` is `None` and `tied` is empty.

## Coverage

A text against its scheme is onion's job, given the counts:
`onion::lint::lint_against_counts(toc, |chapter| scheme.last_verse(book, chapter))`
gives `chapter-ends-early` (the last verse is missing, which no gap lint can
see) and `verse-beyond-scheme`. `galley::versification::lint_against(book,
scheme)` does the wiring. onion never depends on canon.

`map` is Rust only for now. It reaches TypeScript through galley's wasm
(plan step 7), so it has one implementation. `fixtures/map.json`'s answers
came from a separate prototype of the same rules, and a test sends every
verse of every scheme through `org` and checks it comes back.
