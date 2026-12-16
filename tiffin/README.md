# tiffin

One API over the resources bento can read. You give it a container, ask with
the keys you already have, and get back typed answers that say where in the
source they came from.

```text
bento   what's in the box, where    manifests, ingredients, file ↔ address
tiffin  what it says                passages, notes, entries, caps
```

Not built yet. This README is the API we're aiming for. The Bible half is
settled; Notes and Glossary are still open.

## Bibles: a passage, by example

A Gospel harmony asks for the temptation in three books of one Bible:

```rust
let asv = tiffin::open(Source::Zip(path), Some(sha))?;      // bento sniffs inside
let harmony = asv.passage_str("MAT 4:1-11; MRK 1:12-13; LUK 4:1-13")?;

for piece in &harmony.pieces {                 // one per reference, in order
    match &piece.found {
        Found::Whole => {}
        Found::Partial { missing } => {}       // e.g. versification differs
        Found::NoBook { book } => continue,    // the app words "This Bible has no Mark"
        Found::NoChapter { chapter } => continue,
    }
    piece.span();          // raw bytes + Source::File(path) + hash: splice it yourself
    piece.usfm();          // standalone: an open \q1 is reopened at the start
    piece.text(Filter::verse_text());
    piece.blocks(Show { headings: false, notes: false, ..Show::default() });
    piece.alignments();    // these words ↔ those words in ugnt@0.34
    piece.html();
    piece.usj();
    piece.cst();           // editors: Rust, or wasm through the dish
}
```

```text
"MAT 4:1-11; LUK 4:1-13"     → 2 pieces, Whole, Whole
"MAT 4:1-11; MRK 99:1"       → 2 pieces, Whole, NoChapter { 99 }
"MAT 4:1-11; TOB 1:1"        → 2 pieces, Whole, NoBook { TOB }
"Mt 4"                       → Err: parse is the machine spelling; send it through cite first
```

`passage(&[Reference])` takes `reference::parse`'s output; `passage_str` parses
for you. `Found` holds only data, so each app supplies its own words in its own
language.

### The ladder

Each rung is built from the one below. Pick the highest one that does the job.

```text
span     the source bytes, unfiltered      editing (you write the file; tiffin never does)
usfm     the span made standalone          export, paste, agents
cst      onion's tree, clipped             editors that need exact bytes (Sefer, Grammateus)
blocks   typed, render-ready, serde        readers, popovers, non-HTML renderers
html     a fragment                        the web's happy path
text     through mask                      search, checks, plain display
usj      the standard tree for the span    anyone who wants the standard
```

Pieces read from a zip or an installed resource are read-only. A piece read
from a file says which file, so an editor can splice its span.

### Where a piece starts and ends

This is onion's resolve rule, not tiffin's (`onion/src/resolve.md`). A piece
widens back only over openers directly before its first `\v`, never to the
start of a paragraph:

```text
\v 3 c\n\s1 Head\n\p\n\v 4 d     4:4 starts at \s1; 4:3 ends before it
\p \v 1 a \v 2 b                 1:2 starts at \v 2; para = \p (reopened by usfm, continued in blocks)
\c 3\n\d A psalm\n\q1 \v 1       3:1 starts at \q1; the title is verse 0's
```

A chapter written as one paragraph never pulls earlier verses in.

### Caps: what this resource can answer

Worked out once, when the resource is opened.

```text
caps.words           None | Tagged { lemma, strong: Plain | Extended, morph: scheme }
                     | Aligned { to: ugnt@0.34 }
caps.versification   scheme + confidence, from canon's sniff
caps.parts           footnotes, cross refs, headings, figures: what Show can hide
```

```rust
show_morph_toggle(caps.words.has_morph());
let lexicon = glossaries.iter().find(|g| caps.words.keys().overlaps(g.keys()));
let direct = caps.versification == other.caps().versification;  // else map first
```

## What lives where

```text
onion     resolve (spans, opening, the open para), blocks, html, usj, mask
bento     the container: kind, flavor type, ingredients, file ↔ address
reference parse / cite: the references you pass in
canon     versification sniff
tiffin    open, passage, pieces, Found, caps; Notes and Glossary readers
app       which resources to offer (a registry, a hosted list): not tiffin
```

tiffin has no network and no install folders. You hand it a folder, a zip, a
file or bytes, and optionally the sha you expect.

## Still open

- **Notes** (tN, tQ, commentaries; keyed by address): `at`, `in`, `search`,
  and the reverse `linking_to`.
- **Glossary** (tW, Strong's lexicons; keyed by term): key kinds `Strong`
  (plain or extended), `Lemma` and `Term`; `lookup`, `by_strong`, `by_lemma`;
  `at(address)` for tW's occurrences.
- **Articles** (tA, front matter).
- `open`'s return type across all of these.
