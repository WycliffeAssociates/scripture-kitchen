# Parity: what each crate offers, and where

One section per crate. Rows are what the crate does; columns are how you call
it: from Rust, from JS (its wasm), or from a CLI. `—` means that way in doesn't
offer it. Each section opens with where the crate ships. Every `v*` tag
publishes one npm package, `@wycliffeassociates/scripture-kitchen`, to
`wa-npm`, and the crates in `.github/workflows/ci.yml`'s `publish-crates` loop
to `wa-cargo` (the root README's Install says how to read both). A crate not
there is a git dependency on a tag, or a path.

The JS names are pinned against the shipped `.d.ts` files under
[Pinned exports](#pinned-exports).

## onion (`usfm_onion`)

Rust: `wa-cargo`. JS: `./onion` and `./onion/web` (onion-wasm, also on
`wa-cargo`); galley's `.` and `./web` re-export the same doors.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| lex / parse (tokens) | `lex` | `parse` (dish) | — |
| CST | `cst::build`, `build_chunk` | `parse` (dish) | — |
| toc / resolve, with `para` | `toc`, `Toc::resolve`, `places` | `resolve`, `locate`, `book` | — |
| mask / text | `mask`, `Filter` | `mask` | — |
| blocks | `blocks::blocks` | — | — |
| html | `html::html` | — | — |
| usj | `usj::usj` | — | — |
| usx | `usx::usx` | — | — |
| lint | `lint` | through galley: `Galley.lint` | — |
| format | `format` | `format`, `formatEdits` | — |
| diff / merge | `diff` | `diff`, `merge` | — |

## galley (`usfm_galley`)

The resident handle (`Pantry` in Rust, `Galley` in JS): books held by id, kept current on each edit. Rust:
`wa-cargo`. JS: `.` and `./web`, with the `*-reader` and `sous-*` subpaths.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| hold and update books | `Pantry`, `.update`, `.remove` | `Galley`, `.update`, `.remove`, `.residentBytes` | — |
| toc / resolve per book | `toc` | `Galley.toc`, `.resolve`, `.places`, `.addressAt` | — |
| find (markup-aware) | `find::Find` | `Galley.find`, `.findAll` | — |
| mask / verse text | `mask` | `Galley.mask`, `.verseText` | — |
| lint | `Pantry::lint` | `Galley.lint` | — |
| references (parse, show) | the `reference` crate | `parseReference`, `formatReference`, `showReference`, `Citations` | — |
| SRS locate | `srs` | `parseSrs`, `Galley.srsLocate`, `.srsAt` | — |
| versification (sniff, map) | `versification` | `Galley.sniff`, `.mapVerse`, `.pairs`, `.defineScheme` | — |
| sous findings | `sous::publish_onion_findings`, `Expediter` | `Galley.publish`, `SousSettings` | — |

## sous (`sous-core`, `sous-cli`)

Findings from counts alone. Rust: `sous-core` on `wa-cargo`. JS: through
galley. CLI: `sous-cli`, `publish = false`, built from source.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| findings | `sous-core` | `Galley.publish` | `--findings`, `--publish` |
| report (HTML) | — | — | `--report` |
| typos, names | — | — | `--typos`, `--names` |

## tiffin

Installed resources in the app's SQLite library; v0 is Bibles. Rust:
`wa-cargo`, with the `sqlite` feature for `Library` (it re-exports
`rusqlite`, so the app opens the connection with the same version). No wasm
yet.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| install, remove | `Library::install_zip` (checks the sha256), `install`, `install_book`, `remove` | — | `install` |
| passage | `Bible::passage`, `passage_str` → `Piece` | — | `passage` |
| passage as usfm, text, blocks, html, usj | `Piece::usfm`, `text`, `blocks`, `html`, `usj` | — | `passage --usfm`, `--text`, `--blocks`, `--html`, `--usj` |
| find | FTS5 through `v1_verses` | — | `sql "… MATCH …"` |
| sql | `Library::select`; any SQLite client on the `v1_` views | — | `sql` |

## docx

Rust: a git dependency on a tag (not in `publish-crates`). JS: `./docx`,
`./docx/template.dotx`.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| USFM → .docx | `export`, `template` | `exportBook`, `template` | — |
| .docx → USFM | `read`, `render`, `import` | `readDocument`, `DocumentReading.render` | — |

## bento

Scripture containers: RC, Scripture Burrito and BTT Writer manifests. Rust:
`wa-cargo`. JS: `./bento`.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| read a manifest | `read`, `read_as`, `find` | `read`, `find` | — |
| check | `check` | `check` | — |
| create, edit | `create_bible`, `edit`, `Manifests` | `createBible`, `edit`, `Manifests` | — |

## bttwriter

BTT Writer projects. Rust: `wa-cargo`. JS: `./bttwriter`.

| Capability | Rust | JS | CLI |
|---|---|---|---|
| stitch to USFM | `stitch` | `stitch` | — |
| replay save history | `replay`, `read_history` | `replay`, `WriterHistory`, `HistoryWalk` | — |
| consolidate | `consolidate` | `consolidate` | — |

## The small crates

| Crate | What | Rust | JS |
|---|---|---|---|
| `canon` | book table, names, versification schemes | `wa-cargo` | `./canon`, `./names/*` |
| `reference` | references for machines and for people | `wa-cargo` | through galley |
| `srs` | the Scripture Referencing Standard below the verse | `wa-cargo` | through galley |
| `mise`, `ticket` | shared leaves: words, the wire vocabulary | `wa-cargo` | — |
| `recipe` | the original-language texts (MACULA, TIPNR), read from a pack | `wa-cargo` | — |
| `sword` | | `publish = false` | — |

recipe's packs are data, released apart from the code: each `original-recipe-v<N>` tag is a
GitHub release with the packs gzipped, `NOTICE` and `SHA256SUMS`, and recipe names the tag
and hashes it reads. Planned for JS: npm data packages `recipe-slim` and `recipe-full` on `wa-npm`, when a
JS consumer bundles them.

## Pinned exports

Each block is one shipped `.d.ts` and the names it exports, sorted; then one
block per exported class with its members (methods, fields, and `static`,
`get`, `set` and `readonly` ones; not the `free` and `[Symbol.dispose]` every
class has). `galley/tests/parity.rs` fails when a package's exports or a
class's members and these lists differ, or a class has no block, so a new door
means a new row above.

```text
onion-wasm/pkg-web/onion_wasm.d.ts
  Edits FormatOpts Splices attrResolve attrs book customMarkers customMarkersFromMarkersExt diff format formatEdits formatEditsIn initSync locate mask merge mergeSplices parse resolve setCustomMarkers toByte toUtf16 xxh3 xxh3Text
```

```text
galley/pkg-web/usfm_galley.d.ts
  Citations Edits Fingerprint FormatOpts Galley SousSettings Splices attrResolve attrs book customMarkers customMarkersFromMarkersExt diff format formatEdits formatEditsIn formatReference initSync locate mask merge mergeSplices parse parseReference parseSrs resolve setCustomMarkers showReference toByte toUtf16 xxh3 xxh3Text
```

```text
docx/pkg-web/docx.d.ts
  DocumentReading exportBook initSync readDocument template
```

```text
bento/pkg-web/bento.d.ts
  Manifests check createBible edit find fingerprint initSync read writerProject
```

```text
bttwriter/pkg-web/bttwriter.d.ts
  HistoryWalk WriterHistory consolidate initSync replay stitch
```

```text
onion-wasm/pkg-web/onion_wasm.d.ts Edits
  lens spans text
```

```text
onion-wasm/pkg-web/onion_wasm.d.ts FormatOpts
  block_marker_own_line bridge_empty_verses char_marker_breaks collapse_blank_lines constructor dedupe_verse_number delimiter_single designator_ws_single marker_ws_at_line_start newline normalize_newlines setCustomMarkers setRemoveMarkers setRepairs trim_text_edges verse_breaks
```

```text
onion-wasm/pkg-web/onion_wasm.d.ts Splices
  inserts spans
```

```text
galley/pkg-web/usfm_galley.d.ts Citations
  booksMatching constructor read
```

```text
galley/pkg-web/usfm_galley.d.ts Edits
  lens spans text
```

```text
galley/pkg-web/usfm_galley.d.ts Fingerprint
  changedChunks chunkCount differsFrom
```

```text
galley/pkg-web/usfm_galley.d.ts FormatOpts
  block_marker_own_line bridge_empty_verses char_marker_breaks collapse_blank_lines constructor dedupe_verse_number delimiter_single designator_ws_single marker_ws_at_line_start newline normalize_newlines setCustomMarkers setRemoveMarkers setRepairs trim_text_edges verse_breaks
```

```text
galley/pkg-web/usfm_galley.d.ts Galley
  addressAt addressAtOf changedSinceUpdate config constructor defineScheme entryCount find findAll fingerprint keepReferenceNames lastLocated lastMapped lastPaired lastRemapped lastSkippedBooks lastSkippedReasons lastWordlessReferences lint mapVerse mask maskOf misses names overlay overlayReport overlayText pairs parse parseText places placesOf publish remove residentBytes resolve resolveOf schemeOf setConfig skeleton sniff sourceHash sourceNodeFor srsAt srsAtOf srsLocate srsLocateOf structureTextOf targetNodeFor toc tocAll update updateReference verseText verseTextOf
```

```text
galley/pkg-web/usfm_galley.d.ts SousSettings
  book_rate book_rate_min_bp book_rate_min_uses book_rate_ratio bracket_max_verses brackets casing casing_ignore_upper casing_slip_max casing_slip_usual_min doubled doubled_bare doubled_separated doubles_productive_bp exact_neighbor lengths_enabled letter_runs min_verses placement pooled_neighbor presence rarity run_shape sentence_spacing sentence_spacing_max_bp sentence_spacing_singles_min sentence_start sentence_start_upper_bp source_copy source_copy_min_run support_floor terminal_lower_share_bp terminal_upper_share_bp word_length word_length_max_uses word_length_sigma word_support_floor z_long z_short
```

```text
galley/pkg-web/usfm_galley.d.ts Splices
  inserts spans
```

```text
docx/pkg-web/docx.d.ts DocumentReading
  render
```

```text
bento/pkg-web/bento.d.ts Manifests
  addBook constructor finish names renameBook updateChecksum
```

```text
bttwriter/pkg-web/bttwriter.d.ts HistoryWalk
  constructor finish give wants
```

```text
bttwriter/pkg-web/bttwriter.d.ts WriterHistory
  first last progress project saves source title usfm
```
