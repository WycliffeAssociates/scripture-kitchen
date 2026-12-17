# Parity: what each surface does

Rows are capabilities, columns are the surfaces a consumer calls. A cell names
the entry point; `—` means that surface doesn't offer it (it may still use it
inside). Read from the exports: `onion/src/lib.rs`, `onion-wasm/src/lib.rs`,
`galley/src/lib.rs` and `galley/src/wasm.rs`, `docx/src/wasm.rs`,
`sous-chef/cli/src/args.rs`, `tiffin/src/lib.rs` and `tiffin/src/bin/tiffin.rs`.
The wasm columns are pinned below against the shipped `.d.ts` files.

| Capability | onion Rust | onion-wasm | galley Rust | galley wasm/npm | docx wasm | sous CLI | tiffin Rust | tiffin CLI |
|---|---|---|---|---|---|---|---|---|
| lex / parse (tokens) | `lex` | `parse` (dish) | `onion::lex` | `parse`, `Galley.parse` | — | — | — | — |
| CST | `cst::build`, `build_chunk` | `parse` (dish) | `onion::cst` | `parse`, `Galley.parse` | — | — | — | — |
| toc / resolve, with `para` | `toc`, `Toc::resolve`, `places` | `resolve`, `locate`, `book` | `onion::toc`, pantry toc | `resolve`, `Galley.toc`, `.resolve`, `.places`, `.addressAt` | — | — | stored `toc` rows; `Bible::passage` | `passage` |
| find (markup-aware) | — | — | `find::Find` | `Galley.find`, `.findAll` | — | — | — | — |
| mask / text | `mask`, `Filter` | `mask` | `onion::mask` | `mask`, `Galley.mask`, `.verseText` | — | — | `Piece::text`, `v1_verses.text` | `passage --text` |
| blocks | `blocks::blocks` | — | `onion::blocks` | — | — | — | `Piece::blocks` | `passage --blocks` |
| html | `html::html` | — | `onion::html` | — | — | — | `Piece::html` | `passage --html` |
| usj | `usj::usj` | — | `onion::usj` | — | — | — | `Piece::usj` | `passage --usj` |
| usx | `usx::usx` | — | `onion::usx` | — | — | — | — | — |
| lint | `lint` | — | `onion::lint` | `Galley.lint` | — | — | — | — |
| format | `format` | `format`, `formatEdits` | `onion::format` | `format`, `formatEdits` | — | — | — | — |
| diff / merge | `diff` | `diff`, `merge` | `onion::diff` | `diff`, `merge` | — | — | — | — |
| references (parse, show) | — | — | — (the `reference` crate) | `parseReference`, `formatReference`, `showReference`, `Citations` | — | — | `Bible::passage_str` | `passage` |
| SRS locate | — | — | `srs` | `parseSrs`, `Galley.srsLocate`, `.srsAt` | — | — | — | — |
| versification (sniff, map) | — | — | `versification` | `Galley.sniff`, `.mapVerse`, `.pairs`, `.defineScheme` | — | — | `resources.versification` (Paratext) | `sql` |
| docx out (USFM → .docx) | — | — | — | — | `exportBook`, `template` | — | — | — |
| docx in (.docx → USFM) | — | — | — | — | `readDocument` | — | — | — |
| sous findings | — | — | `sous::publish_onion_findings`, `Expediter` | `Galley.publish`, `SousSettings` | — | `--findings`, `--publish`, `--report`, `--typos`, `--names` | — | — |
| tiffin install | — | — | — | — | — | — | `Library::install`, `install_book`, `remove` | `install` |
| tiffin passage | — | — | — | — | — | — | `Bible::passage`, `passage_str` | `passage` |
| tiffin find | — | — | — | — | — | — | — (FTS5 through `v1_verses`) | — (`sql … MATCH`) |
| tiffin sql | — | — | — | — | — | — | `Library::select` | `sql` |

bento (`read`, `check`, `createBible`, `edit`, `find`) and bttwriter (`stitch`,
`replay`, `consolidate`) ship their own wasm modules; their exports are pinned
below too.

## Where each one ships

Every `v*` tag publishes to the org Nexus (see the root README's Install): one
npm package to `wa-npm`, and the crates listed in `.github/workflows/ci.yml`'s
`publish-crates` loop to `wa-cargo`. Anything else is a git dependency on a
tag, or not shipped at all.

| Surface | npm `@wycliffeassociates/scripture-kitchen` | Rust from `wa-cargo` | Rust from a git tag only | not shipped |
|---|---|---|---|---|
| onion | `./onion`, `./onion/web` (onion-wasm) | `usfm_onion`, `onion-wasm` | | |
| galley | `.`, `./web`, the `*-reader` and `sous-*` subpaths | `usfm_galley` | | |
| sous | through galley (`Galley.publish`) | `sous-core` | | `sous-cli` (build from source) |
| canon, reference, srs, mise, ticket | `./canon`, `./names/*`; reference and srs through galley | `canon`, `reference`, `srs`, `mise`, `ticket` | | |
| bento | `./bento` | `bento` | | |
| bttwriter | `./bttwriter` | `bttwriter` | | |
| docx | `./docx`, `./docx/template.dotx` | | `docx` | |
| tiffin | | | | `publish = false`: Rust only, no wasm; a path or git dependency |
| recipe, sword | | | | `publish = false` |

So a Rust consumer of docx or tiffin names the git tag (`git = …, tag = "v0.1.x"`)
or a path; adding either to `publish-crates` (after its dependencies, and with
`publish = false` dropped for tiffin) would put it on Nexus.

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
