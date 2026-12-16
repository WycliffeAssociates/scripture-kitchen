# The JS doorway

```js
import { Galley } from "usfm-galley";
import { FindingsSnapshot } from "usfm-galley/sous-reader";
import { Census } from "usfm-galley/toc-reader";

const galley = new Galley();                            // one opaque handle

galley.update("books/MRK.usfm", text);                  // whole book → "MRK"
galley.updateReference("ref/en_ult/GEN.usfm", ult);     // lengths only, no text
galley.updateReference("ref/en_ult/RUT.usfm", ult, { keepText: true });  // …and searchable

const census = Census.open(galley.tocAll());            // every book's chapters and verses
const snap = FindingsSnapshot.open(galley.publish());   // one complete snapshot
snap.findingsFor("books/MRK.usfm");                     // by id, via the string table
snap.patterns();                                        // what each row means

const settings = galley.config();                          // a copy
settings.casing = false;
galley.setConfig(settings);                                // re-judge, no re-map

galley.remove("books/MRK.usfm");
galley.residentBytes();                                 // Pantry + caches
```

Find runs over the retained projection, and answers in one buffer:

```js
galley.find("books/MRK.usfm", "wept. Then", { caseSensitive: true });  // one book
galley.findAll("God", { wholeWord: true, limit: 200 });                // every target
galley.findAll("God", { wholeWord: true, limit: 200, scope: "all" });  // and the sources
```

Resolve answers where an address is in one book's text:

```js
const verse = { kind: "verses", from: { chapter: 1, verse: 2 }, to: { chapter: 1, verse: 2 } };
galley.resolve("books/LUK.usfm", verse, { utf16: true });
//   { found: { from, to, opening, covers, coarser, para? } }
//       opening..to is what a multibuffer clips; para: the marker open at a mid-paragraph start
//   { missing: "intro" | "chapter" | "verse", within? }
//       within: the chapter a missing verse would be in
//   { ambiguous: [{ from, to, opening, para? }, …] }
//       two `\c 3`, or two anchors for one verse
```

## Options are objects, and they are checked

Every door that takes options takes ONE object, last, and every such object is
a declared TypeScript interface in the `.d.ts` — `ParseOptions`,
`ParseTextOptions`, `TocOptions`, `CensusOptions`, `FindOptions`,
`MaskOptions`, `MaskTextOptions`, `OverlayOptions`, `UpdateOptions`,
`ReferenceOptions`, `ResolveOptions`, `ResolveTextOptions`, `LexOptions`,
`GalleyOptions`. No door takes a
positional boolean or a trailing optional flag. A typed caller's misspelling
is a compile error; an untyped caller's is a throw at the wall naming the key,
because an unknown key is refused rather than read as `false`:

```js
galley.parseText(text, { tco: true });   // throws: parseText: unknown option "tco"; expected diagnostics, toc or utf16
galley.toc(id, { utf16: 1 });            // throws: toc: utf16 must be a boolean
galley.parseText(text);                  // every option its default
```

## Two doors, one engine: by id, or by text

The onion products are on the same handle and read the same warm chunks. The
ID doors run off the RETAINED copy — nothing crosses the wall but the id:

```js
deserialize(galley.parse("books/MRK.usfm", { diagnostics: true, toc: true }));  // the plated book
deserialize(galley.lint("books/MRK.usfm"));                     // diagnostics alone
galley.verseText("books/MRK.usfm");                             // off the retained mask
```

Use the TEXT doors for text the host has not registered — a preview pane, a
file not yet in the project:

```js
deserialize(galley.parseText(text, { diagnostics: true, toc: true, utf16: true }));
galley.verseTextOf(text);
galley.structureTextOf(text);                 // no book retains a structure mask
galley.maskOf(text, { recipe: "structure" }); // and the map of the same cut
galley.resolveOf(text, verse, { utf16: true }); // where an address is, every kind
```

The chunk cache keys on CONTENT, so a text door over a registered book's own
bytes hits the same products; what it costs is the string crossing the wall.

`lint` is not a door onion itself has: a lint report crosses as the
`diagnostics` section of a parse buffer, so `lint(id)` is `parse(id,
{ diagnostics: true })` and `reader.ts` reads it the same way.

A book that retains no text refuses the text-needing doors by name rather than
answering from nothing — `updateReference` registers `ProductsOnly` unless the
host asks otherwise, so:

```js
galley.lint("ref/RUT.usfm");        // throws: book ref/RUT.usfm retains no text
galley.verseText("ref/RUT.usfm");   // throws: retains no verse-text projection
galley.parse("books/NUM.usfm", …);  // throws: no book is registered as books/NUM.usfm
```

## A searchable source: `updateReference(id, text, { keepText })`

`keepText` — omitted is `false` — makes a reference keep its text AND
build the projection a target builds, so every door above answers on it and
`find` can search it. It costs what a target costs minus the resident analysis
(`pantry.md`: 7.29 MB per Bible against 1.17 MB of lengths alone), so it is the
host's call per source, not a default:

```js
galley.updateReference("ref/RUT.usfm", ult, { keepText: true });
galley.find("ref/RUT.usfm", "Naomi", { caseSensitive: true });   // the source, searched
galley.verseText("ref/RUT.usfm");                       // and its projection
```

Re-sending a reference with a different `keepText` is a real update, not a
no-op: `Retain` is part of what the Pantry serves a book from, the same way
`SourceLanes` is.

## Each book's own custom markers: `{ customMarkers }`

A main text and its reference texts may come from projects whose `markers.ext`
lists differ. Each project's list is judged once into a `CustomMarkers`
object, and each book is registered with its own:

```js
const mine = customMarkersFromMarkersExt(myMarkersExt);
const theirs = customMarkers([{ name: "zfoo", category: "char" }]);

galley.update("books/MRK.usfm", text, { customMarkers: mine });
galley.updateReference("ref/MRK.usfm", refText, { keepText: true, customMarkers: theirs });
galley.resolveOf(refText, verse, { customMarkers: theirs });   // and parseText, maskOf,
galley.verseTextOf(refText, { customMarkers: theirs });        // structureTextOf
```

A registered book lexes by the list it was registered with until it is
registered again, and every id door on it (`parse`, `lint`, `mask`, `resolve`,
`find`, the overlay doors) answers by that list, so those doors take no
`customMarkers`, and the ones with an options object refuse it by name. Registering a book never re-derives
another's products: the chunk cache keys on the list's fingerprint as well as
the bytes, so the same text under two lists never shares a parse, and under
two equal lists it does. Registering a book again under a different list
re-derives that book alone.

A book registered without `customMarkers` lexes by the list
`setCustomMarkers` installed, and is re-derived when that list changes; a book
with its own list never is. `CustomMarkers` is plain data with nothing to
free: the same object serves any number of calls, every door checks its shape,
and equal lists resolve once and share one registry.

## Versification: `{ versification }`, `defineScheme`, `sniff`, `mapVerse`, `pairs`

A book declares the numbering it follows when it is registered. The declaration
outlives a re-registration of the same id; omit the key to leave it as it is.

```js
galley.update("books/RUT.usfm", text, { versification: "ulb" });      // a built-in scheme
galley.update("books/PSA.usfm", text, { versification: "followSource" });
galley.updateReference("ref/PSA.usfm", src, { versification: "rso" }); // …which this answers
galley.schemeOf("books/PSA.usfm");                                     // "rso"

galley.defineScheme("my-vrs", JSON.parse(mappingJson));  // Copenhagen format; then name it
```

A declared target with no source paired gets `chapter-ends-early` and
`verse-beyond-scheme` in its ordinary diagnostics (`lint`, `parse`): a chapter
missing its last verse, which no gap lint can see, and a verse past the
scheme's count. With a source paired, presence owns "missing" and "extra". An
undeclared book's bytes are exactly as before.

The rest answer objects (`SniffResult`, `MappedVerse`, `PairedVerses` in the
`.d.ts`):

```js
galley.sniff();                     // { best: "ulb", confidence: "decided", voted: 250, ranked, dissent, unmatched }
galley.mapVerse("eng", "org", "GEN 31:55");  // { moved: "GEN 32:1" }
galley.pairs("ulb", "org", "PSA");  // [{ here: ["PSA 3:0"], there: ["PSA 3:1"] }, …]
```

`sniff` is a suggestion for a book that declares nothing, and nothing applies
it: remapping a translator's numbering on a guess is the bad surprise.

When a target and its source both have a scheme and the two differ, sous
pairs them across the numberings (`presence.md`, "Across two numberings"): a
renumbered verse pairs with its counterpart, a merge or split is one unit, and
a missing verse is reported in the target's own numbering. Changing a
declaration re-pairs at the next `publish`. The overlay doors still pair
numbers as written.

## Dirty and rework

Two questions, two answers, and a `Fingerprint` is ~1 KB of chunk starts and
checksums with no text in it — the baseline user land keeps beside a file on
disk:

```js
const baseline = galley.fingerprint(diskText);      // a HANDLE: free() it
const current = galley.fingerprint(editorText);
baseline.differsFrom(current);                      // dirty — POSITIONAL
baseline.changedChunks(current);                    // rework — SET MEMBERSHIP
baseline.free();

galley.changedSinceUpdate("books/MRK.usfm", editorText);  // vs the retained copy
```

`changedChunks` and `changedSinceUpdate` answer one `Uint32Array` of `from,
to` byte pairs in the CANDIDATE text — the chunks a host would have to
re-derive. A chapter that only MOVED keeps its checksum, so it is dirty and
needs no rework. `changedSinceUpdate` answers `undefined` for an id that is
not registered, which is the question a host asks before registering it.

## Every onion door, on the same module

One import, both engines. These are `onion-wasm`'s own exports, under their own
names and signatures — the same shims its package ships, not wrappers:

```js
import { parse, mask, format, formatEdits, formatEditsIn, FormatOpts, Edits,
         diff, merge, mergeSplices, Splices, toByte, toUtf16, locate, attrs,
         attrResolve, book, setCustomMarkers, customMarkers,
         customMarkersFromMarkersExt, xxh3, xxh3Text } from "usfm-galley";
```

`galley`'s cdylib links the object those shims sit in — `galley::wasm::onion`
names one symbol out of it, and because `onion-wasm` is one module the rest
arrive with it. Without that reference the module would export `Galley` and
`SousSettings` and nothing else, silently: a cdylib keeps a dependency's exports only
where something wants them. `tests/sous_conformance.mjs` therefore asserts the
EXACT export list, not a subset, and prints it:

```text
exports (26): Edits Fingerprint FormatOpts Galley SousSettings Splices attrResolve
              attrs book customMarkers customMarkersFromMarkersExt diff format
              formatEdits formatEditsIn locate mask merge mergeSplices parse resolve
              setCustomMarkers toByte toUtf16 xxh3 xxh3Text
```

The doors cost 202 KB of `.wasm` (744,333 → 946,665 bytes, release, wasm-opt
`-O`), which is the engine's write path — the formatter, the differ, the
attribute interpreter — none of which the analysis path pulls in on its own.

A Rust caller across the wall reaches the same doors as
`usfm_galley::wasm::onion::to_utf16`, which is what `tests/wasm_wall.rs` runs.

**Anything onion can do at the wall, galley does too.** A door that lands only
on `onion-wasm` is unreachable from this module, which is the only build a host
vendoring one package gets. The pinned export list above is where that is
enforced.

## The engine's hash: `xxh3` and `xxh3Text`

```js
xxh3(bytes)        // Uint8Array → bigint: XXH3-64, seed 0
xxh3Text(text)     // the same over the string's UTF-8, no TextEncoder round trip
xxh3Text(text) === parse(text, …).sourceHash   // the value every dish header stamps
```

For a host's own keys: a file fetched over the network, or a chapter cut at a
TOC row and handed to `diff` only when its hash moved. It hashes exactly the
bytes given, so a CRLF file does not match its LF-normalized `sourceHash`;
hash the form you key on. It detects change and is not cryptographic, so it is
no defence against a file altered on purpose.

## User `\z` markers: `customMarkers`, `customMarkersFromMarkersExt`, `setCustomMarkers`

```js
const mine = customMarkersFromMarkersExt(fileText);
// → { markers: [{ name: "zmyf", category: "footnote" }],
//     relaxZPrefix: false,
//     malformed: [{ name: "bad", reason: "name does not start with z", line: 4 }] }
for (const { line, name, reason } of mine.malformed) show(line, name, reason);
setCustomMarkers(mine);                          // installs mine.markers
setCustomMarkers(customMarkers([]));             // clears

// Legacy markup a host cannot change: en_ulb's chunk marker as a bare point.
setCustomMarkers(customMarkers([{ name: "s5", category: "standalone" }], { relaxZPrefix: true }));
//   \p \v 1 a \s5 \v 3 b   → one paragraph; no unknown-marker, no missing-paragraph
```

A user marker is a spec marker the table has not met, and the spec says which
one in one field. A registered `\zmyf` with `category: "footnote"` gets every
behaviour `\f` has — the caller payload, the note scope, the closing rule, the
lint contexts, the mask treatment, the export shape — because the engine
resolves it to the row that category behaves as. Unregistered, a `\z` marker
is what it has always been: row 0, and `unknown-marker`.

Judging and installing are separate doors. Reading a file INSTALLS NOTHING, so
a host can show what it found first, and a host whose markers come from a
`custom.sty` or from its own UI hands `customMarkers` the list directly. An
entry is `{ name, category, description?, attributes? }`; `category` is one of
the spec's nineteen words, the `CustomMarkerCategory` union. `description` and
`attributes` come through from `markers.ext` for a host to show; lexing never
reads them.

**`standalone` is the spec's "bare milestone with no attributes or
delimiter"**: it opens nothing, closes nothing, carries no text and is never
closed, so the paragraph around it stays open. Exports write it as a
milestone under its own name (`<ms style="s5" />`, `{"type":"ms","marker":"s5"}`).

**`relaxZPrefix` admits legacy names** without the `z`, for markup a host
cannot change. Only a name onion's table resolves to nothing qualifies: `s5`
does (`\s` stops at level 4); `s1` or `p` comes back as a report, because a
legacy name can add a marker and never redefine one. A `markers.ext` file is
still `z`-only.

Reports are VALUES, never failures: one bad entry costs one entry and lands in
`malformed`. A file report carries the `line` it came from; a list report has
no `line` key at all, rather than a zero standing in for one. Only a list that
is not an array of `{ name, category }` strings, or an options value that is
not `{ relaxZPrefix?: boolean }`, throws. A door handed a `CustomMarkers`
object throws instead on any entry it would not keep, since `markers` holds
only kept entries.

**Installing re-derives every book registered without its own list**, on the
next door a resident `Galley` is asked through — the same bytes are a
different document once the rows change. Call it at composition, before the
first parse, not between edits. A book registered with `{ customMarkers }`
keeps its own list and is not touched; see "Each book's own custom markers"
above.

## The claim

The bytes `publish()` returns in JavaScript are the bytes
`Expediter::<Brigade>::publish` returns natively — the same publication, not an
equivalent one. Three tests hold that:

| where | what it drives | against |
| --- | --- | --- |
| `tests/sous_goldens.rs` | the native `Expediter` | `tests/goldens/sous/*.bin` |
| `tests/wasm_wall.rs` | the `Galley` handle, in Node | the same three files |
| `tests/sous_conformance.mjs` | `pkg-node` plus `galley/sous-reader.ts` | the same three files |

The fixtures under `tests/fixtures/sous/` are written so the published bytes
carry a row of every wire code — hygiene, convention, and length — so a wall
that silently dropped a lane could not pass.

## Runbook

```
cd galley
wasm-pack test --node --features wasm --test wasm_wall
wasm-pack build --target nodejs --release --out-dir pkg-node -- --features wasm
node tests/sous_conformance.mjs pkg-node [corpus-dir]
./build.sh                      # the two COMMITTED packages; galley/README.md
```

`--features` is a cargo argument, so it rides after `--` on `build` and before
it on `test`. With a corpus directory the last command also prints the
keystroke lifecycle — marshal, update, publish, read — step by step.

`cargo check --target wasm32-unknown-unknown -p usfm_galley --features wasm` is
the cheap gate; nothing on the publish path touches clocks, randomness, or
threads, and `rayon` is behind `parallel`, which a wasm build never asks for.

## The find buffer

`find` and `findAll` answer with one buffer and its strings. Both doors encode
the same layout (`galley::find::wire`), which is also what the native
`Expediter::find` returns, so a host that reads one reads both:

```js
import { Hits } from "usfm-galley/find-reader";

const hits = Hits.open(galley.findAll("God", { wholeWord: true, limit: 200 }));
for (let n = 0; n < hits.hitCount; n++) {
  const hit = hits.hit(n);
  hits.id(hit.bookIndex);                  // which book
  hit.projectedFrom, hit.projectedTo;      // what to highlight
  const pieces = hit.pieces();             // where an edit lands, one per piece
  hits.preview(n);                         // the result card's line
}
```

**Read it through the reader, never by hand.** `find-reader.ts` is GENERATED
from the same declaration the writer is (`galley/src/find/wire/schema.rs`), so
the two ends cannot disagree and no consumer learns a layout. `Hits.open`
validates the magic and the version and throws naming both — a consumer a
version behind fails at its first call instead of misreading a field. The
layout itself is in `galley/src/find/wire/mod.rs`; it is written down to be
reviewed, not to be implemented twice.

The reader is lazy where laziness pays: the hit rows are walked once at open,
because a hit's length is a value it carries, and the id and preview strings
are located only when something asks for one.

Every offset is **UTF-16** — the unit the editor's coordinates are already in,
the same choice `parse(text, { utf16: true })` makes.

Two coordinate spaces per hit, because they are not the same interval
(`find.md`): `projectedFrom..projectedTo` is in the projection — what a reader
sees and what a highlighter wants — and the source pieces are where an edit has
to land. **A hit crossing a masked gap comes back as one source range per
contiguous piece**, in order; the bytes between two pieces are exactly the
markup the projection dropped, and whether that markup survives a replacement
is the caller's decision to make, never Find's.

`bookIndex` indexes the buffer's own id table, which names every book searched
whether or not it matched — so `findAll`'s answer needs no second call, and a
hit's book cannot be misattributed by a corpus that changed in between.

Which books those are is `findAll`'s `scope` option:
`"targets"` (the default when omitted), `"references"`, or `"all"`, which
searches the targets and then the references. A reference registered without
`keepText` is in no scope — it retains nothing to search, so it is neither
searched nor listed. An unknown scope throws rather than falling back.

The preview is the projected text around the hit, ellipsed and trimmed for a
result card. It rides in the buffer because the projection is materialized for
the search and dropped with it: a host that wanted the same string afterwards
would have to mask the whole book again. Display text only — never read an
offset back out of it.

`limit` bounds hits across the whole call rather than per book; `0` (the
default) means no bound. `find` searches any registered book that retains text
and a projection — a target, or a reference registered with `keepText` — and
errors on one that retains neither, naming the argument that would fix it
(`reference ref/RUT.usfm retains no text; register it with keepText`), because
"no hits" would be a lie; `findAll` over an empty scope is an empty buffer, not
an error. The needle is a LITERAL — `caseSensitive` off is the simple lowercase
fold and `wholeWord` is the words rule restated in `find.md`; there is no
regex here and the `regex` crate is not a dependency.

## The mask map

`mask(id, opts?)` and `maskOf(text, opts?)` answer with the map the projection
is made of — which source spans it concatenates, in order:

```js
import { MaskMap } from "usfm-galley/mask-reader";

const map = MaskMap.open(galley.mask("books/MRK.usfm", { utf16: true }));
let reading = "";
for (let n = 0; n < map.rangeCount; n++) {
  const r = map.range(n);
  reading += source.slice(r.sourceFrom, r.sourceTo);   // === galley.verseText(id)
}
map.pieces(from, to);                    // a projected span, as source spans
```

```ts
interface MaskOptions {
  recipe?: "verseText" | "structure" | "text";   // default "verseText"
  utf16?: boolean;                               // default false
}
```

Each recipe is named for what SURVIVES it: `verseText` text inside verse
extents only, `structure` the paragraph/chapter/verse skeleton, `text` every
text byte anywhere with nothing removed — the cut a diff run's non-markup bytes
are in. `galley/src/mask.md` has the table.

**The projection is a pure concatenation** — nothing is inserted between two
ranges — so a host holding the source rebuilds the reading from the map alone
and maps a projected offset back to the byte an edit lands on. `\add
one\add*two` reads `onetwo`, and that is correct: `\add*` is a delimiter and
the space is the author's to write (`mask.md`).

`mask(id)` with every default is served off the retained projection with no cut
at all. `recipe: "structure"` and `recipe: "text"` cut the retained text, since
no book retains either projection; `maskOf` cuts the text handed in, and under `utf16`
builds a table over it. Over a registered book's own bytes the two doors write
the same buffer.

**Read it through the reader, never by hand.** `mask-reader.ts` is GENERATED
from the same declaration the writer is (`galley/src/mask/schema.rs`);
`MaskMap.open` validates the magic, the version, and that the row block fits
the count, and throws naming both versions. `starts` is not on the wire — the
reader builds the prefix sum in one pass at open — and `toSource` and `pieces`
ride along, `pieces` answering exactly what a find hit's `pieces()` carries.

`sourceLen` says which text the map was cut from, so a consumer whose copy has
moved on learns it before joining slices out of the wrong string;
`projectedLen` is its checksum after the join.

The scope is find's: a target, or a reference registered with `keepText`. One
that retains neither errors by name, naming the argument that would fix it
(`reference ref/RUT.usfm retains no text; register it with keepText`), and an
unknown id errors as `no book is registered as X`. An unknown recipe throws
naming the three that exist rather than falling back to any of them.

## The census buffer

What a project HOLDS, without a parse per book: `toc(id, { utf16? })` for one
registered book, `tocAll({ scope?, utf16? })` for every book of a scope in one
crossing — which is the call that belongs on a project's open.

```js
import { Census } from "usfm-galley/toc-reader";

const census = Census.open(galley.tocAll());       // "targets" by default
for (const book of census) {
  book.code;          // "GEN"
  book.id;            // the id it was registered under
  book.chapters;      // `\c` markers; `chapterCount` counts the front-matter row too
  book.verseCount;    // `\v` markers — NOT a verse count; see galley/src/toc.md
  const rows = book.chapterRows;
  rows.seek(1).number;    // 1
  rows.seek(1).anchors;   // 31
  rows.seek(1).lastVerse; // 31
  const verse = book.verseRows.seek(0);
  text.slice(verse.labelStart, verse.labelEnd);  // "1", "12a", "1,3,5" — as written
  book.membersOf(0);      // what it COVERS: [{ from, fromSegment, to, toSegment }]
}
```

A verse row's `first..last` is its HULL, and `membersOf(n)` is what it covers:
`\v 1,3,5` spans 1–5 and covers 1, 3 and 5; `\v 12a` covers the place `12a`
and not `12b`. Every label and segment is a SPAN into the book's text, never
copied text, in the buffer's offset space.

**Read it through the reader, never by hand.** `toc-reader.ts` is GENERATED
from the same declaration the writer is (`galley/src/toc/schema.rs`), so the
two ends cannot disagree and no consumer learns a layout. `Census.open`
validates the magic, the version and both row strides, and throws naming the
mismatch — a consumer a version behind fails at its first call instead of
misreading a field. The layout itself is in `galley/src/toc.md`; it is
documented to be reviewed, not to be implemented twice.

Nothing is derived by either door: a registered book's `Toc` is built by
`update` and pinned, so this reads resident state. Offsets are bytes unless
`utf16` asks otherwise, and a reference registered without `keepText` kept no
table to rebase through — it answers by name rather than handing back bytes
labelled as code units:

```js
galley.tocAll({ scope: "all", utf16: true });   // throws: ref/RUT.usfm retains no UTF-16 table;
                                                //         register it with keepText, or ask for byte offsets
```

The scope reaches further than `findAll`'s on purpose: every registered book
has a `Toc`, including a reference that kept no text, so every one of them is
listed.

## The overlay doors

Six methods on the handle, because they read the resident Pantry: `skeleton`,
`overlay`, `overlayText`, `overlayReport`, `targetNodeFor`, `sourceNodeFor`.
A target's block structure made equal to a declared source's — the shape a
verse-only Bible needs to be typeset against a source's paragraphing and
poetry. `galley/src/overlay.md` is the contract; this is the wire.

```js
galley.update("books/GEN.usfm", target);
galley.updateReference("ref/GEN.usfm", source, { keepText: true });   // a skeleton needs the text

const skeleton = galley.skeleton("ref/GEN.usfm");
//   { verses: [{ sid, from, to, textFrom, textTo }],
//     blocks: [{ sid, where: "leading" | "inside", ordinal, marker, from, to, end, empty }] }
//   from..to is a marker; a block's from..end is its paragraph (overlay.md, "A row's spans")

const edits = galley.overlay("books/GEN.usfm", "ref/GEN.usfm");
//   Edits — spans, lens, text: onion-wasm's own class, the shape a fix crosses in
const report = galley.overlayReport("books/GEN.usfm", "ref/GEN.usfm");
//   { inserted, removed, collapsed, unpaired }
galley.overlayText("books/GEN.usfm", "ref/GEN.usfm");   // the same edits, applied

const at = { sid: "GEN 2:23", where: "inside", ordinal: 1, marker: "q1" };
galley.sourceNodeFor("books/GEN.usfm", "ref/GEN.usfm", at);  // { found: SkeletonRow }
galley.targetNodeFor("books/GEN.usfm", "ref/GEN.usfm", at);  // { absent: true, insertAt, where }
```

An address is `{ sid, where, ordinal, marker }` and every field is required.
The position is the key; `marker` is the spelling that position held when the
address was taken, checked against the side the address came from. A position
that still exists but now spells something else THROWS (`… names q1 but the
node there is q2 — the address is stale`) instead of answering about a
different node.

Every door takes the same optional `OverlayOptions`, `{ markers?, scope?,
utf16? }`. An unknown key throws naming it, a wrong TYPE throws, and an
unknown marker name throws rather than filtering nothing.

**Edits, not the string, is the door a host wants.** `overlay` returns
`onion-wasm`'s own `Edits` — the class `formatEdits` answers with — so an
editor applies an overlay exactly as it applies a fix: through the document,
as ONE undo step. Highlighting falls out of the edits for free and scope is
natural. `overlayText` is for a caller that only needs the string.

`Edits` carries at most one edit per position: a pure insert landing where the
previous edit ends is folded into it. So whatever order an applier splices in,
first-to-last or last-to-first, `\b \q1` inserted before one verse lands as
`\b \q1`.

**The one difference is the unit.** `formatEdits` and `formatEditsIn` always
answer in UTF-16; `overlay` answers in BYTES unless `utf16` asks otherwise,
like every other door on the `Galley` handle. `Edits` itself names no unit —
its producer does. `spans` AND `lens` carry the unit that was asked for: `lens`
slices `text` at the offsets `spans` place, so a host that reads `text` as a
JS string under `utf16: true` gets lengths in code units too. Every insert an
overlay writes is ASCII today, where the two counts agree; the conversion is
there so that stays true of a marker that is not.

**Objects for the three read-only doors.** They answer structured rows on a
cold, modal-open path — the same kind of path onion-wasm already carries serde
for. `serde` and `serde_json` are galley dependencies behind the `wasm`
feature ONLY: `galley::overlay` computes plain Rust structs, `galley::wasm::
overlay` serializes them and hands JS the object (one `JSON.parse` inside the
door, `onion_wasm::object`), and the native crate links no serializer at all.
`sous-core` and `onion` stay serde-free. An array buffer later only if a
measurement asks for one.

An overlay is a suggestion applied on request, never a finding: nothing here
is on the publication path.

## The resolve door

`resolve(id, address, { utf16? })` is `onion::Toc::resolve` over the book's
retained text and pinned `Toc`; `onion/src/resolve.md` is the contract and
`testData/resolve/cases.json` the cases, whose `expect` is this door's answer in
bytes. `address` is Sefer's `Address` (`book`, `intro`, `chapters`, `verses`);
a `book` key on it is read past, because the book is the caller's to match.
Chapter numbers are whole numbers from 1 and verse numbers from 0 (a chapter's
`\d` title), and anything else throws naming the key, as does an unknown `kind`
or a segment that isn't one lowercase letter.

An object, like `targetNodeFor`: one small answer per call, on no bulk path, so it
needs no buffer or generated reader. Offsets are bytes unless `utf16` asks
otherwise. A reference registered without `keepText` still answers a book, an
intro or chapters from its `Toc`, in bytes (it kept no UTF-16 table, so
`utf16` throws as `toc` does). A verse needs the text for its segment letters,
so a verse address to such a reference is refused by name. A verse's span runs
from its `\v` to the next verse's tile; `opening` is the start of its own tile,
its `\p` and any heading above it, which the `Toc` walked when it was built.

`resolveOf(text, address, { utf16? })` is the same door over text the host
holds, so it needs no registration and answers every kind, verses included.
Over a registered book's exact text it answers what `resolve(id)` does.
The free `resolve(text, address, { utf16? })`, onion-wasm's door, answers
the same with no `Galley` at all.

## Places: `addressAt`, the reference doors, and SRS

Every place crosses as Sefer's `Address` with its `book` (`BookAddress`).

- `addressAt(id, offset, { utf16?, expect? })` / `addressAtOf(text, offset, opts)`: the
  place at a cursor, `resolve`'s inverse (`onion::Toc::address_at`): the
  introduction, a chapter's head, its title (verse 0), or the verse whose tile
  holds the offset, parts included.
- `places(id, { utf16?, expect? })` / `placesOf(text, opts)`: every place in
  the book in order (`Place[]`: `{ address, from, to, opening }`), the
  introduction, each chapter's head, each title and each verse's tile.
  `opening..to` tile the text and `from` is the place's own marker; anywhere
  inside a place, `addressAt` answers its `address` (`onion::Toc::places`).
  For stepping through excerpts, grouping hunks, and keying on a place.
  BSB Psalms' 2727 places cost about 4.5 ms by id, 3 ms of it the parse.
- `parseReference(text, { book? })`, `formatReference(address | addresses)`,
  `showReference(address, bookName, intro)`: the machine spelling (the
  Scripture Referencing Standard's basic reference, the `reference` crate),
  strict, with errors named and placed in UTF-16.
- `new Citations({ names, intro, books, peripherals })` and `.read(text, { grammar, held })`,
  `.booksMatching(text)`: what a person types, read leniently (Sefer's
  `citation.ts`, ported). No locale's names are linked: the host passes the
  names it has. `reference/fixtures/cite.json` is the shared cases.
  `booksMatching` offers the 66 and the deuterocanon, plus the peripherals and
  `\z` books listed in `books`, or everything under `peripherals: true`;
  `read` knows them all either way.
- `parseSrs(text)`, `srsLocate(id, ref, { utf16?, expect? })` / `srsLocateOf`,
  `srsAt(id, from, to, { utf16?, expect? })` / `srsAtOf`: the standard in full (`srs`
  crate), located in a text and spelled from a span (`galley/src/srs.rs`).

All answer objects, typed in the `.d.ts`, as every structured door does.

**A stale id.** An id door answers for whatever text was last registered
under the id. `expect` is the `sourceHash` the host believes it holds
(onion's `xxh3Text(text)`, a bigint; `galley.sourceHash(id)` reads the one
it holds), and `resolve`, `addressAt`, `places`, `srsLocate` and `srsAt`
refuse with "… is stale" when it holds other text. The id doors cost about
0.03 ms against 1–3 ms through the text, so a loop wants them, guarded.

An offset outside the text (`0..=len`, in UTF-16 units under `utf16`), a
fraction or NaN is refused with "outside the text"; `srsAt` also refuses
`from > to`.
`tests/reference_conformance.mjs` runs them from Node.

## SousSettings

`SousSettings` is every plain scalar of `JudgingConfig`, flat, with `pub` fields so
bindgen writes the accessors and JS assigns them by name. `config()` hands back
a copy of the current values; `setConfig` writes them into BOTH judging slots of
`Brigade`'s `((), JudgingConfig, JudgingConfig)`, as the CLI does, and leaves
every field that is not a knob at the value it had.

A host should not restate the fields. `sous-settings.ts`, generated from the
`settings!` table in `galley/src/sous/settings.rs`, is the typed list:
`SettingKey`, `SousSettingsValues`, `SOUS_SETTINGS` (check, kind, default,
bounds, group, label, one plain sentence each), `SousCheck`, `checkOf`, and
`fromSettings` / `toSettings`, which copy through the handle and free it. The
table also writes the struct and its conversions, one row per setting with its
path in `JudgingConfig`; `wasm` only adds the bindings.

A page builds one section per check:

```js
SOUS_SETTINGS.doubled.check                // "Doubled", the check's own switch
SOUS_SETTINGS.doubles_productive_bp.check  // "Doubled", a threshold under it
SOUS_SETTINGS.support_floor.check          // "general": several checks read it
checkOf("convention.Doubled")              // "Doubled": a finding links to its settings
checkOf("presence.Missing")                // "Presence", one check for the three kinds
checkOf("hygiene.C0Control")               // null: no setting tunes hygiene
```

`SOUS_SETTINGS` iterates check by check: the check's own switch, then its
sub-switches, then its thresholds; general last. The check is where the
setting lives in `JudgingConfig`, so it cannot disagree with what the judge
reads; `group` only says what kind of setting it is.

```js
const values = fromSettings(galley);
toSettings(galley, { ...values, doubled_separated: true });
```

The doubled channel has one switch per kind of gap; bare is on and separated
is off by default:

```js
settings.doubled_bare = false;       // `the the` no longer judged
settings.doubled_separated = true;   // `Moses, Moses` judged too
settings.doubled = false;            // the whole channel off
```

One book whose rate of a placement key breaks from the other books' median is
its own channel, with two dials:

```js
settings.book_rate_ratio = 5;        // five times the other books' median, not ten
settings.book_rate_min_bp = 500;     // and at least 5% of the glyph's uses in that book
settings.book_rate = false;          // the whole channel off
```

`settings.source_copy` is the one knob a `setConfig` cannot fully apply on its
own. It ships **off**, and a `Reference` registered while it was off kept no
word lane to walk (`pantry.md`), so turning it on and republishing produces no
code-3 row for those books. The handle says so rather than going quiet:

```js
settings.source_copy = true;
galley.setConfig(settings);
galley.publish();
galley.lastWordlessReferences();          // 2 — re-send those two sources
galley.updateReference("ref/RUT.usfm", rutText);   // the same bytes is enough
```

`updateReference` with byte-identical text is a real update here, not a no-op:
the lane set is part of what the Pantry serves a book from, as `keepText` is.
Turn the knob on BEFORE loading the sources and none of this arises.

## Spellings of one name: `keepReferenceNames`, `names`

`--names` on the handle, asked for by a reviewer and never published. A
reference checks spellings only if it keeps the name lane, which, like the
word lane, is decided when it is registered:

```js
galley.names().namelessReferences;          // ["ref/EXO.usfm"]: registered without the lane
galley.keepReferenceNames(true);
galley.updateReference("ref/EXO.usfm", ulb); // sent again, now with names
galley.names().groups[0];
// { head: { text: "Aaroni", count: 207, refs: ["EXO 4:14", …] },
//   variants: [{ text: "Aroni", count: 139, refs: […], distance: 1, verdict: "confirmed" }, …] }
```

`NamesResult` in the `.d.ts` is the shape; `sous-chef/core/src/names.md` is
the rule. Keeping the lane moves no published byte (the conformance script
checks it against `knobs.bin`).

## A book that is not analyzable is left out, not fatal

```js
galley.update("GAL.usfm", textWithChapterOneTwice);   // a merge left \c 1 twice
const bytes = galley.publish();                         // every other book's findings
galley.lastSkippedBooks();     // ["GAL.usfm"]
galley.lastSkippedReasons();   // ["chapter 1 overlaps the preceding chapter"], index for index
```

The skipped book has no section in that publication. Fixing its text and
publishing again brings it back.

Not on the wall: `shared.bands` and `words.bands` (a `Staircase` is a validated
ladder, not a plain field), `rarity.letters` and `doubled.policy` (tri-state
policies), and the rarity roster's floor and bounds. None has a plain-field
shape bindgen can carry, and no consumer has asked for one; because `apply`
touches only the settings, adding them later changes nothing that already works.

## What the handle does not do yet

`detail(handle)` is in `sous-chef/planning/plans/consumer-api-sketch.md` and is
not here. Suppression is the host's, keyed by `sous-identity.ts`. A structure
projection is still cut rather than retained — a book retains the verse-text
mask alone — so `structureTextOf` takes text and `mask(id, { recipe:
"structure" })` cuts the retained copy on the way past.
