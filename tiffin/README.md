# tiffin

One read API over scripture resources, stored in the app's SQLite library.
A resource holds parts: Bible books, notes, articles. SQL finds, tiffin +
onion shape.

```text
install   a Burrito folder or zip, or a folder of USFM  → rows in library.sqlite
          a notes resource, through tiffin-prep         → notes books, items, articles
SQL       which book, which bytes                      → toc or item rows, the chapter they're in, inflated and cut
onion     what those bytes look like                   → usfm, text, blocks, html, usj; a note's markdown
```

## The library

Nephos owns `library.sqlite`: it picks the path, opens the connection and hands it to tiffin. What tiffin owns is the *format*: it creates the tables, it's the only code that writes them, and it defines the views. Same as git's on-disk format belongs to git's code while the `.git` folder belongs to your project.

```rust
let library = Library::open(rusqlite::Connection::open(path)?)?;   // creates the tables if new
library.install_zip("en_asv", &zip_bytes, listed_sha256)?;          // checks the sha256, then adds or replaces
library.install_zip("en_tn", &prebuilt_gz, listed_sha256)?;         // a prebuilt: rows copied, not read from USFM
library.export("en_tn", Path::new("en_tn.sqlite.gz"))?;             // writes one
library.install("en_asv", &Container::read(folder)?, sha256)?;      // a folder: the sha is recorded as given
library.install_book("en_asv", "41-MATeng-asv.usfm", bytes)?;      // one book
library.remove("en_asv")?;
```

```text
install("en_bsb", examples.bsb/, sha)   → 66 books, 7 files     21ECCBSB.usfm has no \id: its name says ECC
install("en_bsb", examples.bsb/, sha)   → the same rows again   one transaction: all of it or none
install("en_bsb", only MAT, sha)        → MRK's rows are gone   a book the resource no longer has is deleted
install_zip("en_asv", bytes, wrong)     → Err(Sha256 { expected, found })   nothing is read or written
install_zip("en_tn", gz of schema 2, sha) → Err(PrebuiltSchema { found: 2 })  install the zip instead
```

Resource ids are exact. Removing `esv` leaves `ESV` alone. Reinstalling an id
is atomic in SQLite. If a write fails, the old resource, digest and search
entries remain available. The app handles any files it stages outside SQLite.

### Whole books

`library.bible(id)?.books()?` returns a `Vec<BookFile>` in canonical order.
Each has a `book` key, stored `path`, flat `canonical_path` (such as
`57-TIT.usfm`) and the full `usfm` including the preamble. For one book,
`bible.book_usfm(key)?` returns `Some(String)` or `None` if absent. Books without chunks stay in
`v1_books` but are skipped by `tiffin_books` and both read methods.

### Menus and downloads

The `sqlite` feature includes `menu`, which can also be enabled alone.
`Menu::parse(bytes)` reads a tap's `menu/v1.json`. Each `menu::Entry`
(also `MenuEntry`) has an id, kind, licence, URL and SHA-256. Title, language,
version, size, `versification`, `direction`, `language_name` (English) and
`language_autonym` (local name) are optional. `library.status(&menu)?` pairs
each entry in menu order with `State::New` for a missing id, `State::Current`
for a matching digest (hex case ignored), or `State::Update` otherwise.
Entries of kind `notes`, `articles` or `links` use `notes_sha256`. Other
kinds use `sha256`.
Nephos fetches the menu from WA's R2 tap. This workspace has no tap builder.

`Container::zip` checks the directory before inflation and bounds actual
output by each declared size. Defaults are 64 MiB per entry, 512 MiB total
and 20,000 entries, with 512 MiB of input and 2 MiB of combined names.
Pass `Limits { per_entry, total, entries, input, names }` to
`Container::zip_within(bytes, limits)` or
`library.install_zip_within(id, bytes, sha256, limits)`. Prebuilts use
`input` for the download and `total` for the SQLite file, including when
sent uncompressed. Oversize inputs return `Error::TooLarge`.

### Chapter packs (experimental)

```sh
tiffin export lib.sqlite en_ult en_ult.pack
tiffin install other.sqlite en_ult.pack --id en_ult
```

```rust
let bytes = library.export_pack("en_ult")?;
other.install_zip("en_ult", &bytes, &listed_sha256)?;
shelf.add_pack("en_ult", &bytes)?;

use tiffin::pack::{Reader, Section};
let mut reader = Reader::open(std::fs::File::open("en_ult.pack")?)?;
let john = reader.chapter(Section::Bible, *b"JHN", 3)?; // UTF-8 USFM from \c 3
```

A pack holds one resource. Whole installs replace both parts together,
rebuild local indexes and keep the resource's attribution. The bytes before
the first chapter occupy chunk 0. Notes use `Section::Notes`. Each
chapter stands alone as a zlib stream. The metadata block holds paths, root
files, note fields, articles, links and lexicon rows. A lexicon currently
takes one whole block. The file carries no SQLite schema.

The header names the citation scheme. A BCV book's path uses the stored
chunk number. For example, `reader.read_path(Section::Bible, &["GEN", "2"])?`
reads the second chapter block even if the first two chapter labels are
both “1”. `reader.keys()` lists the paths and `reader.label(key)` gives the
label as written, including “1a”. `chapter` looks up a unique numeric label
and rejects ambiguity. Alignment paths use the chapter number.

For a CTS text, use `Builder::new(Scheme::Cts)` and `Section::Text` with
paths such as `["tlg0012.tlg001", "1", "1", "42"]` for work, book, section
and line. These blocks support range reads. SQLite and Shelf installs
remain specific to BCV resources.

Implement `pack::RangeRead` for an HTTP client by requesting the given
half-open range as `bytes=start-(end-1)` against the same immutable file.
Open fetches the 64-byte header and the directory. Each chapter costs one
more range and verifies independently. Full installs check the body as
well. Use the listing's SHA-256 to verify provenance.

| Pack | File bytes | Header + directory | JHN 3 alone | JHN 3 cold |
|---|---:|---:|---:|---:|
| en_ult inline | 10,652,905 | 27,782 | 10,838 | 38,620 |
| WA en_tn | 4,511,093 | 27,760 | 4,332 | 32,092 |
| UBS Greek | 1,982,784 | 81 | — | — |
| en_ult clean | 1,892,963 | 27,782 | 1,832 | 29,614 |
| ULT word indexes | 7,369,425 | 26,291 | 7,267 | 33,558 |
| ULT byte spans | 8,247,625 | 26,291 | 8,108 | 34,399 |

[WA en_tn](https://content.bibletranslationtools.org/WycliffeAssociates/en_tn)
is CC BY-SA 4.0, Door43 World Missions Community and Wycliffe Associates
Staff. Original work available at https://door43.org/. Both split files
derive from [unfoldingWord ULT](https://www.unfoldingword.org/ult), CC BY-SA
4.0. Keep the companion with its clean resource and attribution. The UBS
Dictionary of New Testament Greek is CC BY-SA 4.0, © United Bible Societies,
2023. The full credit remains in the resource row.

```rust
let split = tiffin::pack::split(Container::read(dir)?)?;
shelf.add("clean", &split.clean, &split.clean.sha256())?;
let mut links = Reader::open(split.words.as_slice())?;
let chapter = links.alignments(*b"JHN", 3)?;
let row = chapter.iter().find(|row| row.verse == 16).unwrap();
let words = row.resolve(&verse.text)?; // the clean verse, same Word values as inline
```

The companion is read explicitly. A clean Bible on its own has no inline
alignments. Use reader text with headings kept for psalm titles. The
[measurement example](prep/examples/pack.rs) checks 832,776 links against
inline ULT. Adding a hidden footnote leaves every link intact in both
formats. Lengthening one middle word per verse leaves 800,074 word indexes
and 407,587 byte spans pointing at the same unchanged word. Those are
candidates for reuse after review. `resolve` rejects the entire changed
verse. Prefer word indexes for the smaller file and greater stability.

### SQLite prebuilts

A prebuilt is one resource as a library of its own: schema 3, its rows, no
search entries, gzipped (`<id>.sqlite.gz`). `export` writes one; `install_zip`
knows one by its header (gzip of a SQLite file, or a bare SQLite file),
checks the sha256 it was given as it does a zip's, refuses another schema
(`PrebuiltSchema`: the caller installs the zip), then ATTACHes it and copies
the rows in one transaction, moving toc, item and article ids past the
library's own, and fills the search indexes from the copied chunks
(`Library::reindex` does that step on its own). The resource takes the id the
caller installs it as.

```text
                 prebuilt raw   gz        from source            from prebuilt   of it, search entries
en_ulb           4.9 MB         2.6 MB    1.0 s (a folder)       0.44 s          nearly all
WA tN            13.1 MB        6.9 MB    3.0 s (read + install) 1.2 s           ≈ 1.2 s
Tyndale          7.8 MB         4.0 MB    1.7 s                  0.63 s          ≈ 0.6 s
```

Search entries are most of a prebuilt install: masking every verse or note
again. Shipping them would add the index (WA tN's `note_text` is 9.7 MB) to
the download. An export takes 1.3–2.3 s (copy, VACUUM, gzip -9).

### Integrity and space

Every chunk and article body is inflated again and compared with its bytes
before it is written; a mismatch fails the install (`Error::Stored`). That is
one inflate of the whole resource: en_ulb 30 ms, WA tN 90 ms, ASV 100 ms.

A new library is `auto_vacuum = INCREMENTAL`, and every install, reinstall or
remove ends with `PRAGMA incremental_vacuum`, so removed rows give their pages
back: WA tN removed from beside en_ulb takes the file from 30.9 MB to 7.8 MB.
The pointer map costs 0.03 MB on WA tN. The mode can only change with a full
VACUUM, so a schema 1 or 2 file gets one at the end of its rebuild (0.2–0.3 s
on WA tN or the ASV).

A book is its `\id`'s; a file with none is the book its manifest lists it as,
else the one its Paratext name says (`21ECCBSB.usfm`, `41-MAT.usfm`). The
title, language, direction and copyright come from the manifest (bento), else a
Paratext `Settings.xml`, which also gives the versification (`eng`, `org`, …).
Root files up to 1 MiB that aren't books (LICENSE, README, `metadata.json`) are
kept as named blobs.

What's stored, per resource:

```text
resources   id, title, language, direction, versification, copyright, sha256, schema, notes_sha256
books       resource, book, path inside the container, size (the original file's length)
chunks      resource, part (bible | notes), book, chunk, start, end, data (deflated)
toc         resource, book, kind (intro | chapter | title | verse), chapter, verse, verse_end,
            opening, span_start, span_end, para_start, para_end
files       resource, path, bytes
verse_text  FTS5, contentless: each verse's words, indexed, not kept
```

`toc` is onion's `Toc::places`, one row per place: offsets are the original
file's, so a span needs no source map. `opening..span_end` is the tile (its
heading and paragraph markers included), `span_start` its own `\v`, and
`para_start..para_end` the paragraph marker open there, as
`Resolution::Found`'s `para`. Nothing rendered is stored, and no plain text.

## The shelf: tiffin without SQLite

`Shelf` holds resources in memory and answers the library's reads with the
library's types. It builds with the `sqlite` feature off.

```rust
let mut shelf = Shelf::new();
shelf.add("en_ulb", &Container::read("en_ulb")?, sha)?;                 // USFM books, parsed by onion once
shelf.add_notes("en_tn", &tiffin_prep::prepare(&tn)?.notes, sha)?;      // Parts, checked as install_notes checks them
shelf.bible("en_ulb")?.passage_str("MAT 14:13-21; MRK 6:30-44")?         // the Passage the library gives
shelf.notes("en_tn")?.at_str("MAT 14:13-21")?                           // the same Notes
shelf.notes("en_tn")?.contents()?, .article(key)?, .articles_at_str(r)?, .links_at_str(r)?, .links_to(key)?
shelf.bible(id)?.search(q, n)?, shelf.notes(id)?.search(q, n)?            // a scan in book order, not FTS5's rank
```

The shelf takes notes as `Parts` (the IR): tiffin-prep converts tN TSV,
markdown and Tyndale XML, the shelf stores what it gets, and tiffin never
depends on tiffin-prep. A Bible's passage is cut by the same code as the
library's (`read::piece` over a `Shelved` source: the toc rows a reference
needs and the bytes they span); notes are matched by the same rule
(`read::notes::touches`). `tiffin-prep/tests/shelf.rs` checks that a shelf and
a library given the same Bible, WA tN, tW and twl return equal passages,
notes, contents, articles and links.

```text
cargo run --release -p tiffin-prep --example harmony -- en_ulb en_tn [en_tw]
  shelf: bible 66 books in 94 ms; notes 66 books, 72254 items: converted in 0.85 s, shelved by 1.43 s
         resident after the sources are dropped: 90 MB (100 MB with en_tw)
  The feeding of the five thousand
    MAT 14:13-21  Now when Jesus heard this, he withdrew from there in a boat …
      14:13  he withdrew: "he left" or "he went away"
      words: other/basket, kt/jesus, kt/compassion, …
```

The first caller is tray (branch print-tray): it lays out passages and the
notes in each range, so it needs `Shelf::add`, `add_notes`,
`bible(id).passage_str`, `Piece::text`/`blocks`/`html`, `notes(id).at_str`
and `articles_at_str`, all of which match `Library`'s.

## Storage

The original file is kept byte for byte, but in `chunks`: chunk 0 is
everything before the first `\c`, then one chunk per `\c`, each deflated
(zlib, level 6). `start..end` is the chunk's bytes in the uncompressed book, so
every offset (toc, items) still indexes the original file: a read finds the
chunks covering its range, inflates them, and cuts. A `Bible` or `Notes`
handle keeps the last 16 chunks it inflated, so a passage, a verse's notes or a
search's hits inflate each chapter once. An article's body is deflated whole.

The FTS5 indexes (`verse_text`, `note_text`, `article_text`) are contentless
(`content=''`, `contentless_delete=1`, `detail=full`): install fills them with
the masked words, and they keep only the index, positions included, so phrase
queries work. A search's snippet is tiffin's (`tiffin::snippet`): the hit's
chapter is inflated and masked again and the words around the first hit
bracketed.

```text
                         schema 2     schema 3    install       a passage, warm   search + snippets, warm
en_ulb                   13.9 MB      7.6 MB      1.6 → 1.1 s   132 → 83 µs       161 → 336 µs
BSB                      13.6 MB      7.7 MB      1.5 → 1.1 s   126 → 104 µs      194 → 379 µs
ASV (\w, Strong's)       28.8 MB      9.5 MB      1.9 → 1.7 s   296 → 88 µs       130 → 518 µs
WA tN (72 254 notes)     45.2 MB      22.8 MB     2.1 → 2.5 s   ROM 8: 295 → 239 µs   1.6 ms → 578 µs
Tyndale (17 k + 423)     22.9 MB      12.7 MB     1.2 → 1.5 s   ROM 8: 73 → 51 µs     933 → 746 µs
```

Notes sizes include the contents index (below) and the pointer map. A passage is `MAT 4:1-11; LUK 4:1-13`; opening a library and the first read
cost about 1 ms either way (`examples/library_measure.rs`). Search is slower
for Bibles because each hit's chapter is inflated and its verse masked to
place the snippet; FTS5's own `snippet()` needed the stored text.

### Reading the file without tiffin

The file says how in its `tiffin` table (`SELECT value FROM tiffin WHERE key =
'readme'`) and in the `readme` view, and leads with the answer: read text with
the tiffin CLI (`list`, `passage`, `search`, `sql`), not sqlite3. Every `v1_`
and `v2_` view is plain SQL and works in any sqlite3: resources, places,
headings, quotes, fields, article titles and refs, search hits with rank.
Bodies are deflated, so the views that return them (`tiffin_books`,
`tiffin_verses`, `tiffin_notes`, `tiffin_articles`) call tiffin's SQL functions
and, in a bare sqlite3, fail whole with `no such function`. Read them through
`tiffin sql`, or the crate: `Library::open` registers the functions on its
connection. Opening a library rewrites its readme when this version's differs,
so older files get the current text.

```text
tiffin_inflate(blob)                         → the text it deflated (an article's body)
tiffin_slice(data, start, from, to)          → the part of bytes from..to one chunk holds
tiffin_text(usfm[, preset])                  → its words through a preset (below): 'all' if none
tiffin_markdown(usfm), tiffin_html(usfm)     → a note's or article's body rendered
tiffin_snippet(text, query[, words])         → '…priest forever in the [order of Melchizedek]'
```

Each is pure: it reads only its arguments, never the database, so a loadable
extension (`.load tiffin` in sqlite3) is the same functions behind
`sqlite3_extension_init` in a `cdylib`. That needs rusqlite's `loadable_extension`
feature or a small C shim, and a build per platform; it isn't built yet.

## The views

Readers query the views; the tables are tiffin's to change. The views are in
`schema.sql`, which the code runs, with the schema version in `tiffin`. A view
keeps its name only while it keeps its columns: schema 3 took `usfm` and `text`
out of the plain views, so `v1_verses`, `v1_notes` and `v1_articles` are gone,
not changed, and `v2_` views stand where they were. A `v1_` query against them
fails loudly instead of reading a column that now means something else.
`v1_resources` keeps schema 1's `kind` (`bible` when the resource has books,
else `notes` or `articles`) beside `parts`, the whole list, so a schema 1
reader that asks by name still works.

```text
v1_resources       id, kind, parts, title, language, direction, versification, copyright, sha256, notes_sha256
v1_books           resource, book, path, canonical_path, sort
v1_files           resource, path, bytes
v1_contents        resource, book, sort, scope, chapter, verse, notes
v1_article_refs    resource, article, kind, book, chapter, verse, to_chapter, to_verse
v1_word_links      resource, book, chapter, verse, id, tags, quote, occurrence, article
v1_lexemes         resource, strong, lemma, article
v1_senses          resource, sense, article, seq, code, part_of_speech, glosses, definition, domains
v1_sense_refs      resource, sense, book, chapter, verse, place (JHN 3:16 is 43003016)
v2_verses          resource, book, chapter, verse, verse_end, span_start, span_end
v2_verse_search    resource, book, chapter, verse, verse_end, search, rank
v2_word_search     resource, book, chapter, verse, verse_end, search (Strong's keys, lemma tokens; no rank)
v2_notes           resource, book, scope, chapter, verse, to_chapter, to_verse, id, quote,
                   occurrence, support, heading, fields, body_start, body_end
v2_note_search     resource, book, scope, chapter, verse, to_chapter, to_verse, id, heading,
                   search, heading_search, rank
v2_articles        resource, key, title, fields, size
v2_article_search  resource, key, title, search, rank
readme             the note above

need tiffin:
tiffin_books       resource, book, path, canonical_path, sort, usfm
tiffin_verses      resource, book, chapter, verse, verse_end, usfm, text
tiffin_verse_words resource, book, chapter, verse, verse_end, words (JSON, tiffin_words(usfm))
tiffin_notes       v2_notes' columns but the offsets, usfm, markdown, text
tiffin_articles    resource, key, title, fields, usfm, markdown, text
```

`parts` is what the resource has rows in, in this order: `bible`, `notes`,
`articles` (`bible`, `notes articles`). Nothing stores it, so it can't drift.
A `search` column is only for `MATCH`; it reads as NULL.

```sql
SELECT book, chapter, verse FROM v2_verse_search
WHERE resource = 'en_bsb' AND search MATCH 'Melchizedek' ORDER BY rank;
```

```text
HEB  5   10
HEB  7   15
HEB  7   10      … 14 rows, best first
```

With tiffin, the same hits with their words:

```sql
SELECT v.book, v.chapter, v.verse, tiffin_snippet(v.text, 'Melchizedek')
FROM v2_verse_search AS s JOIN tiffin_verses AS v USING (resource, book, chapter, verse)
WHERE s.resource = 'en_bsb' AND s.search MATCH 'Melchizedek' ORDER BY s.rank;
```

```text
HEB  5   10   …priest in the order of [Melchizedek].
HEB  7   15   …clear if another priest like [Melchizedek] appears,
```

## Bibles: a passage, by example

A Gospel harmony asks for the temptation in three books of one Bible:

```rust
let asv = library.bible("en_asv")?;      // NoResource if nothing has the id; NoPart if it holds only notes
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
    tiffin::text(piece.usfm(), &Preset::Reader.filter());
    piece.blocks(&Show { headings: false, notes: false, ..Show::default() });
    piece.html(&Show::default());
    piece.usj();
}

for verse in asv.search("\"order of Melchizedek\"", 20)? {   // FTS5 query, best first
    verse.snippet("\"order of Melchizedek\"");                // "…priest after the [order of Melchizedek]."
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
text     through a preset (below)          search, checks, plain display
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

### Text presets

Text is onion's mask through one of three presets, named the same in Rust,
the CLI (`--text=…`) and SQL (`tiffin_text(usfm, '…')`). There are no marker
lists to pass: a preset, and footnotes and headings switched on or off.

```text
reader      Filter::verse_text   what a reader reads: no notes, headings, intros or verse numbers
all         Filter::text         every word, footnotes and headings included
structure   Filter::structure    the \c \p \v skeleton, no words
```

```text
MAT 1:3  --text                    Judah was the father of Perez … and Hezron the father of Ram.
         --text --notes            … the father of Ram. 1:3 Greek Aram, a variant of Ram; also in verse 4; …
         --text=all --no-notes     Judah was the father of Perez … and Hezron the father of Ram.
         --text=structure          \id MAT / \c 1 / \b / \q1 / \v 3 / \q1 / \q1   (a piece stands alone)
MAT 4:1  --text --headings         The Temptation of Jesus (Mark 1:12–13; Luke 4:1–13) Then Jesus was led …
```

`--no-verses`, `--no-notes` and `--no-headings` mean the same with `--text` as
with `--html` and `--blocks`; `--notes` and `--headings` bring footnotes or
headings back on top of reader (`Preset::Reader.with(Some(true), None)`).
Headings on reader keep every paragraph's words, in a verse or not. Bibles
default to reader; a note's or article's body to all, since reader keeps only
verse text and a body has none (`tiffin notes … --text`, `tiffin_text(usfm)`).
A kept footnote or cross-reference is set off as words (`Ram. 1:3 Greek
Aram`): onion's `Mask::spaced_text`, whose spaces are not source bytes.

```sql
SELECT tiffin_text(usfm, 'reader'), tiffin_text(usfm, 'structure') FROM tiffin_verses
WHERE resource = 'en_bsb' AND book = 'MAT' AND chapter = 1 AND verse = 3;
```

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
cargo build -p tiffin --features cli --bin tiffin
cargo build -p tiffin-prep --features cli --bin tiffin-prep
```

```text
tiffin install <library> <path> --id <id> [--sha <hex>]
tiffin list <library>
tiffin passage <library> <id> <refs> --usfm|--text[=reader|all|structure]|--verses|--html|--blocks|--usj
               [--no-verses] [--no-notes] [--no-headings] [--notes] [--headings]
tiffin book <library> <id> <book>
tiffin words <library> <id> "<refs>" [--json]
tiffin search <library> <id> <words> [--fts] [--limit <n>]
tiffin notes <library> <id> [<refs>] [--contents] [--search <words> [--fts] [--limit <n>]] [--markdown|--html|--text[=all|reader|structure]|--usfm]
tiffin article <library> <id> [<key>] [--at "<refs>"] [--markdown|--html|--text[=…]|--usfm]
tiffin export <library> <id> <out.pack|out.sqlite.gz>
tiffin sql <library> "<select ...>" [--json]
tiffin-prep <library> <path> --id <id> [--sha <hex>] [--findings]      a notes resource: convert, check, install
```

```text
tiffin install lib.sqlite examples.bsb --id en_bsb       → en_bsb: 66 books, 7 files, sha256 c6f5f55a…
tiffin list lib.sqlite                                   → id      kind   title                  language  books
                                                            en_bsb  bible  Berean Standard Bible  en        66
tiffin passage lib.sqlite en_bsb John 3:16 --text        → For God so loved the world that He gave …
tiffin passage lib.sqlite en_bsb "Jn 3.16" --text        → the same; so is jhn 3:16
tiffin passage lib.sqlite en_bsb PSA 117 --verses        → PSA 117:1<TAB>Praise the LORD, all you nations! …
                                                            PSA 117:2<TAB>For great is His loving devotion …
tiffin passage lib.sqlite en_bsb JHN 3:16 --text reader  → the same as --text=reader
tiffin passage lib.sqlite en_bsb JHN 3:35-40 --text      → 3:35-36's text, then on stderr, exit 1:
                                                            tiffin: en_bsb has no verses JHN 3:37-40 (JHN 3 ends at 36)
tiffin passage lib.sqlite en_bsb TOB 1:1                 → tiffin: en_bsb has no TOB                   exit 1
tiffin passage lib.sqlite en_bsb xyz                     → tiffin: can't read reference 'xyz'          exit 1
tiffin book lib.sqlite en_bsb Jude                       → \id JUD - Berean Standard Bible …, the whole book
tiffin search lib.sqlite en_bsb born-again               → JHN 3:7<TAB>…I said, ‘You must be [born again].’
tiffin search lib.sqlite en_bsb "born NOT again" --fts   → JHN 3:6<TAB>Flesh is [born] of flesh, …
tiffin search lib.sqlite en_bsb Melchizdek               → no matches (stderr), exit 0
tiffin search lib.sqlite jhn_commentary article          → a notes resource: as notes --search
tiffin notes lib.sqlite jhn_commentary "JHN 1:1"         → ## JHN 1:1  kq7m  “Ἐν ἀρχῇ”  {"Status":"draft"}
                                                            ## JHN 1:1  b8tx  “θεὸς ἦν ὁ λόγος”
                                                            ## JHN 1:1  x9zz  “λόγος” occurrence 2
tiffin sql lib.sqlite "SELECT * FROM readme"
tiffin sql lib.sqlite "SELECT id, versification FROM v1_resources" --json
                                                         → [
                                                             {"id": "en_bsb", "versification": "eng"},
                                                             {"id": "jhn_commentary", "versification": null}
                                                           ]
```

References are the machine spelling (`MAT 4:1-11; LUK 4:1-13`) or, failing
that, what a person writes in English (`John 3:16`, `Jn 3.16`, `jhn 3:16`).
A search's words are plain words, each found (`plain_query`); `--fts` passes
FTS5 syntax through. `--sha` is checked: the install stops if the zip's or
folder's sha256 differs. Without it, a zip's is its file's and a folder's is
over its sorted files (`Container::sha256`). `sql` runs only a statement that
reads, with the tiffin_ functions registered; plain output is tab-separated,
`NULL` for null and `\n` for a newline. The binary is behind the `cli`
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
  → tyndale: 66 books, 16989 items, 423 articles, 0 links, sha256 3467…; findings: bad-bref 21, …
install_notes(parts with an unpaired \zitem-s)  → Err(Notes([Problem { at: "GEN", what: "unpaired \zitem-s at byte 812" }]))
install_notes("tyndale", …) again               → the notes and articles replaced; a Bible under the id untouched
install_notes over a Bible's id                 → title, language, direction, copyright the Bible's where it has them;
                                                  sha256 stays the Bible's, notes_sha256 is the notes'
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

Contents is a table counted at install, keyed in reading order, so it reads
without grouping or sorting (WA tN: 29 244 entries in 17 ms, was 103 ms;
+0.58 MB, and about 0.3 s more install).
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
SELECT chapter, verse, to_chapter, to_verse, heading, markdown FROM tiffin_notes
WHERE resource = 'tyndale' AND book = 'GEN' AND scope IN ('title', 'verse')
  AND (chapter, verse) <= (1, 5) AND (to_chapter, to_verse) >= (1, 5);
```

```text
tiffin notes lib.sqlite tyndale "GEN 1:5" --markdown      ## GEN 1:1-2:3  {"typename":"StudyNote"}
                                                          These verses introduce the Pentateuch …
```

A note has no bridge: it sits at its start verse and `to_chapter, to_verse` is
where it ends (its start when it has no range), so one row-value comparison
finds every note across a verse. `usfm` is the body cut from the book's
chunks, the `\zh` heading line excluded; `heading` holds it. `v2_notes` has the
same rows without bodies, for a bare sqlite3.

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
SELECT title, markdown FROM tiffin_articles WHERE resource = 'tyndale' AND key = 'AdamAndEve';
```

`tiffin article lib.sqlite tyndale AdamAndEve --markdown`; with no key it lists
every key and title. A link in a note or an article to an article of the same
resource is `\jmp …|href="article:AdamAndEve"`: the key is what `article()`
takes.

### Search notes

```rust
for note in library.notes("tyndale")?.search("Melchizedek", 20)? {   // best first: headings and bodies
    note.snippet("Melchizedek");      // "[Melchizedek]’s “immortality” (7:3) is one aspect of …"
}
```

```sql
SELECT resource, book, chapter, verse, heading FROM v2_note_search
WHERE search MATCH 'Melchizedek' ORDER BY rank LIMIT 4;
```

```text
en_tn    HEB  7   4   this man was
tyndale  HEB  7   8   NULL
en_tn    GEN  14  19  He blessed him
en_tn    HEB  7   17  according to the order of Melchizedek
```

`search MATCH` searches headings and bodies, `heading_search MATCH` headings.
Articles: `v2_article_search WHERE search MATCH …` (`'title: …'` for titles).
`tiffin notes lib.sqlite tyndale --search Melchizedek` prints each hit's
snippet (plain words; `--fts` for FTS5 syntax); `--text` and the other formats print the bodies.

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

### Translation words and word links

WA's Translation Words install as a notes resource of articles, and the links
that send a word or a verse to one as `word_links`:

```text
tiffin-prep lib.sqlite en_tw --id en_tw      → 1011 articles (kt/grace, names/abraham …), 28405 verse links (bible/config.yaml)
tiffin-prep lib.sqlite en_twl --id en_twl    → 114696 word links (uW twl: quote, occurrence)
```

```rust
let twl = library.notes("en_twl")?;
twl.links_at_str("JHN 3:16")?        // [Link { id: "az74", quote: "ὁ Θεὸς", occurrence: 1, article: "kt/god" }, …]
twl.links_to("kt/god")?              // every word sent to it, in canon order
library.notes("en_tw")?.article("kt/god")?   // the article: fields {"strongs": ["H430", …, "G2316"], "forms": […], "related": […]}
```

```sql
SELECT book, chapter, verse, quote, occurrence FROM v1_word_links
WHERE resource = 'en_twl' AND article = 'kt/grace';
```

A link's key may name another resource's article: twl is unfoldingWord's
(WA has none) and 96.9% of its keys name a WA en_tw article. Sources and
licences: WA en_tw (content.bibletranslationtools.org/WycliffeAssociates/en_tw,
CC BY-SA 4.0, "Original work available at https://door43.org/"), uW en_twl
(git.door43.org/unfoldingWord/en_twl, CC BY-SA 4.0). Each resource row's
`copyright` carries its line.

### Aligned Bibles: the words under a verse

A Bible whose USFM aligns (`\zaln-s` around `\w`, unfoldingWord's ULT) or
tags (`\w word|lemma strong`, UGNT, UHB) original-language words installs as
any Bible: the reader text is the English (onion masks the alignment), and the
words are parsed from the stored verse when asked. The library keeps only an
index of which verses hold which Strong's numbers and lemmas (`word_text`).

```text
tiffin install lib.sqlite en_ult --id en_ult        → 67 books, 4.7 s; the words index is ~10% of the library
tiffin-prep lib.sqlite en_ulb_tagged/Checked --id wa_ulb  → WA's tagged ULB (NT) as \zaln USFM, then installed
```

```rust
let ult = library.bible("en_ult")?;
ult.words_at_str("JHN 3:16")?    // [Word { content: "γὰρ", strong: "G1063", lemma: "γάρ", occurrence: 1,
                                 //         targets: [0], text: "For" }, Word { content: "Θεὸς", targets: [1], text: "God" }, …]
ult.targets(&word)?              // [Target { word: 1, text: "God", bytes: its range in the book, utf16: 4..7 in the verse text }]
ult.concordance("G2316", 100)?   // the words, in canon order; a lemma ("θεός") or b:H7225 works too
let ugnt = library.bible("ugnt")?.words_at_str("JHN 3:16")?;
ult.link_words(&twl_link, Some(&ugnt))?   // [Match { words: [ὁ, Θεὸς], exact: true }]
ult.link_words(&twl_link, None)?          // the same words, exact: false (no original order)
```

```sql
SELECT resource, book, chapter, verse FROM v2_word_search WHERE search MATCH 'g2316';
SELECT words FROM tiffin_verse_words WHERE resource = 'en_ult' AND book = 'JHN' AND chapter = 3 AND verse = 16;
```

- **Targets are word indexes**, from 0, under mise's `words/1` over the
  verse's reader text exactly as `Verse.text` gives it (whitespace
  collapsed, escapes undone; a psalm title's with headings kept), not
  offsets into `\zaln` markup, so the API holds when alignments come from a pack instead.
  `targets()` turns them into bytes in the book and UTF-16 in the verse text.
- **Strong's keys** drop any `x:` prefix, pad to four digits, drop a fifth
  Greek digit and lowercase a letter suffix: `G00250`, `G25` → `G0025`;
  `b:H7225` → `H7225`; `H1254A` → `H1254a`.
- **Original words** are `\zaln` milestones and `\w` words in Greek or Hebrew
  script. A `\w` in English tagged with a Strong's number (KJV-style) goes
  into the concordance but has no position and is no original for a quote.
- **A twl quote** finds its words exactly when the original verse's order is
  known: an original's own words, WA's `x-ognt-sort`, or an original-language
  Bible's words passed in. Without it, the rarest quote word is fixed by the
  occurrence and the others are the alignments nearest it (`exact: false`).
  On en_ult with UGNT/UHB, 99.97% of twl's 114,851 quotes find their words;
  on WA's tagged NT by its own order, 98.1% (92.8% exact; the rest match
  only under mise's loose lemma fold, every mark gone and lowercase,
  `exact: false`, as OpenGNT capitalises and accents where UGNT does not;
  the unfound are OpenGNT/UGNT spelling differences).
- **Lemmas compare by mise's `fold_lemma/1` key**: θεὸς and θεός, or a
  cantillated and a plain Hebrew lemma, are one lemma to the concordance
  and the index; points, breathings and case stay. The library records the
  rules its word index was built by (`tiffin` row `words`: `words/1
  fold_lemma/1`) and reindexes every Bible's words on open when they change.
- **WA's converted tagged ULB** places each Greek word no English renders as
  an empty `\zaln-s…\zaln-e\*` pair at the verse end, so the verse's
  original order is whole; such a word has no targets.
- `word_text` is contentless FTS5, `detail = none`: Strong's keys as written
  (`g2316`), each lemma's key as one token (`tiffin_lemma_token('θεός')`), since
  FTS5 splits pointed Hebrew. Hits are checked against the parsed words.

Sources: uW en_ult, UGNT, UHB (git.door43.org/unfoldingWord, CC BY-SA 4.0;
WA has no aligned OT nor an original-language text); WA en_ulb_tagged
(content.bibletranslationtools.org/WycliffeAssociates/en_ulb_tagged, no licence
file; ULB and OpenGNT are CC BY-SA 4.0, so the tagging is too). tiffin-prep
writes that line into the aligned Bible's manifest.

### Lexicons: from a word to its entry and sense

A lexicon is a notes resource of articles, one per entry, plus the ways in
(`lexemes`: a Strong's number or a lemma to the article) and the entry's
senses (`senses`, `sense_refs`: glosses, definition, domains and the verses
that use the word so). tiffin-prep reads UBS's open dictionaries (JSON).

```text
tiffin-prep lib.sqlite ubs-open-license/dictionaries/greek  --id ubs_gnt   → 5,507 articles, 9,161 senses, 1.2 s
tiffin-prep lib.sqlite ubs-open-license/dictionaries/hebrew --id ubs_hb    → 7,943 articles, 16,645 senses, 2.5 s
```

```rust
let gnt = library.notes("ubs_gnt")?;
gnt.entries("G2316")?           // [LexiconEntry { title: "θεός", senses: [12.1 God, 12.22 god, 12.25 goddess,
                                //                 12.15 Son of God], here: [] }]; "θεὸς" and "G23160" too
let word = &ult.words_at_str("JHN 3:16")?[2];    // Θεὸς, G2316
gnt.entries_for(word)?[0].sense()  // Some(Sense { code: "12.1", glosses: ["God"], definition: "the one supreme …" })
gnt.sense_refs(sense.id)?          // the verses UBS cites for it, in canon order
gnt.article(&entry.article)?       // the whole entry as USFM: senses, comments, notes, \jmp to other entries
```

```sql
SELECT s.code, g.value FROM v1_lexemes AS l
JOIN v1_senses AS s ON s.resource = l.resource AND s.article = l.article, json_each(s.glosses) AS g
WHERE l.resource = 'ubs_gnt' AND l.strong = 'G2316' ORDER BY s.seq;
SELECT sense FROM v1_sense_refs WHERE resource = 'ubs_hb' AND place = 19003001;   -- PSA 3:1
SELECT article FROM v1_lexemes WHERE lemma = tiffin_lemma_key('θεὸς');         -- needs tiffin's functions
```

- **A word finds its entry** by its Strong's number without the letter
  suffix (`H1254a` → `H1254`, as UBS writes them), else by its lemma's
  `fold_lemma/1` key. UBS's Aramaic `A` numbers are Strong's `H` numbers.
- **`here` is the sense the word has at its verse**: the senses whose refs
  cite it; one id there is the answer (`sense()`). UBS numbers verses as the
  Hebrew Bible does (a psalm title is verse 1); a word's verse is mapped
  there from its Bible's numbering, `eng` unless `entries_for_in` names
  another of canon's schemes.
- On en_ult's 437,192 original-language words, 94.7% reach an entry and
  87.0% one sense at their verse (UHB 87.6%, UGNT 85.7%). The rest: several
  senses cited at the verse (3%), the verse not cited (4.5%; UBS's Greek
  cites ~70% of Revelation's words), no entry (5%; UBS's Hebrew covers ~90%
  of the OT's words). A lookup is ~55 µs.
- **A lemma in `lexemes` is its `fold_lemma/1` key**, decomposed, so plain
  SQL compares with `tiffin_lemma_key('θεὸς')` (a tiffin function), or by
  Strong's number with none.
- **A verse is a `place`**: the book's number in canon order (GEN 1, MAT
  40, as UBS numbers them) × 1,000,000 + chapter × 1,000 + verse;
  `v1_sense_refs` decodes it to book, chapter and verse and keeps `place`
  for filtering. Tiffin reads by sense key using the primary key
  (key, place). Plain SQL by verse scans (PSA 3:1 takes 9.4 ms warm).
- Both lexicons take 22.9 MB after VACUUM: `sense_refs`
  4.3 MB (dropping the verse index saves 4.32 MB) (364,015 rows: 420,432 UBS refs, one
  per sense and verse), senses 5.3 MB, articles 5.5 MB, their search index
  4.1 MB. UBS's word numbers in
  a reference are not kept: they match UGNT's word order for 90% of Greek
  words and UHB's for 44% of Hebrew.
- Inline codes become USFM: `{L:υἱός<SDBG:υἱός:000004>}` a `\jmp` to that
  entry, `{S:04300301600012}` a `\ref JHN 3:16`, `{N:001}` `[1]`.

Sources: UBS Dictionary of New Testament Greek 1.1 and UBS Dictionary of
Biblical Hebrew 0.9.4 (github.com/ubsicap/ubs-open-license, CC BY-SA 4.0,
"© United Bible Societies, 2023", as each README words it; the resource
row's `copyright` carries the whole line). WA has no lexicon.

### Word study in translation order

Install the resources under these ids for the CLI. Each reference uses the
original and lexicon for its testament. The Rust caller chooses the handles.

```sh
tiffin install lib.sqlite en_ult --id en_ult
tiffin install lib.sqlite el-x-koine_ugnt --id ugnt
tiffin install lib.sqlite hbo_uhb --id uhb
tiffin-prep lib.sqlite ubs/greek --id ubs_gnt
tiffin-prep lib.sqlite ubs/hebrew --id ubs_hb
tiffin-prep lib.sqlite en_tw --id en_tw
tiffin-prep lib.sqlite en_twl --id en_twl
tiffin words lib.sqlite en_ult "JHN 3:16; GEN 1:1"
```

```text
Verse	Span	Original	Lemma	Strong's	Morph	Glosses	tW
JHN 3:16	For	γὰρ	γάρ	G1063	Gr,CC,,,,,,,,	for, because	-
JHN 3:16	God	ὁ	ὁ	G3588	Gr,EA,,,,NMS,	the, he, she, it	kt/god
JHN 3:16	God	Θεὸς	θεός	G2316	Gr,N,,,,,NMS,	God	kt/god
JHN 3:16	so	οὕτως	οὕτως	G3779	Gr,D,,,,,,,,,	the following, as follows	-
JHN 3:16	loved	ἠγάπησεν	ἀγαπάω	G0025	Gr,V,IAA3,,S,	to love, to regard with affection, loving concern, love	kt/love
JHN 3:16	the	τὸν	ὁ	G3588	Gr,EA,,,,AMS,	the, he, she, it	-
JHN 3:16	world	κόσμον	κόσμος	G2889	Gr,N,,,,,AMS,	people of the world	kt/world
JHN 3:16	that	ὥστε	ὥστε	G5620	Gr,CS,,,,,,,,	therefore, (so) accordingly, as a result, so that, so then, and so	-
JHN 3:16	he gave	ἔδωκεν	δίδωμι	G1325	Gr,V,IAA3,,S,	to appoint, to assign (on behalf of)	-
JHN 3:16	his	τὸν	ὁ	G3588	Gr,EA,,,,AMS,	the, he, she, it	-
JHN 3:16	One and Only	τὸν	ὁ	G3588	Gr,EA,,,,AMS,	the, he, she, it	-
JHN 3:16	One and Only	μονογενῆ	μονογενής	G3439	Gr,AR,,,,AMS,	unique, only	-
JHN 3:16	Son	Υἱὸν	υἱός	G5207	Gr,N,,,,,AMS,	Son of God	kt/sonofgod
JHN 3:16	so that	ἵνα	ἵνα	G2443	Gr,CS,,,,,,,,	in order to, for the purpose of, so that	-
JHN 3:16	everyone	πᾶς	πᾶς	G3956	Gr,RI,,,,NMS,	all, every, each, whole	-
JHN 3:16	everyone	ὁ	ὁ	G3588	Gr,RD,,,,NMS,	the, he, she, it	-
JHN 3:16	believing	πιστεύων	πιστεύω	G4100	Gr,V,PPA,NMS,	to be a believer, to be a Christian, Christian faith	kt/believe
JHN 3:16	in	εἰς	εἰς	G1519	Gr,P,,,,,A,,,	concerning, with respect to, with reference to, about, in	kt/inchrist
JHN 3:16	him	αὐτὸν	αὐτός	G0846	Gr,RP,,,3AMS,	he, him, she, her, it, they, them	kt/inchrist
JHN 3:16	would	ἀπόληται	ἀπόλλυμι	G0622	Gr,V,SAM3,,S,	to be lost, to perish	kt/perish
JHN 3:16	not	μὴ	μή	G3361	Gr,D,,,,,,,,,	not	-
JHN 3:16	perish	ἀπόληται	ἀπόλλυμι	G0622	Gr,V,SAM3,,S,	to be lost, to perish	kt/perish
JHN 3:16	but	ἀλλ’	ἀλλά	G0235	Gr,CC,,,,,,,,	but, instead, on the contrary	-
JHN 3:16	would have	ἔχῃ	ἔχω	G2192	Gr,V,SPA3,,S,	to experience, to have	-
JHN 3:16	eternal	αἰώνιον	αἰώνιος	G0166	Gr,AA,,,,AFS,	eternal	kt/eternity
JHN 3:16	life	ζωὴν	ζωή	G2222	Gr,N,,,,,AFS,	life	-
GEN 1:1	In the beginning	בְּ⁠רֵאשִׁ֖ית	רֵאשִׁית	H7225	He,R:Ncfsa	beginning	-
GEN 1:1	God	אֱלֹהִ֑ים	אֱלֹהִים	H0430	He,Ncmpa	God	kt/god
GEN 1:1	created	בָּרָ֣א	בָּרָא	H1254a	He,Vqp3ms	to create	other/creation
GEN 1:1	the heavens	אֵ֥ת	אֵת	H0853	He,To	-	kt/heaven
GEN 1:1	the heavens	הַ⁠שָּׁמַ֖יִם	שָׁמַיִם	H8064	He,Td:Ncmpa	heaven, sky	kt/heaven
GEN 1:1	and	וְ⁠אֵ֥ת	אֵת	H0853	He,C:To	-	-
GEN 1:1	the earth	הָ⁠אָֽרֶץ	אֶרֶץ	H0776	He,Td:Ncbsa	earth, ground, land, country, region, area	other/earth
```

Each row pairs one contiguous span with one original word. “God” has two
Greek words. “Would” and “perish” share a Greek word and a link. Glosses
come from every sense UBS cites at the verse, so repeated words can have
several possible senses. For “he gave”, UBS cites 37.98, assigning a person
to a task for others. The dash for אֵת is itself a UBS gloss.

The tab-separated table marks first-sense glosses with `*` when no sense
cites the verse, approximate links with `~`, missing articles with `?` and
empty cells with `-`. Add `--json` for an array with the verse, word sequence,
occurrence, zero-based `span` (end exclusive under `words/1`), glosses,
`cited` sense ids and article keys, titles and match accuracy.

```rust
let r = reference::parse("JHN 3:16")?[0];
let rows = shelf.bible("en_ult")?.study_at(
    &r, &shelf.bible("ugnt")?, &shelf.notes("ubs_gnt")?,
    &shelf.notes("en_twl")?, &shelf.notes("en_tw")?,
)?;
```

[The Shelf example](prep/examples/words.rs) reads the folders above under
`DATA`. Run it with `cargo run --release -p tiffin-prep --example words -- DATA "JHN 3:16; GEN 1:1"`.
The same calls work on a Library. The original work by unfoldingWord is
available from [ULT](https://www.unfoldingword.org/ult),
[UGNT](https://www.unfoldingword.org/ugnt), [UHB](https://www.unfoldingword.org/uhb)
and [Translation Words](https://www.unfoldingword.org/utw) (CC BY-SA 4.0).
The demo joins their USFM and TSV to WA articles and UBS senses as described above.

### Critical apparatus

At John 1:18, which editions read “God” and which read “Son”? Install the
two current TAGNT text files together in one folder and the four TAHOT
files in another. Mixed folders are refused. A malformed annotation gives a
finding and leaves the word in place. Use the word rows from
[Translators Amalgamated OT+NT](https://github.com/STEPBible/STEPBible-Data/tree/5de0a47f35f0fc13dfe1430d104e5db8a4285f9c/Translators%20Amalgamated%20OT%2BNT).

```sh
tiffin-prep lib.sqlite tagnt/ --id tagnt
tiffin-prep lib.sqlite tahot/ --id tahot
```

```rust
let bible = library.bible("tagnt")?;
let john = reference::parse("JHN 1:18")?[0];
let sites = bible.variants_at(&john)?;                    // words 5 and 7
let site = bible.variants_at_word(john.book, 1, 18, 7)?; // sites[1].apparatus
```

```text
Jhn.1.18#05=ko      ὁ       Tyn TR Byz
Jhn.1.18#07=N(K)O   θεὸς    NA28 NA27 SBL WH Treg
                     υἱός    Tyn TR Byz
Gen.9.21#07=Q(K)    אָהֳלֽוֹ   Q   Qere, read
                     אָהֳלֹה   K   Ketiv, written
                     אָהֳלֹֽה  L   Leningrad spelling
```

The Shelf takes `tiffin_prep::amalgamated(&source)?.unwrap().bible` through
`add` and has the same two reads. Word numbers are one-based `Word.seq`
in the amalgamation. `Apparatus.source` keeps STEP's address because its
numbers can restart within a verse or indicate inserted words like
`Gen.4.8#0501=X`. A word without a recorded difference returns `None`.

Each `Reading` has a kind (base, variant or spelling), text and the supporting
edition or witness codes. TAGNT marks some words by presence in a subset of
editions alone. A suffix like `TR»1` marks displacement in that edition.
TAHOT also uses codes for editorial decisions, including `R` for restorations
and `X` for Hebrew reconstructed from Greek. Empty Qere readings retain a
word slot and give a step-word finding (14 in TAHOT). Empty slots are
skipped in quote matching. The first reading is always the base, even
when it has no listed witnesses. The API reports the support STEP gives and leaves unlisted
witnesses unspecified.

```sql
SELECT json_extract(w.value, '$.apparatus.readings')
FROM tiffin_verse_words AS v, json_each(v.words) AS w
WHERE v.resource = 'tagnt' AND v.book = 'JHN' AND v.chapter = 1
  AND v.verse = 18 AND json_extract(w.value, '$.seq') = 7;
```

The `x-apparatus` attribute on a USFM `\w` carries the readings. The word
index covers the displayed forms, lemmas and Strong's keys. Alternate
readings stay out of reader text and search. TAGNT takes 4.34 MB and TAHOT
10.87 MB after VACUUM. The attributes add 246 KB and 79 KB respectively
to compressed chapters.

A new alignment could target these books by their own word order. Keep
UGNT/UHB for ULT. With STEP supplying the order, 83.6% of NT and 97.1% of
OT twl quotes match ULT exactly. The amalgamation includes words absent
from individual editions, and spelling and word boundaries differ.

Source and attribution: Tyndale House, Cambridge and
[STEPBible.org](https://STEPBible.github.io/STEPBible-Data/), [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/).
The conversion selects the first Greek lemma and Hebrew root, normalizes
word punctuation, uses word joiners for Hebrew morpheme divisions, and
omits translations, transliterations and explanatory notes. The resource
row records the credit, licence, source and adaptation.

### The tables

```text
contents      resource, sort, chapter, place (0 intro, 1 chapter intro, 2 title or verse), verse, notes
notes         resource, book, sort, size (the converted book, as checked, is in chunks, part 'notes')
items         item, resource, book, scope (intro | chapter | title | verse), chapter, verse,
              to_chapter, to_verse, id, quote, occurrence, support, heading,
              body_start, body_end, fields (JSON)
note_text     FTS5, contentless: each item's heading and notes::text(body); rowid is item
articles      article, resource, key, title, size, body (deflated USFM), fields (JSON)
article_text  FTS5, contentless: title and notes::text(body); rowid is article
article_refs  resource, article, kind (refs | further), book, chapter, verse, to_chapter, to_verse
word_links    resource, book, chapter, verse, seq, id, tags, quote, occurrence, article (a key)
word_text     FTS5, contentless, detail none: a verse's Strong's keys and lemma tokens; rowid is toc.id
lexemes       resource, strong (G2316, no suffix), lemma (fold_lemma/1 key), article (a key)
senses        key, resource, sense (the source's id), article, seq, code, part_of_speech,
              glosses (JSON), definition, domains (JSON)
sense_refs    key (a senses.key), place; WITHOUT ROWID, primary key (key, place)
```

`items` is `notes::items` over the book: offsets are the stored book's. `fields` is a JSON object for
what the source had and the vocabulary doesn't: uW's `Tags`
(`{"Tags":"keyterm"}`), Tyndale's `typename` (`{"typename":"StudyNote"}`), and
a TSV's columns after a known header, by name in file order
(`{"MaculaIds":"n43001001001","Status":"draft"}`). Only the note text is searched.
tiffin is the only writer, so it fills the FTS5 indexes itself, a row per
item, rather than by trigger.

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

### An older library

`Library::open` on a schema 1 or 2 file rebuilds it as schema 3: every
resource's stored books and files become a container again and install as on
day one, and a schema 2 notes resource's checked books, fields and articles
install again as parts, all in one transaction, then one VACUUM switches the
file to incremental auto-vacuum (WA tN: 45.2 → 22.8 MB in 2.4 s). Everything derived (toc, items, the FTS5 indexes, article refs)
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
