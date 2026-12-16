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

## Pinned exports

Each block is one shipped `.d.ts` and the names it exports, sorted (a class
line lists the class's methods). `galley/tests/parity.rs` fails when a
package's exports and this list differ, so a new door means a new row above.

```text
onion-wasm/pkg-web/onion_wasm.d.ts
  Edits FormatOpts Splices attrResolve attrs book customMarkers customMarkersFromMarkersExt diff format formatEdits formatEditsIn initSync locate mask merge mergeSplices parse resolve setCustomMarkers toByte toUtf16 xxh3 xxh3Text
```

```text
galley/pkg-web/usfm_galley.d.ts
  Citations Edits Fingerprint FormatOpts Galley SousSettings Splices attrResolve attrs book customMarkers customMarkersFromMarkersExt diff format formatEdits formatEditsIn formatReference initSync locate mask merge mergeSplices parse parseReference parseSrs resolve setCustomMarkers showReference toByte toUtf16 xxh3 xxh3Text
```

```text
galley/pkg-web/usfm_galley.d.ts Galley
  addressAt addressAtOf changedSinceUpdate config constructor defineScheme entryCount find findAll fingerprint free keepReferenceNames lastLocated lastMapped lastPaired lastRemapped lastSkippedBooks lastSkippedReasons lastWordlessReferences lint mapVerse mask maskOf misses names overlay overlayReport overlayText pairs parse parseText places placesOf publish remove residentBytes resolve resolveOf schemeOf setConfig skeleton sniff sourceHash sourceNodeFor srsAt srsAtOf srsLocate srsLocateOf structureTextOf targetNodeFor toc tocAll update updateReference verseText verseTextOf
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
