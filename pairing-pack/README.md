# pairing-pack

The alignment pack (`.word-alignment`): one binary file per text pair and model version, the word links
between them in BCV order behind a small index, read lazily by address, plus the overlay a host
writes its vetting into. The server's aligner job (`word_aligner/`) writes packs with
`pairing-pack-build` (`pairing-pack/gen`); the device reads them and edits on top. It depends on
`mise` alone.

```text
pairing-pack/src/        tokenize, verse_hash, write, Reader/Index, validate; the write side
                         (edit.rs): Overlay, read_overlaid, compact, replace_chapter
pairing-pack/gen/        pairing-pack-build: an .align file + its corpus -> a pack
pairing-pack/tests/      a hand-made pack through every source and the validator; overlays,
                         stale edits, compact, replace_chapter
```

Ported from the pairing lab's `alignpack`. Left there: its wasm doorway and HTTP reader (galley's
doors replace them), the review viewer, and the ULB round-trip and write-side examples, which read
the lab's ULB alignment and corpus; the numbers below were measured there.

## API

```rust
tokenize(text) -> Tokens { spans: Vec<u16>, words: Vec<String> }   // one verse
verse_hash(&words) -> [u8; 8]                                      // pairing-align/1
write(&Meta, rows) -> Vec<u8>                                      // sorts rows into BCV order
Reader::open(source) -> Reader         // reads header + index only
reader.read("MAT 1:3 w4") -> Answer { rows, bytes_read }
Index::parse(head) / index.range(&addr) / index.decode(&addr, bytes)   // the same, for async sources
validate(&pack, Option<&Texts>, &[Recipe]) -> Report { errors, verses, links }
SourceId { word, morpheme, implied }   // a link's source: MACULA's xml:id in the verse; "3", "3.1", "3.1h"

// the write path (below)
pack_id(&pack) -> [u8; 16]                      // SHA-256 of the 64-byte header, first 16
Overlay::new(OverlayMeta) / ::parse(&bytes) / .to_bytes() / ::record_bytes(&edit)
overlay.push(edit) / .latest() / .get(verse) / .folded()
Overlay::from_pairing_align(text) / overlay.to_pairing_align(exported)   // feature "pairing-align"
reader.read_overlaid("MAT 1", &overlay) -> Overlaid { rows, edited, stale, bytes_read }
index.decode_overlaid(&addr, bytes, &overlay)   // the same, for async sources
merge(&row, &edit) -> Row;  fresh(&row, &edit) -> bool
compact(&pack, &overlay) -> Compacted { pack, merged, stale, orphans }
replace_chapter(&pack, "MAT 5", rows) -> Vec<u8>
```

`pairing-pack-build <corpus prefix> <file.align> <out.word-alignment> <recipe pack>...` packs an `.align` file
against its corpus (`.keys`, `.trg`, `.srctext` else `.src`, split on single spaces), every link `p`,
each source token named by its MACULA id (from `<corpus>.srcids` when present, else the recipe pack's
tokens of the verse by position), validated against the texts and the recipe packs before it is written.

- **`tokenize`** is `mise`'s `words/1` (`mise::words::for_each_word`, each scalar folded with
  `mise::words::fold`), the rule every kitchen crate splits by. It replaced the lab's UAX #29 rule
  (`uax29-lab/0`), and every verse hash changed with it; `WORDS_VERSION` is stored in the pack. `spans` is flat `(gap, len)` pairs in UTF-16
  code units (gap from the previous word's end), so a page slices with `text.slice()`.
- **Addresses:** `MAT` (book), `MAT 1` (chapter), `MAT 1:3` (verse), `MAT 1:3 w4` (the links touching
  the verse's 4th **target** word; 1-based in the address, 0-based in links, so `w4` is index 3).
- **Sources** (`Source` trait): `MemSource` (bytes), `FileSource` (seek + read), `FnSource` (a
  caller's synchronous range fetcher: an OPFS sync handle in a worker, a JS callback). An async
  source (HTTP Range) can't sit behind a sync trait, so the reader's two steps are public: plan with
  `Index::range`, fetch, `Index::decode`. No network code is in Rust.
- **`validate`** checks magic, schema, the index checksum, that the index ranges are ordered and tile
  the body exactly, the body checksum, every row's encoding (statuses, verse order, rows filling their
  chapter, no duplicate links); when given the texts, both verse hashes and every target index
  against the verse's word count; when given the recipe packs, that every source word is a token of
  its verse (`Recipe::find`).

## Format (schema 1)

All integers little-endian; "varint" is unsigned LEB128.

### Header (64 bytes, fixed)

| offset | size | field |
|---:|---:|---|
| 0 | 4 | magic `ALPK` |
| 4 | 2 | schema version (u16) = 1; 0 keyed sources by the lab's PSRC0001 position |
| 6 | 2 | generation (u16): 0 for a fresh write, one more per `compact` / `replace_chapter` (was reserved 0, so older packs read as generation 0) |
| 8 | 4 | index length in bytes (u32) |
| 12 | 4 | body length in bytes (u32) |
| 16 | 16 | first 16 bytes of SHA-256 of the index |
| 32 | 32 | SHA-256 of the body |

A reader fetches these 64 bytes, then the index (`64 .. 64 + index length`). The body starts right
after the index.

### Index

| field | encoding |
|---|---|
| source words version | u8 length + UTF-8: `macula/1` (sources are MACULA `xml:id`s) |
| target words version | u8 length + UTF-8 (`words/1`) |
| model version | u8 length + UTF-8 |
| versification | u8 length + UTF-8 |
| book count | varint |
| per book | 3-byte book code, varint chapter count, then per chapter: varint chapter number, varint verse count, varint chapter length in bytes |
| parent | 16 bytes, only when generation ≥ 1: the `pack_id` of the pack this one was built from |

Books in canonical order (`mise::books::canonical_rank`), chapters ascending. Chapter byte ranges are
cumulative from the body's start, so the index is about 5 bytes a chapter.

### Body: one row per verse, BCV order, chapter after chapter

| field | encoding |
|---|---|
| verse number | varint (book and chapter come from the index) |
| source hash | 8 bytes: first 8 of SHA-256 over the source words joined by U+001F |
| target hash | 8 bytes, same rule over the target words |
| entry count | varint |
| per entry | tag byte, then [target index varint unless `x`], then [confidence byte if flagged] |

A source word is its MACULA `xml:id` within the verse: `n40001001003` is word 3; `o010010050031` is
word 3, morpheme 1, and `o010010050031ה` the article that morpheme implies. Greek words have no
morpheme. These ids are MACULA's own and stable across its releases and recipe's, where a token's
position is not. In rows the source is delta-coded as one number, the **source key**: the word in a
Greek book (Matthew on in the spec's order); in a Hebrew book (Genesis–Malachi)
`word << 4 | morpheme << 1 | implied`, so a word's morphemes sit 2 apart, the next word about 16 on,
and most deltas fit the tag. (A separate morpheme byte per link made the WLC→BSB pack 2.28 MB; the key
makes it 1.67 MB, 0.7% over schema 0.)

Entries are sorted by (source key, target index). The tag byte:

| bits | meaning |
|---|---|
| 0–1 | status: 0 `p` proposed, 1 `v` vetted, 2 `x` source word vetted as linking to nothing, 3 `-` cleared (overlays only; a pack refuses it) |
| 2 | confidence present |
| 3–7 | source key minus the previous entry's, from 0 (0–30; 31 = escape, a varint of the remainder follows) |

Confidence is `round(p × 255)`, read back as `q / 255` (error at most 1/510 = 0.00196). Absent is the
flag bit, not a reserved value, so all 256 codes are probabilities. An `x` entry has no target and no
confidence.

## Numbers: the ULB round trip (measured in the lab)

Schema 1, `pairing-pack-build` with the recipe packs, every link read back equal (source id, target,
confidence) in every verse:

| pack | verses | links | schema 0 | schema 1 |
|---|---:|---:|---:|---:|
| ULB, head (NT) | 7,938 | 193,349 | 724,234 B | 724,199 B |
| WLC → BSB, multi-train head (OT, no confidences) | 23,205 | 619,340 | 1,660,456 B | 1,671,785 B |
| Telugu job, 100 verses | 100 | 1,269 | 5,745 B | 5,744 B |

The schema 0 sizes below are from the lab.

The lab's ULB head alignment (`ulb-acc.binaryalign-clean-bsb-acc.align`, probabilities on every link;
7,938 verses, 193,349 links), its `ulb` example, CPU only:

| | bytes |
|---|---:|
| text `.align` file | 2,320,365 |
| text, gzip -9 | 627,162 |
| **pack** | **724,234** (31% of the text) |
| pack, gzip -9 | 423,248 (18%) |
| head (64 header + 1,239 index; 27 books, 260 chapters) | 1,303 |

Where the pack's bytes go: verse hashes 127 KB (16 per verse), and three bytes a link (tag, target,
confidence) 580 KB, the rest verse numbers and counts. Without confidences it would be about 530 KB.

- **Round trip:** every link equal (source, target, status) in every verse; largest confidence error
  0.00196, the quantisation bound. 431 links (0.2%) change band across the viewer's 0.99 or 0.5 cuts
  after quantising (all at the edge, e.g. 0.9900 → 252/255 = 0.988).
- **tokenize** over the raw ULB verse text (through onion, as the lab built `ulb.trg`) gives exactly
  `ulb.trg`'s words in 7,938 of 7,938 verses, so the pack's target hashes are reproducible from the
  text; 54 ms for the NT.
- **Hashes** equal the viewer's `sha16` rule (`align.js`) on the verses checked in `test/node.mjs`.
- **Reads** from a file, release build, per query:

| query | time | bytes read (mean / median / max) |
|---|---:|---|
| open (header + index) | 43 µs | 1,303 |
| verse `MAT 1:3` | 9 µs | 3,301 / 3,102 / 6,588 (its chapter) |
| word `MAT 1:3 w1` | 9 µs | same as the verse |
| chapter `MAT 1` | 10 µs | 2,781 / 2,508 / 6,588 |
| book `MAT` | 205 µs | 26,775 / 9,717 / 102,561 |

  write 9 ms, validate with texts 30 ms. `viewer/pack.html` opens the pack over HTTP Range and shows
  MAT 1 for 3,352 bytes fetched (head 1,303 + chapter 2,049).
- **wasm:** 236,356 B (89,942 gzipped), `wasm-pack --release` (2026-12-08). The same toolchain
  builds the UAX #29 version at 200,602 B (83,913 gzipped): words/1's pinned class table costs 6 KB
  gzipped more than UAX #29's tables. (The spike's 110,393 B was an older toolchain.)

## Decisions the spike had to make

1. **The source side needs its own words version.** The pack's source hash is over `ulb.srctext`'s
   Greek surface words (unfolded, accented), not over `tokenize`, so the index stores two splitter
   tags: source and target.
2. **A chapter is the finest fetch.** No per-verse offsets in the index: a verse read fetches its
   chapter (3.3 KB on average) and filters. Per-verse offsets would cost ~16 KB of index for one
   saved round trip of a few KB; not worth it over HTTP.
3. **`wN` names a target word**, 1-based; links are 0-based.
4. **Fixed 64-byte header** carrying the index length, so a remote reader opens in two requests
   without guessing. Both the index and the body are checksummed (the index with 16 bytes of SHA-256).
5. **Confidence absent is a flag bit**, so 0–255 are all probabilities; linear quantisation. UI
   thresholds near 0.99 should be stated as codes (`q ≥ 253`) or the cut moves for 0.2% of links.
6. **`x` (vetted none) is an entry with no target**, in the same sorted list as links.
7. **Async sources use plan/fetch/decode**, not the `Source` trait: Rust stays sync and network-free.
8. **Rows carry no book or chapter**: the index gives them, which is part of why the index is required
   to decode the body.

`align(a, b)` is a documented TODO (`src/align.rs`): Model 2 needs tables trained over a corpus, which
has no artifact format yet, and the `pairing` crate has its own tokenizer until `words/1` lands.

## The write path

A pack is never edited in place. Edits sit in an **overlay** over it; reads go through the overlay; when
the edits should become the pack, **`compact`** writes a new pack. A device that saves whole chapters
(Sefer) calls **`replace_chapter`**. All three share one writer (`assemble`), which `write` uses too.

### An edit

One verse: its source and target hashes when the edit was made, and entries for the source words it
touches, in the pack's row encoding. Every entry for a source word replaces that word's pack links
whole, which is the editor's per-word override (`viewer/align.js`):

| entry | meaning |
|---|---|
| `[s, t, "v"]` | vetted link |
| `[s, t, "p", c?]` | provisional link (an agent's), confidence as the pack's byte |
| `[s, null, "x"]` | vetted as linking to nothing |
| `[s, null, "-"]` | cleared: the word's links removed, not vetted |

Removing one link of a word is an edit listing the word's other links; removing all of them is `-`.
Words the edit does not name keep the pack's links. A word with `x` or `-` has no other entry, and no
link appears twice (`push` and `parse` refuse both).

### The overlay file (`ALOV`, schema 1)

| field | encoding |
|---|---|
| magic | `ALOV` |
| schema | u16 = 1 (rows as pack schema 1) |
| flags | u16; bit 0: a base pack id follows |
| base | 16 bytes when flagged: the `pack_id` the edits were made over (a hint; the hashes decide) |
| corpus, source, target | u8 length + UTF-8 each (the `pairing-align/1` header fields) |
| records | to the end: varint length, then book code (3 bytes), varint chapter, then one pack row (verse varint, both hashes, entries) |

**Append-only, last write wins per verse.** A device appends one record per save (`record_bytes`, ~25–35
bytes for a few links); reading folds the log so the last record for a verse is the edit in force, and a
record with no entries withdraws the verse's edit. `folded()` drops the superseded records; `compact`
reads only the edits in force. A whole-verse record rather than per-link deltas keeps the fold trivial and
matches what the editor saves (one localStorage entry per verse).

### `pairing-align/1`

`Overlay::from_pairing_align` / `to_pairing_align` (and `pairing-align.ts`) map the editor's export to an
overlay and back: `links` are the `v` and `p` entries, `none` the `x` entries, the header's corpus, source and
target go into the overlay's header. A source word is its `SourceId` as a string (`"3"`, `"3.1"`,
`"3.1h"`), a target word its 0-based index; `/0` gave the lab's source position as a number. Export, overlay bytes, export again gives the same text (tested). Two
things do not carry over: a `p` confidence becomes its byte (0.93 → 237/255 = 0.9294…), and `-` has no
spelling in `pairing-align/1`, so an export leaves cleared words out, as the editor's export does.

### Reading through an overlay

`read_overlaid(address, &overlay)` reads as `read` does and applies each verse's edit when the edit's
hashes equal the pack row's: `merge` gives every named word the edit's entries (a cleared word, none) and
keeps the row's hashes. An edit whose hashes differ was made over other words (the text changed and the
pack was rebuilt): the pack's row comes back unchanged and the verse is listed in `stale`. Verses edited
are listed in `edited`. A `wN` address filters after the merge, so an edit that moves a link onto word N
shows. The caller still checks the row's hashes against its own text, as before.

### `compact` and `replace_chapter`

`compact(pack, overlay)` checks the pack whole (index and body checksums, length), merges every fresh
edit, copies the chapters without edits byte for byte, re-encodes the chapters with edits, and regenerates
the index and both checksums: the body shifts after the first changed chapter, so the whole index is
rewritten, which costs milliseconds. Stale edits and edits for verses the pack has no row for (`orphans`)
are left out and reported. The model and words versions stay; the generation goes up by one and the old
pack's id is recorded as the parent, so a pack says what it was built from. `compact` with edits that name
every linked word gives the same pack as `replace_chapter` with those rows (tested), and its body is
byte-identical to a fresh `write` of the merged rows (tested; the index differs only by the parent).

`replace_chapter(pack, "MAT 5", rows)` replaces one chapter's rows whole: every row must be in the chapter
(any order, no verse twice); a chapter the pack lacks is inserted in BCV order; no rows removes the
chapter. Every other chapter's bytes are unchanged (tested); only offsets move.

A server step would bake the editor's vetted links into the next pack the same way: import the
`pairing-align/0` exports into an overlay and `compact`.

### Numbers (measured in the lab: its `edit` example and wasm test)

| | |
|---|---|
| overlay vetting all of Matthew (1,068 verses, 25,171 links) | 74,951 B, 3.0 B a link (as `pairing-align/0`: 361,617 B) |
| one record (MAT 1:1, three entries) | 27 B |
| `read_overlaid("MAT 5")` with that overlay | 0.13 ms |
| `compact`, NT pack + Matthew vetted | 12.9 ms native, 12 ms wasm (Node); 724,234 → 699,079 B (vetted links carry no confidence byte) |
| `replace_chapter("MAT 5")` | 8.3 ms native, 12 ms wasm |
| wasm, release | 205,588 B (85,974 gzipped), was 110,393 (47,188): the writer, the overlay and their sorts become reachable; 270,147 (117,573) with the `pairing-align` feature |

Decisions the write path had to make:

9. **The overlay's unit is a verse, last write wins**, append-only on disk. Per-word entries replace the
   word's links whole (the editor's override); `-` is the one status packs refuse.
10. **Stale is judged against the pack row**, not the caller's text: an edit applies when it was made
    over the words the pack was built over. The caller checks the row against its own text as before.
11. **Lineage lives in the old reserved header bytes** (generation) and at the index's end (parent, from
    generation 1), so schema 0 readers of generation-0 packs are unaffected and no header byte moved.
12. **One writer.** `write`, `compact` and `replace_chapter` assemble from encoded chapters; untouched
    chapters are copied as bytes, never decoded and re-encoded.
