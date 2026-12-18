# tiffin

One read API over scripture resources, stored in the app's SQLite library.
A resource holds parts: Bible books, notes, articles. SQL finds, tiffin +
onion shape.

```text
install   a Burrito folder or zip, or a folder of USFM  → rows in library.sqlite
          a notes resource, through tiffin-prep         → notes books, items, articles
SQL       which book, which bytes                      → toc or item rows, substr of the book's BLOB
onion     what those bytes look like                   → usfm, text, blocks, html, usj; a note's markdown
```

## The library

Nephos owns `library.sqlite`: it picks the path, opens the connection and hands it to tiffin. What tiffin owns is the *format*: it creates the tables, it's the only code that writes them, and it defines the `v1_` views. Same as git's on-disk format belongs to git's code while the `.git` folder belongs to your project.

```rust
let library = Library::open(rusqlite::Connection::open(path)?)?;   // creates the tables if new
library.install_zip("en_asv", &zip_bytes, listed_sha256)?;          // checks the sha256, then adds or replaces
library.install("en_asv", &Container::read(folder)?, sha256)?;      // a folder: the sha is recorded as given
library.install_book("en_asv", "41-MATeng-asv.usfm", bytes)?;      // one book
library.remove("en_asv")?;
```

```text
install("en_bsb", examples.bsb/, sha)   → 66 books, 7 files     21ECCBSB.usfm has no \id: its name says ECC
install("en_bsb", examples.bsb/, sha)   → the same rows again   one transaction: all of it or none
install("en_bsb", only MAT, sha)        → MRK's rows are gone   a book the resource no longer has is deleted
install_zip("en_asv", bytes, wrong)     → Err(Sha256 { expected, found })   nothing is read or written
```

A book is its `\id`'s; a file with none is the book its manifest lists it as,
else the one its Paratext name says (`21ECCBSB.usfm`, `41-MAT.usfm`). The
title, language, direction and copyright come from the manifest (bento), else a
Paratext `Settings.xml`, which also gives the versification (`eng`, `org`, …).
Root files up to 1 MiB that aren't books (LICENSE, README, `metadata.json`) are
kept as named blobs.

What's stored, per resource:

```text
resources   id, title, language, direction, versification, copyright, sha256, schema
books       resource, book, path inside the container, usfm BLOB (the original file, byte for byte)
toc         resource, book, kind (intro | chapter | title | verse), chapter, verse, verse_end,
            opening, span_start, span_end, para_start, para_end, text
files       resource, path, bytes
verse_text  FTS5 over toc.text
```

`toc` is onion's `Toc::places`, one row per place: offsets are the original
file's, so a span needs no source map. `opening..span_end` is the tile (its
heading and paragraph markers included), `span_start` its own `\v`, and
`para_start..para_end` the paragraph marker open there, as
`Resolution::Found`'s `para`. `text` is the verse through onion's
`Filter::verse_text()`: no notes, no headings, no verse numbers. The BLOB is
why `usfm` isn't TEXT: SQLite's `substr` counts characters in TEXT and bytes in
a BLOB. Nothing rendered is stored.

## The views

Readers query the `v1_` views; the tables are tiffin's to change. The views are
in `schema.sql`, which the code runs, with the schema version in `tiffin`.

```text
v1_resources     id, parts, title, language, direction, versification, copyright, sha256
v1_verses        resource, book, chapter, verse, verse_end, usfm, text
v1_files         resource, path, bytes
v1_notes         resource, book, scope, chapter, verse, to_chapter, to_verse, id, quote, occurrence,
                 support, heading, fields, usfm, text, rank
v1_contents      resource, book, sort, scope, chapter, verse, notes
v1_articles      resource, key, title, fields, usfm, text, rank
v1_article_refs  resource, article, kind, book, chapter, verse, to_chapter, to_verse
```

`parts` is what the resource has rows in, in this order: `bible`, `notes`,
`articles` (`bible`, `notes articles`). Nothing stores it, so it can't drift.

```sql
SELECT book, chapter, verse, text FROM v1_verses
WHERE resource = 'en_bsb' AND text MATCH 'Melchizedek';
```

```text
GEN  14  18   Then Melchizedek king of Salem brought out bread and wine—since he was priest of God Most High—
GEN  14  20   and blessed be God Most High, who has delivered your enemies into your hand.” Then Abram gave …
PSA  110 4    The LORD has sworn and will not change His mind: “You are a priest forever in the order of Melchizedek.”
```

`text MATCH` reaches the FTS5 index through the view. `usfm` is the verse
from its `\v` to the next verse's tile, cut from the book's BLOB.

## Bibles: a passage, by example

A Gospel harmony asks for the temptation in three books of one Bible:

```rust
let asv = library.bible("en_asv")?;
let harmony = asv.passage_str("MAT 4:1-11; MRK 1:12-13; LUK 4:1-13")?;

for piece in &harmony.pieces {                 // one per reference, in order
    match &piece.found {
        Found::Whole => {}
        Found::Partial { missing } => {}       // e.g. versification differs
        Found::NoBook { book } => continue,    // the app words "This Bible has no Mark"
        Found::NoChapter { chapter } => continue,
    }
    piece.span();          // Span { path: "41MATBSB.usfm", bytes, sha256 }: splice it yourself
    piece.usfm();          // standalone: an open \q1 is reopened at the start
    piece.text(&Filter::verse_text());
    piece.blocks(&Show { headings: false, notes: false, ..Show::default() });
    piece.html(&Show::default());
    piece.usj();
}
```

```text
"MAT 4:1-11; LUK 4:1-13"     → 2 pieces, Whole, Whole
"MAT 4:20-30"                → Partial { missing: [MAT 4:26-30] }
"MAT 28:20-29:2"             → Partial { missing: [MAT 29] }
"MAT 4:1-11; MRK 99:1"       → 2 pieces, Whole, NoChapter { 99 }
"MAT 4:1-11; TOB 1:1"        → 2 pieces, Whole, NoBook { TOB }
"Mt 4"                       → Err: parse is the machine spelling; send it through cite first
```

`passage(&[Reference])` takes `reference::parse`'s output; `passage_str` parses
for you. `Found` holds only data, so each app supplies its own words in its own
language. A piece with nothing found has no span, and every rung of it is empty.

### The ladder

Each rung is built from the one below. Pick the highest one that does the job.

```text
span     the source bytes, unfiltered      editing (you write the file; tiffin never does)
usfm     the span made standalone          export, paste, agents
blocks   typed, render-ready, serde        readers, popovers, non-HTML renderers
html     a fragment                        the web's happy path
text     through mask                      search, checks, plain display
usj      the standard tree for the span    anyone who wants the standard
```

`usfm` is the span with what it needs to stand alone in front: the book's `\id`,
the chapter's `\c`, and the paragraph marker open at its start. Every other
rung is onion over that fragment, read from SQLite; the book is never lexed to
answer a passage.

```text
PSA 80:2   \q2 shine forth\n\v 2 before Ephraim…     → \id PSA\n\c 80\n\q2\n\v 2 before Ephraim…
           blocks                                    → q2+: ⟨80:2⟩before Ephraim…   continued, as in the book
```

`html` takes `Show` too: what it hides is cut from the fragment before onion's
html, which has no options.

### Where a piece starts and ends

This is onion's resolve rule, not tiffin's (`onion/src/resolve.md`). A piece
widens back only over openers directly before its first `\v`, never to the
start of a paragraph:

```text
\v 3 c\n\s1 Head\n\p\n\v 4 d     4:4 starts at \s1; 4:3 ends before it
\p \v 1 a \v 2 b                 1:2 starts at \v 2; para = \p (reopened by usfm, continued in blocks)
\c 3\n\d A psalm\n\q1 \v 1       3:1 starts at \q1; the title is verse 0's
```

A chapter written as one paragraph never pulls earlier verses in. A verse cut
out this way renders alone as it does inside its book, alignment groups
included (`onion/tests/verse_slices.rs`): a `\zaln-s` that opened in an earlier
verse leaves the words of this one ungrouped either way. No aligned book in the
test or stress tiers has one.

## The CLI

```text
tiffin install <library> <path> --id <id> [--sha <hex>]
tiffin passage <library> <id> "<refs>" --usfm|--text|--html|--blocks|--usj [--no-verses] [--no-notes] [--no-headings]
tiffin notes <library> <id> ["<refs>"] [--contents] [--search <query>] [--markdown|--html|--text|--usfm]
tiffin article <library> <id> [<key>] [--at "<refs>"] [--markdown|--html|--text|--usfm]
tiffin sql <library> "<select ...>"
tiffin-prep <library> <path> --id <id> [--sha <hex>] [--findings]      a notes resource: convert, check, install
```

```text
tiffin install lib.sqlite eng-asv_usfm.zip --id en_asv          → en_asv: 66 books, … files, sha256 …
tiffin passage lib.sqlite en_asv "MAT 4:1-11; LUK 4:1-13" --html
tiffin sql lib.sqlite "SELECT book, chapter, verse FROM v1_verses WHERE text MATCH 'Melchizedek'"
```

`--sha` is checked: the install stops if the zip's or folder's sha256 differs.
Without it, a zip's is its file's and a folder's is over its sorted files
(`Container::sha256`). `sql` runs only a statement that reads. The binary is behind the `cli`
feature; the library is behind `sqlite` (rusqlite, bundled, FTS5), off by
default so a wasm build never links it. tiffin's own tests turn both on.

## What lives where

```text
onion     resolve's places and para, blocks, html, usj, mask
bento     the container's manifest: title, language, rights, which file is which book
reference parse: the references you pass in
tiffin    install, the library format, passage, pieces, Found; the notes format, notes, articles
tiffin-prep  notes sources → tiffin's notes format (uW TSV, markdown folders, Tyndale XML)
app       the library's path and connection, which resources to offer
```

tiffin has no network. The app downloads; tiffin checks the bytes against the
sha its listing gave, then installs.

## Notes and articles

A notes resource (translation notes, questions, study notes) is converted by
`tiffin-prep` (`prep/README.md`) into one USFM book per Bible book in tiffin's
`\z` vocabulary, plus articles, and installed beside or instead of a Bible.
Five things an app does with it, each in Rust, SQL and the CLI. The examples
are the full WA tN (`en_tn`) and Tyndale Open Study Notes (`tyndale`).

### Install

```rust
let prepared = tiffin_prep::prepare(&Container::read(folder)?)?;     // findings: what didn't carry
library.install_notes("tyndale", &prepared.notes, sha256)?;          // check, then one transaction
```

```text
tiffin-prep lib.sqlite "Tyndale Open Study Notes" --id tyndale
  → tyndale: 66 books, 16989 items, 423 articles, sha256 3467…; findings: bad-bref 21, …
install_notes(parts with an unpaired \zitem-s)  → Err(Notes([Problem { at: "GEN", what: "unpaired \zitem-s at byte 812" }]))
install_notes("tyndale", …) again               → the notes and articles replaced; a Bible under the id untouched
```

Before writing, `notes::problems` runs `notes::check` and `notes::lint` over
every book and article body, checks that `fields` lines up with the items, and
that every `href="article:Key"` names an article of the same parts. One
problem refuses the install and nothing is written.

### List what a resource contains

```rust
library.notes("en_tn")?.contents()?
```

```text
→ [Entry { book: GEN, scope: BookIntro, chapter: 0, verse: 0, notes: 1 },
   Entry { book: GEN, scope: ChapterIntro, chapter: 1, verse: 0, notes: 1 },
   Entry { book: GEN, scope: Verse, chapter: 1, verse: 1, notes: 4 }, …]      a title is Verse at verse 0
```

```sql
SELECT book, scope, chapter, verse, notes FROM v1_contents
WHERE resource = 'en_tn' ORDER BY sort, chapter, scope <> 'intro', scope <> 'chapter', verse;
```

```text
GEN  intro    0  0  1        Genesis → Introduction
GEN  chapter  1  0  1                  Chapter 1 notes
GEN  verse    1  1  4                  1:1 (4 notes)
GEN  verse    1  2  3                  1:2 (3 notes)
```

`tiffin notes lib.sqlite en_tn --contents` prints `GEN intro 1`, `GEN 1 intro 1`,
`GEN 1:1 4` …; `tiffin sql lib.sqlite "SELECT * FROM v1_resources"` says which
parts each resource has.

### Notes for the verse I'm on

```rust
for note in library.notes("tyndale")?.at_str("GEN 1:5")? {
    note.heading; note.id; note.quote; note.fields;    // typed fields
    note.markdown(); note.html(); note.text();         // the body
}
```

```text
"GEN 1:5"   → GEN 1:1-2:3 "These verses introduce the Pentateuch …"      every range touching 1:5
              GEN 1:3-13  "In the first three days, God formed …"
              GEN 1:5     "*God called* (or *named*): To name something …"
"GEN 1"     → chapter 1's intro, its title's notes, then every note in it
"GEN 0"     → the book intro
"PSA 7:0"   → Psalm 7's title notes (and any range across it)
```

```sql
SELECT chapter, verse, to_chapter, to_verse, heading, usfm FROM v1_notes
WHERE resource = 'tyndale' AND book = 'GEN' AND scope IN ('title', 'verse')
  AND (chapter, verse) <= (1, 5) AND (to_chapter, to_verse) >= (1, 5);
```

```text
tiffin notes lib.sqlite tyndale "GEN 1:5" --markdown      ## GEN 1:1-2:3  {"typename":"StudyNote"}
                                                          These verses introduce the Pentateuch …
```

A note has no bridge: it sits at its start verse and `to_chapter, to_verse` is
where it ends (its start when it has no range), so one row-value comparison
finds every note across a verse. `usfm` is the body cut from the book's BLOB,
the `\zh` heading line excluded; `heading` holds it.

### Open an article

```rust
let article = library.notes("tyndale")?.article("AdamAndEve")?;   // Option<Article>
article.title; article.refs; article.further; article.markdown();
```

```text
"AdamAndEve" → Article { title: "Adam and Eve", refs: [GEN 2:7-4:2],
                         further: [GEN 1:26-31, GEN 2:4-3:24, …], usfm: "\m Adam was the first man …" }
```

```sql
SELECT title, usfm FROM v1_articles WHERE resource = 'tyndale' AND key = 'AdamAndEve';
```

`tiffin article lib.sqlite tyndale AdamAndEve --markdown`; with no key it lists
every key and title. A link in a note or an article to an article of the same
resource is `\jmp …|href="article:AdamAndEve"`: the key is what `article()`
takes.

### Search notes

```rust
library.notes("tyndale")?.search("Melchizedek", 20)?      // best first: headings and bodies
```

```sql
SELECT resource, book, chapter, verse, heading FROM v1_notes
WHERE text MATCH 'Melchizedek' ORDER BY rank LIMIT 4;
```

```text
en_tn    HEB  7   4   this man was
tyndale  HEB  7   8   NULL
en_tn    GEN  14  19  He blessed him
en_tn    HEB  7   17  according to the order of Melchizedek
```

`text MATCH` searches bodies, `heading MATCH` headings; `search` both.
Articles: `v1_articles WHERE text MATCH …` (or `title MATCH`).
`tiffin notes lib.sqlite tyndale --search Melchizedek --text`.

### See also: articles for a verse

```rust
library.notes("tyndale")?.articles_at_str("GEN 12")?
```

```text
→ [Listing { key: "Abraham", title: "Abraham", kind: Refs },          about the passage, by title
   Listing { key: "GodsCovenants", … kind: Refs }, …,
   Listing { key: "Altars", title: "Altars", kind: Further }, …]      it sends a reader there
```

```sql
SELECT DISTINCT article FROM v1_article_refs
WHERE resource = 'tyndale' AND book = 'GEN' AND kind = 'refs'
  AND (chapter, verse) <= (12, 999) AND (to_chapter, to_verse) >= (12, 0);
```

`tiffin article lib.sqlite tyndale --at "GEN 12"`. `refs` are the passages
an article is about (Tyndale's `<refs>`); `further` its "Passages for Further
Study". A whole chapter is stored from its title, verse 0, to its last verse
(canon's eng, then org).

### The tables

```text
notes         resource, book, sort, usfm BLOB (the converted book, as checked)
items         item, resource, book, scope (intro | chapter | title | verse), chapter, verse,
              to_chapter, to_verse, id, quote, occurrence, support, heading,
              body_start, body_end, fields (JSON), text
note_text     FTS5 over items.heading, items.text
articles      article, resource, key, title, usfm BLOB, fields (JSON), text
article_text  FTS5 over articles.title, articles.text
article_refs  resource, article, kind (refs | further), book, chapter, verse, to_chapter, to_verse
```

`items` is `notes::items` over the book: offsets are the stored book's. `text`
is `notes::text(body)`, what search indexes. `fields` is a JSON object for
what the source had and the vocabulary doesn't: uW's `Tags`
(`{"Tags":"keyterm"}`), Tyndale's `typename` (`{"typename":"StudyNote"}`).
tiffin is the only writer, so the FTS5 indexes are filled in one statement per
resource rather than by trigger (WA tN installs in 2.0 s, not 4.0 s).

### The format

A notes book is one USFM book per Bible book, with the `\z` vocabulary in
`vocabulary.ext` (`\zitem-s/-e`, `\zh`, `\zq`, `\zquestion`, `\zanswer`;
`x-id x-quote x-occurrence x-support x-to`). tiffin owns the format: the
vocabulary, the check, the lint, items and the renderers. Converting a source
(uW TSV, markdown folders, Tyndale XML) into it is `tiffin-prep`, which
depends on tiffin, never the other way.

```text
\c 7
\s1 Psalm 7 General Notes              chapter intro: \s \p \li, never inside \zitem
\zitem-s\*                             verse 0, the title: after \c, before the first \v
\p Cush was hostile …
\zitem-e\*
\p \v 1
\zitem-s |x-to="2"\*                   one \v per start verse, ascending, never bridged
\zh Take refuge
\li1 2. The accounts of the Patriarchs  a numbered list item keeps its number → "2. The accounts…"
\zitem-e\*
```

```text
notes::items(usfm)                 → [Item { scope, chapter, verse, to, id, quote, heading, body }]
notes::markdown(&usfm[item.body])  → "This is a command. (See: [figs-imperative](rc://…))"
notes::html(..), notes::text(..)   → onion's HTML; the words, as search indexes them
```

An article body is the same subset with no items or verses (`\s1 \s2 \p \m
\li1`), checked as a chapter intro is. Links: `\ref …|loc="GEN 1:3"` (a
place; inside a notes resource, the notes there), `\jmp …|href="rc://…"`,
`\jmp …|href="article:Key"`. `notes::lint` turns off `verse-gap`,
`missing-verse-one` and `chapter-gap`: a notes book has the verses that have
notes.

### A schema 1 library

`Library::open` on a schema 1 file rebuilds it: every resource's stored books
and files become a container again and install as on day one, in one
transaction. Everything derived (toc, items, the FTS5 indexes, article refs)
is rebuilt from stored originals: a Bible's files, a notes resource's checked
books and article bodies.

## Later

- **Glossary** (tW, Strong's lexicons; keyed by term), **tA** as a resource
  of articles, and **Syntax** move onto SQLite: MACULA's words become a words
  table; Lowfat's trees are kept as the original XML per sentence, with a
  derived nodes adjacency table to query.
- **Storage mode per licence**: open, no-share, or display-only, where the text
  stays on a remote and only what's shown comes down.
- **Hosted tiffin**, for texts we may show but not hand out: a container
  running native tiffin + rusqlite behind a policy layer (verses per request,
  share of a book, cache time, the copyright line). Each resource is installed
  once into its own SQLite file, kept in R2 next to its original zip; the
  container pulls the files it serves onto local disk at start, never a zip per
  request. Its client half is an async HTTP client returning the same output
  types. Where a publisher runs an API (Crossway's for the ESV), an adapter to
  it comes first.
- **`sqlite-web`**: a driver over sqlite-wasm-rs on OPFS, behind the same
  prepare/bind/rows seam as rusqlite (`src/sql.rs`). It must pass the
  containerized byte-reproducible wasm build first.
- **`open`'s handle kinds** beyond Bible, and what a resource can answer
  (caps: tagged or aligned words, versification, which parts `Show` can hide).
- **More rungs**: `cst` (onion's tree, clipped, for editors) and `alignments`
  (these words ↔ those words in the source text).
