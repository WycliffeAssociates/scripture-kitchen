//! The JS doorway over the workflows layer — the stateful half of the wall.
//!
//! ```text
//! import init, { Galley, parse } from "usfm-galley";
//! import { FindingsSnapshot } from "usfm-galley/sous-reader";
//!
//! const g = new Galley();                       // one handle, kept across edits
//! g.update("books/MRK.usfm", text);             // → "MRK"
//! FindingsSnapshot.open(g.publish());           // every finding in the corpus
//! deserialize(g.parse("books/MRK.usfm", { toc: true }));  // off the retained copy
//! deserialize(parse(text, { toc: true }));              // the stateless door, same module
//! ```
//!
//! Every `onion-wasm` door stands on this module too, linked by [`onion`], so
//! a consumer imports ONE package and picks per call: the free functions
//! compute from scratch, [`Galley`] reuses what did not change. Nothing here is
//! a new rendering — [`Galley::parse`] returns the buffer `onion_wasm::parse`
//! returns, and [`Galley::publish`] returns the buffer the native
//! [`Expediter`] returns, byte for byte. Runbook, the door list, and the
//! equivalence claim: `galley/src/wasm.md`.

use wasm_bindgen::prelude::*;

use mise::utf16::Utf16Table;
use sous_core::Brigade;

use crate::find::Find;
use crate::mask::Recipe;
use crate::overlay::Side;
use crate::pantry::{BookId, Entry, Markers, Retain, Role};
use crate::sous::Expediter;
pub use crate::sous::SousSettings;

mod find;
mod mask;
mod names;
pub mod onion;
pub mod overlay;
mod reference;
mod versification;
pub use reference::{Citations, format_reference, parse_reference, parse_srs, show_reference};

/// The two flags the find doors take, as the query Find prepares once.
///
/// `case_sensitive` rather than `case_insensitive` because that is the
/// checkbox a host draws; the engine's option is the negation of it.
fn query(needle: &str, case_sensitive: bool, whole_word: bool) -> Find<'_> {
    Find::literal(needle)
        .case_insensitive(!case_sensitive)
        .whole_word(whole_word)
}

/// Every options bag the handle's doors take, declared once so the `.d.ts`
/// names them. `ParseOptions` is `onion-wasm`'s, shared with the free `parse`.
#[wasm_bindgen(typescript_custom_section)]
const OPTIONS_TS: &str = r#"
/** Which registered books a project-wide door reads. Default `"targets"`. */
export type Scope = "targets" | "references" | "all";

/** `new Galley(opts)`. */
export interface GalleyOptions {
  /** Bounds resident products, in bytes; default 16 MB. */
  budgetBytes?: number;
}

/** `update(id, text, opts)`: the `\z` list the book lexes by, for as long as it is registered. */
export interface UpdateOptions extends LexOptions {
  /**
   * The numbering the book follows: a scheme's name (`"ulb"`, `"eng"`, `"org"`, …, or one
   * `defineScheme` added), or `"followSource"` for whatever its same-code reference declares.
   * Omitted, an earlier declaration for this id stands.
   */
  versification?: string;
}

/** `updateReference(id, text, opts)`. */
export interface ReferenceOptions extends LexOptions {
  /** Keep the text and projection a target keeps, so `find` and `mask` can read it. */
  keepText?: boolean;
  /** As `UpdateOptions.versification`. */
  versification?: string;
}

/** A Copenhagen Alliance versification mapping, as `JSON.parse` returns it. */
export interface VersificationMapping {
  /** Per book code, each chapter's last verse (numbers, or the decimal strings published files use). */
  maxVerses: Record<string, (number | string)[]>;
  /** `"GEN 31:55": "GEN 32:1"`: this scheme's verses toward org's. */
  mappedVerses?: Record<string, string>;
  /** `"MAT 17:21"`: verses this scheme omits on purpose. */
  excludedVerses?: string[];
  /** Accepted and not read. */
  partialVerses?: unknown;
}

/** One spelling: as first written in Title case, how often, and its first verses. */
export interface NameSpelling {
  text: string;
  count: number;
  refs: string[];
}

/** A spelling one edit from its group's commonest, or two when both are long. */
export interface NameVariant extends NameSpelling {
  distance: 1 | 2;
  /**
   * `"confirmed"`: its verses and the commonest's name the same source name most.
   * `"dropped"`: they name different ones (two people). `"unconfirmed"`: no source
   * kept names for these verses, or the source is uncased.
   */
  verdict: "confirmed" | "dropped" | "unconfirmed";
}

/** `galley.names()`. */
export interface NamesResult {
  /** Commonest spelling first; variants by count, then text. */
  groups: { head: NameSpelling; variants: NameVariant[] }[];
  /** References a target pairs with that kept no name lane: send their text again after `keepReferenceNames(true)`. */
  namelessReferences: string[];
}

/** `galley.sniff()`. */
export interface SniffResult {
  /** The winner; `null` when undetermined (use the project's default). */
  best: string | null;
  confidence: "decided" | "leaning" | "undetermined";
  /** Rules that told the schemes apart. */
  voted: number;
  /** Every built-in scheme, best first. */
  ranked: { scheme: string; agree: number; disagree: number }[];
  /** Rules the winner disagrees with: passages the text numbers like another tradition. */
  dissent: { rule: string; textFollows: string[] }[];
  /** Rules where the text followed no tradition at all. */
  unmatched: string[];
}

/** `galley.mapVerse(from, to, "GEN 31:55")`. Verses are `"BBB c:v"`, a part as `"ESG 4:17c"`. */
export type MappedVerse =
  | { same: true }
  | { moved: string }
  | { merged: string }
  | { split: string[] }
  | { absent: true };

/** One unit of `galley.pairs(from, to, "PSA")`: verses that map only to each other. */
export interface PairedVerses {
  here: string[];
  there: string[];
}

/** `find` and `findAll`. */
export interface FindOptions {
  caseSensitive?: boolean;
  wholeWord?: boolean;
  /** Bounds hits across the whole call; 0, the default, means no bound. */
  limit?: number;
  /** `findAll` only; present on `find` it throws. */
  scope?: Scope;
}

/** `mask(id, opts)`. */
export interface MaskOptions {
  recipe?: "verseText" | "structure" | "text";
  utf16?: boolean;
}

/** `maskOf(text, opts)`. */
export interface MaskTextOptions extends MaskOptions, LexOptions {}

/** `toc(id, opts)`. */
export interface TocOptions {
  /** Rebase every offset through the book's own UTF-16 table; default bytes. */
  utf16?: boolean;
}

/** `tocAll(opts)`. */
export interface CensusOptions {
  scope?: Scope;
  utf16?: boolean;
}

/** `overlay`, `overlayText`, `overlayReport`, `skeleton`, and the node doors. */
export interface OverlayOptions {
  /** Default: onion's paragraph and poetry block set, no titles. */
  markers?: string[];
  /** Default: the whole book. */
  scope?: { chapter: number } | { sid: string };
  /** Offsets as UTF-16 code units; default bytes. */
  utf16?: boolean;
}

/** One place in a book's order: `places(id)`. `opening..to` tile the text; `from` is its own marker. */
export interface Place {
  address: BookAddress;
  from: number;
  to: number;
  opening: number;
}

/** The options of a door that answers a place in a registered book. */
export interface IdOptions extends ResolveOptions {
  /** The `sourceHash` (`xxh3Text(text)`) of the text the host believes the id holds: the door refuses ("… is stale") when it holds other text. */
  expect?: bigint;
}

/** One block's address on one side — a skeleton row names its own. */
export interface BlockAddress {
  sid: string;
  where: "leading" | "inside";
  ordinal: number;
  /** The spelling the position held; checked, so a stale address throws. */
  marker: string;
}

/** `skeleton(id)`: one book's block structure, the whole truth for drawing. */
export interface Skeleton {
  /** The `\\v` marker span, and the verse's own text span. */
  verses: { sid: string; from: number; to: number; textFrom: number; textTo: number }[];
  blocks: SkeletonRow[];
}

/** One block: its address, its marker token's span, and the whole block's end. */
export interface SkeletonRow extends BlockAddress {
  from: number;
  to: number;
  end: number;
  /** onion's empty paragraph; a source folds these away. */
  empty: boolean;
}

/** `overlayReport(targetId, sourceId)`: what the overlay did, and what it declined to do. */
export interface OverlayReport {
  inserted: { address: BlockAddress; marker: string; at: number }[];
  removed: { address: BlockAddress; marker: string; from: number; to: number }[];
  collapsed: { sid: string; marker: string; count: number }[];
  unpaired: { sid: string; side: "target" | "source"; reason: "absent" | "bridge" | "ambiguous" }[];
}

/** `targetNodeFor` / `sourceNodeFor`: a block's counterpart on the other side. */
export type Equivalent =
  | { found: SkeletonRow }
  | { absent: true; insertAt: number; where: "leading" | "inside" }
  | { unpaired: true; reason: "absent" | "bridge" | "ambiguous" };

/** An `Address` in its book: Sefer's `Address` shape. */
export type BookAddress = Address & { book: string };

/** `parseReference(text)`. `at` counts UTF-16 units. */
export type ReferenceParse =
  | { ok: true; addresses: BookAddress[] }
  | {
      ok: false;
      error:
        | "empty" | "expected-book" | "unknown-book" | "no-reference-before"
        | "expected-verse" | "range-end" | "unexpected" | "different-book"
        | "backwards" | "mixed-range" | "intro-has-no-verses" | "end-needs-scheme"
        | "chapter-out-of-range" | "verse-out-of-range" | "not-basic";
      at: number;
    };

/** `new Citations(names)`: the names a project reads books by, past English and codes. */
export interface CitationNames {
  /** Per book code, what the project calls it in each language it names books in, and abbreviations. */
  names?: Record<string, string[]>;
  /** Words for the introduction: `["introducción"]`. `intro` and `introduction` always are. */
  intro?: string[];
  /** Books the project holds outside the 66 and the deuterocanon (a peripheral like `FRT`, a `\\z` book): named, and offered by `booksMatching`. */
  books?: string[];
  /** Offer every book in `booksMatching`, peripherals and XXA–XXG included. Default false. */
  peripherals?: boolean;
}

/** `Citations.read(text, opts)`. */
export interface CiteOptions {
  /** `"navigation"` (default): prefixes, `3,1` as `3:1`. `"prose"`: whole names, a comma is a list. */
  grammar?: "navigation" | "prose";
  /** The project's books, which win a prefix tie (`phil` is PHM when only PHM is held). */
  held?: string[];
}

/** `parseSrs(text)`: a reference in the Scripture Referencing Standard's full spelling. */
export type SrsParse =
  | { ok: true; canonical: string; within: (BookAddress | null)[] }
  | { ok: false; error: string; at: number };

/** `galley.srsLocate(id, ref)`. */
export type SrsLocation =
  | { found: { from: number; to: number } }
  | { missing: "verse" | "chapter" | "introduction" | "word" | "character" | "element" | "attribute" }
  | { ambiguous: true }
  | { unsupported: "named reference" | "book" }
  | { error: string; at: number };

/** What a reading took for granted. */
export type CiteAssumption = { kind: "prefix"; word: string; book: string } | { kind: "comma" };

/** `citations.read(text)`, Sefer's `Citation`. */
export type Citation =
  | { ok: true; text: string; addresses: BookAddress[]; assumed: CiteAssumption[] }
  | {
      ok: false;
      text: string;
      problem: "empty" | "unknown-book" | "no-book" | "malformed" | "zero" | "backwards";
      word?: string;
    };
"#;

/// Which roles `findAll`'s scope names, in the order their books are searched.
///
/// A string rather than a number, so the JS call reads as what it does; an
/// unknown one is an error rather than a silent fall back to the default.
fn scope_roles(scope: Option<String>, door: &str) -> Result<&'static [Role], JsError> {
    match scope.as_deref().unwrap_or("targets") {
        "targets" => Ok(&[Role::Target]),
        "references" => Ok(&[Role::Reference]),
        "all" => Ok(&[Role::Target, Role::Reference]),
        other => Err(JsError::new(&format!(
            "unknown {door} scope {other:?}; expected \"targets\", \"references\" or \"all\""
        ))),
    }
}

/// Products for roughly three of the largest books in the wild. Measured: the
/// biggest book in the corpus (en_ult PSA, 5.1 MB) is 3.27 MB warm, 4.62 MB
/// after fifty keystrokes. Deliberately modest — wasm linear memory grows and
/// never shrinks, so a budget is a permanent high-water mark, not a ceiling
/// the page falls back from.
const DEFAULT_BUDGET: usize = 16 << 20;

/// The corpus, resident: one [`Expediter`], one Pantry, one snapshot out.
///
/// One per project, not per document. Books go in whole by caller id and come
/// back as one complete publication; the Pantry inside owns the chunk cache,
/// so the onion methods read the same warm chunks the analysis does.
#[wasm_bindgen]
pub struct Galley {
    sous: Expediter<Brigade>,
}

#[wasm_bindgen]
impl Galley {
    /// `{ budgetBytes? }` bounds resident products; omit it for 16 MB.
    #[wasm_bindgen(constructor)]
    pub fn new(
        #[wasm_bindgen(unchecked_optional_param_type = "GalleyOptions")] opts: Option<JsValue>,
    ) -> Result<Galley, JsError> {
        let bag = onion_wasm::options::bag(opts.as_ref(), "Galley", &["budgetBytes"])
            .map_err(|e| JsError::new(&e))?;
        let budget = match onion_wasm::options::get(bag.as_ref(), "budgetBytes") {
            None => DEFAULT_BUDGET,
            Some(value) => value
                .as_f64()
                .filter(|b| b.is_finite() && *b >= 0.0)
                .ok_or_else(|| JsError::new("Galley: budgetBytes must be a non-negative number"))?
                as usize,
        };
        Ok(Galley::with_budget(budget))
    }

    // ── The corpus ──────────────────────────────────────────────────────

    /// Register or replace one whole book under the caller's `id`, as a
    /// target: it keeps its text, and it publishes findings.
    ///
    /// Returns the `\id` line's canonical book code — `"MRK"` — which is what
    /// orders the publication. Idempotent: the same text costs a checksum.
    ///
    /// `text` must be LF-normalized, the contract every door here documents.
    ///
    /// `{ customMarkers }` is the `\z` list the book lexes by for as long as
    /// it is registered; omitted, it follows `setCustomMarkers`. Registering
    /// a book under another list re-derives that book alone.
    pub fn update(
        &mut self,
        id: &str,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "UpdateOptions")] opts: Option<JsValue>,
    ) -> Result<String, JsError> {
        let door = "update";
        let bag =
            onion_wasm::options::bag(opts.as_ref(), door, &["customMarkers", "versification"])
                .map_err(|e| JsError::new(&e))?;
        let markers = onion_wasm::options::custom_markers(bag.as_ref(), door)
            .map_err(|e| JsError::new(&e))?;
        let declared = versification::declaration(bag.as_ref(), door)?;
        // Refuse an unknown scheme before the text is registered: all or nothing.
        self.check_declaration(declared.as_ref())?;
        let key = self.register(id, Role::Target, Retain::Text, Markers::from(markers), text)?;
        self.declare(id, declared)?;
        Ok(key)
    }

    /// The same, as a declared source: one projected grapheme length per
    /// verse and no text at all, so a reference costs a fraction of a target.
    ///
    /// A reference publishes no findings of its own; it is the denominator
    /// the length lane compares a target's verses against.
    ///
    /// `{ keepText }` — omitted is `false` — makes it keep the text and the
    /// projection a target keeps too, which is what [`find`](Self::find) and
    /// `findAll`'s `"references"` scope read. It costs what a target costs
    /// minus the resident analysis; a source nobody searches should stay off
    /// it. `{ customMarkers }` is [`update`](Self::update)'s.
    #[wasm_bindgen(js_name = updateReference)]
    pub fn update_reference(
        &mut self,
        id: &str,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "ReferenceOptions")] opts: Option<JsValue>,
    ) -> Result<String, JsError> {
        let door = "updateReference";
        let bag = onion_wasm::options::bag(
            opts.as_ref(),
            door,
            &["keepText", "customMarkers", "versification"],
        )
        .map_err(|e| JsError::new(&e))?;
        let declared = versification::declaration(bag.as_ref(), door)?;
        let keep_text = onion_wasm::options::flag(bag.as_ref(), door, "keepText")
            .map_err(|e| JsError::new(&e))?;
        let markers = onion_wasm::options::custom_markers(bag.as_ref(), door)
            .map_err(|e| JsError::new(&e))?;
        self.check_declaration(declared.as_ref())?;
        let key = self.register(
            id,
            Role::Reference,
            retention(keep_text),
            Markers::from(markers),
            text,
        )?;
        self.declare(id, declared)?;
        Ok(key)
    }

    // ── Versification ───────────────────────────────────────────────────

    /// Adds a project's own versification scheme, by name, from a Copenhagen
    /// mapping object (`JSON.parse` of a `.json` mapping, such as one
    /// converted from a Paratext `.vrs`). Replaces one defined under the same
    /// name; a built-in name (`"ulb"`) is refused. Every entry is checked, and
    /// the first bad one throws, naming it.
    #[wasm_bindgen(js_name = defineScheme)]
    pub fn define_scheme(
        &mut self,
        name: &str,
        #[wasm_bindgen(unchecked_param_type = "VersificationMapping")] mapping: JsValue,
    ) -> Result<(), JsError> {
        let scheme = versification::scheme(name, &mapping)?;
        self.sous.define_scheme(scheme);
        Ok(())
    }

    /// The `sourceHash` of the text an id holds: onion's `xxh3Text` of it, a
    /// bigint. What the id doors' `expect` checks against.
    #[wasm_bindgen(js_name = sourceHash)]
    pub fn source_hash(&mut self, id: &str) -> Result<u64, JsError> {
        Ok(self.book(id)?.source_hash())
    }

    /// The scheme a registered book follows (its own declaration, or its
    /// source's for `"followSource"`), or `undefined`.
    #[wasm_bindgen(js_name = schemeOf)]
    pub fn scheme_of(&self, id: &str) -> Option<String> {
        self.sous
            .scheme_of(&BookId::from(id))
            .map(|scheme| scheme.name().to_owned())
    }

    /// Which built-in scheme the books in `scope` follow, from what they
    /// have ([`SniffResult`]). A suggestion for a book that declares
    /// nothing: nothing here applies it.
    ///
    /// `{ scope }` is `findAll`'s, default `"targets"`; every book in it must
    /// retain its text (a reference needs `keepText`). Sniff the whole text
    /// at once: one book alone has few rules to vote with.
    #[wasm_bindgen(unchecked_return_type = "SniffResult")]
    pub fn sniff(
        &mut self,
        #[wasm_bindgen(unchecked_optional_param_type = "{ scope?: Scope }")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let door = "sniff";
        let bag = onion_wasm::options::bag(opts.as_ref(), door, &["scope"])
            .map_err(|e| JsError::new(&e))?;
        let scope = onion_wasm::options::get(bag.as_ref(), "scope").and_then(|v| v.as_string());
        let roles = scope_roles(scope, door)?;
        let mut texts = Vec::new();
        for role in roles {
            for (id, _) in self.sous.pantry().books(*role).to_vec() {
                let text = self.book(id.as_str())?.text().map_err(refusal)?.to_owned();
                texts.push(text);
            }
        }
        let sniff = crate::versification::sniff(texts.iter().map(String::as_str));
        versification::sniff_json(&sniff)
    }

    /// Where `verse` (`"GEN 31:55"`), numbered by scheme `from`, is under
    /// scheme `to` ([`MappedVerse`]). Either name may be a built-in
    /// or a defined scheme.
    #[wasm_bindgen(js_name = mapVerse, unchecked_return_type = "MappedVerse")]
    pub fn map_verse(&self, from: &str, to: &str, verse: &str) -> Result<JsValue, JsError> {
        let (from, to) = (self.named_scheme(from)?, self.named_scheme(to)?);
        let verse: canon::Verse = verse
            .parse()
            .map_err(|e: String| JsError::new(&format!("mapVerse: {e}")))?;
        versification::mapped_json(&canon::map(from, to, verse))
    }

    /// A whole book walked in step across two schemes
    /// ([`PairedVerses`]`[]`): each unit is the verses on each side that map
    /// only to each other. `book` is a USFM code (`"PSA"`).
    #[wasm_bindgen(unchecked_return_type = "PairedVerses[]")]
    pub fn pairs(&self, from: &str, to: &str, book: &str) -> Result<JsValue, JsError> {
        let (from, to) = (self.named_scheme(from)?, self.named_scheme(to)?);
        let book = versification::book_key(book)
            .ok_or_else(|| JsError::new(&format!("pairs: {book:?} is not a book code")))?;
        versification::pairs_json(&canon::pairs(from, to, book))
    }

    /// Drop a book, its text, and its cached rows. `false` when the id was
    /// never registered.
    pub fn remove(&mut self, id: &str) -> bool {
        self.sous.remove(&BookId::from(id))
    }

    /// One complete corpus publication over every target, in canonical book
    /// order, in raw-book UTF-16 — the buffer `FindingsSnapshot.open` reads.
    ///
    /// A snapshot replaces the previous one whole; row positions are valid
    /// only inside the buffer they came from.
    pub fn publish(&mut self) -> Result<Vec<u8>, JsError> {
        self.sous
            .publish()
            .map_err(|error| JsError::new(&error.to_string()))
    }

    // ── Find ────────────────────────────────────────────────────────────

    /// Every hit of `needle` in ONE registered book's verse-text projection,
    /// as the find buffer ([`crate::find::wire`] and `wasm.md` state the
    /// layout: magic and version, then little-endian `u32`, UTF-16 offsets,
    /// both coordinate spaces per hit).
    ///
    /// ```ts
    /// interface FindOptions {
    ///   caseSensitive?: boolean;                        // default false
    ///   wholeWord?: boolean;                            // default false
    ///   limit?: number;                                 // default 0: no bound
    ///   scope?: "targets" | "references" | "all";       // findAll only; default "targets"
    /// }
    /// find(id: string, needle: string, opts?: FindOptions): Uint8Array;
    /// findAll(needle: string, opts?: FindOptions): Uint8Array;
    /// ```
    ///
    /// The search runs over the PROJECTION — what a reader sees — so a needle
    /// inside a footnote is not found, and a needle that spans one comes back
    /// as one source range per contiguous piece. That is the whole reason the
    /// buffer carries a piece count per hit.
    ///
    /// Literal only: `needle` is never a pattern. `wholeWord` is the words
    /// rule galley restates in `find.md`; `caseSensitive` off is the simple
    /// lowercase fold, not a collator. `limit` bounds hits across the whole
    /// call, and `0` (the default) means no bound. `scope` names ONE book, so
    /// it belongs to `findAll` only — present here it throws. Any registered
    /// book that retains text and a projection may be searched — a target, or
    /// a reference registered with `keepText`. One that retains neither errors
    /// by name, because answering "no hits" would say it was clean.
    pub fn find(
        &mut self,
        id: &str,
        needle: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "FindOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let opts = find::options(opts.as_ref(), "find")?;
        if opts.scope.is_some() {
            return Err(JsError::new("scope applies to findAll, not find"));
        }
        let wanted = self.projected(id)?;
        Ok(self.sous.find(
            &query(needle, opts.case_sensitive, opts.whole_word),
            &[wanted],
            opts.limit,
        ))
    }

    /// The same over every searchable book in `opts.scope`, in canonical book
    /// order — the project-wide find. See [`find`](Self::find) for
    /// `FindOptions`.
    ///
    /// `scope` is `"targets"` (the default when omitted), `"references"`, or
    /// `"all"`, which searches the targets and then the references. A
    /// reference registered without `keepText` is in no scope: it retains
    /// nothing to search, so it is not listed either.
    ///
    /// The buffer's `bookIndex` indexes its own id table, which names every
    /// book searched whether or not it matched, so a consumer never has to ask
    /// a second question to learn which book a hit is in.
    #[wasm_bindgen(js_name = findAll)]
    pub fn find_all(
        &mut self,
        needle: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "FindOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let opts = find::options(opts.as_ref(), "findAll")?;
        let ids: Vec<BookId> = scope_roles(opts.scope, "find")?
            .iter()
            .flat_map(|role| self.sous.pantry().books_with_text(*role))
            .collect();
        Ok(self.sous.find(
            &query(needle, opts.case_sensitive, opts.whole_word),
            &ids,
            opts.limit,
        ))
    }

    // ── The census: what the project holds, without a parse ─────────────

    /// One registered book's census — its chapter rows and verse anchors, off
    /// the `Toc` that `update` built and the Pantry pins.
    ///
    /// Nothing is derived here: no chunk is resolved, no text is read, no wire
    /// is plated. `{ utf16 }` rebases every offset through the book's own
    /// retained table; the default is bytes.
    ///
    /// Read it with `usfm-galley/toc-reader`. The layout is generated from the
    /// same declaration the writer is, so no consumer learns one.
    pub fn toc(
        &self,
        id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "TocOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let utf16 =
            onion_wasm::options::utf16_only(opts.as_ref(), "toc").map_err(|e| JsError::new(&e))?;
        let wanted = BookId::from(id);
        if self.sous.pantry().role(&wanted).is_none() {
            return Err(JsError::new(&format!("no book is registered as {id}")));
        }
        crate::toc::encode(self.sous.pantry(), &[wanted], utf16).map_err(census_refusal)
    }

    /// The same over every registered book in `scope`, in canonical book order
    /// — the project-wide census, and the call that takes one parse per book
    /// off a project's open.
    ///
    /// The scope is wider than `findAll`'s on purpose: a reference that kept no
    /// text still kept its `Toc`, so it is listed. The one thing it cannot
    /// answer is `utf16`, because the table that rebases offsets travels with
    /// the text.
    #[wasm_bindgen(js_name = tocAll)]
    pub fn toc_all(
        &self,
        #[wasm_bindgen(unchecked_optional_param_type = "CensusOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let bag = onion_wasm::options::bag(opts.as_ref(), "tocAll", &["scope", "utf16"])
            .map_err(|e| JsError::new(&e))?;
        let scope = match onion_wasm::options::get(bag.as_ref(), "scope") {
            None => None,
            Some(scope) => Some(
                scope
                    .as_string()
                    .ok_or_else(|| JsError::new("tocAll: scope must be a string"))?,
            ),
        };
        let utf16 = onion_wasm::options::flag(bag.as_ref(), "tocAll", "utf16")
            .map_err(|e| JsError::new(&e))?;
        let ids: Vec<BookId> = scope_roles(scope, "census")?
            .iter()
            .flat_map(|role| self.sous.pantry().books(*role))
            .map(|(id, _)| id.clone())
            .collect();
        crate::toc::encode(self.sous.pantry(), &ids, utf16).map_err(census_refusal)
    }

    /// Where an address is in one registered book's text: found,
    /// missing or ambiguous, never a silent nearest. The rules are
    /// `onion/src/resolve.md`; the answer is a [`Resolution`] in bytes unless
    /// `utf16` asks otherwise.
    ///
    /// A reference registered without `keepText` answers a book, an intro or
    /// chapters from its `Toc`, in bytes; a verse needs the text (segment
    /// letters, the opening walk) and is refused by name.
    #[wasm_bindgen(unchecked_return_type = "Resolution")]
    pub fn resolve(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_param_type = "Address")] address: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "IdOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (utf16, expect) = id_options(opts.as_ref(), "resolve")?;
        let address = onion_wasm::resolution::address(&address).map_err(|e| JsError::new(&e))?;
        let entry = self.current(id, expect, "resolve")?;
        let answer = match entry.text() {
            Ok(text) => entry
                .toc()
                .resolve_with(text, &address, &entry.markers().list()),
            Err(_) => entry.toc().resolve_rows(&address).ok_or_else(|| {
                JsError::new(&format!(
                    "reference {id} retains no text to resolve a verse in; register it with keepText"
                ))
            })?,
        };
        let table = if utf16 {
            Some(entry.utf16().map_err(census_refusal)?)
        } else {
            None
        };
        Ok(onion_wasm::object(&onion_wasm::resolution::json(
            &answer, table,
        )))
    }

    /// [`resolve`](Self::resolve) over text the host holds and has not
    /// registered, with the same options. Over a registered book's exact text
    /// the two doors answer the same, and every address kind answers,
    /// since the text is here.
    #[wasm_bindgen(js_name = resolveOf, unchecked_return_type = "Resolution")]
    pub fn resolve_of(
        &mut self,
        text: &str,
        #[wasm_bindgen(unchecked_param_type = "Address")] address: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "ResolveTextOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (utf16, markers) =
            onion_wasm::options::resolve_text_options(opts.as_ref(), "resolveOf")
                .map_err(|e| JsError::new(&e))?;
        let address = onion_wasm::resolution::address(&address).map_err(|e| JsError::new(&e))?;
        let markers = Markers::from(markers);
        let parsed = self.sous.parsed(
            text,
            crate::onion::wire::ParseOptions {
                toc: true,
                ..Default::default()
            },
            &markers,
        );
        let answer = parsed.toc.as_ref().expect("asked for a toc").resolve_with(
            text,
            &address,
            &markers.list(),
        );
        let table = utf16.then(|| mise::utf16::utf16_table(text.as_bytes()));
        Ok(onion_wasm::object(&onion_wasm::resolution::json(
            &answer,
            table.as_ref(),
        )))
    }

    /// The place at an offset in one registered book's text, as a
    /// `BookAddress`: the introduction, a chapter's head, its title
    /// (verse 0), or the verse whose tile holds the offset, parts included.
    /// The inverse of `resolve`; the offset is in bytes unless `utf16`, and one
    /// outside `0..=len` (or not an integer) is refused.
    #[wasm_bindgen(js_name = addressAt, unchecked_return_type = "BookAddress")]
    pub fn address_at(
        &mut self,
        id: &str,
        offset: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "IdOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (utf16, expect) = id_options(opts.as_ref(), "addressAt")?;
        let entry = self.current(id, expect, "addressAt")?;
        let text = entry.text().map_err(|_| {
            JsError::new(&format!(
                "reference {id} retains no text to place an offset in; register it with keepText"
            ))
        })?;
        let byte = reference::byte_offset(text, offset, utf16, "addressAt")?;
        let (book, address) = entry.toc().address_at(text, byte);
        Ok(onion_wasm::object(
            &reference::book_address(book, &address).to_string(),
        ))
    }

    /// Every place in one registered book, in order (`Place[]`): the
    /// introduction, each chapter's head, each title (verse 0) and each
    /// verse's tile, with the address `addressAt` answers anywhere inside it.
    /// `opening..to` tile the text, so the list is what a host steps through
    /// ("one more above"), groups hunks by, and keys a place on.
    #[wasm_bindgen(unchecked_return_type = "Place[]")]
    pub fn places(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "IdOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (utf16, expect) = id_options(opts.as_ref(), "places")?;
        let entry = self.current(id, expect, "places")?;
        let text = entry.text().map_err(|_| {
            JsError::new(&format!(
                "reference {id} retains no text to list places in; register it with keepText"
            ))
        })?;
        let places = entry.toc().places(text);
        let book = mise::books::BookKey::new(entry.toc().book);
        // The book's own UTF-16 table, as `resolve` reads it: no walk per call.
        let table = if utf16 {
            Some(entry.utf16().map_err(census_refusal)?)
        } else {
            None
        };
        Ok(places_object(book, &places, table))
    }

    /// [`places`](Self::places) over text the host holds and has not
    /// registered, with `resolveOf`'s options.
    #[wasm_bindgen(js_name = placesOf, unchecked_return_type = "Place[]")]
    pub fn places_of(
        &mut self,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "ResolveTextOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (utf16, markers) = onion_wasm::options::resolve_text_options(opts.as_ref(), "placesOf")
            .map_err(|e| JsError::new(&e))?;
        let markers = Markers::from(markers);
        let parsed = self.sous.parsed(
            text,
            crate::onion::wire::ParseOptions {
                toc: true,
                ..Default::default()
            },
            &markers,
        );
        let toc = parsed.toc.as_ref().expect("asked for a toc");
        let table = utf16.then(|| mise::utf16::utf16_table(text.as_bytes()));
        Ok(places_object(
            mise::books::BookKey::new(toc.book),
            &toc.places(text),
            table.as_ref(),
        ))
    }

    /// [`addressAt`](Self::address_at) over text the host holds and has not
    /// registered, with `resolveOf`'s options.
    #[wasm_bindgen(js_name = addressAtOf, unchecked_return_type = "BookAddress")]
    pub fn address_at_of(
        &mut self,
        text: &str,
        offset: f64,
        #[wasm_bindgen(unchecked_optional_param_type = "ResolveTextOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (utf16, markers) =
            onion_wasm::options::resolve_text_options(opts.as_ref(), "addressAtOf")
                .map_err(|e| JsError::new(&e))?;
        let markers = Markers::from(markers);
        let parsed = self.sous.parsed(
            text,
            crate::onion::wire::ParseOptions {
                toc: true,
                ..Default::default()
            },
            &markers,
        );
        let byte = reference::byte_offset(text, offset, utf16, "addressAtOf")?;
        let toc = parsed.toc.as_ref().expect("asked for a toc");
        let (book, address) = toc.address_at(text, byte);
        Ok(onion_wasm::object(
            &reference::book_address(book, &address).to_string(),
        ))
    }

    // ── Match formatting: a target's skeleton made the source's ─────────

    /// One registered book's block structure — either side, and the
    /// whole truth for drawing.
    ///
    /// ```ts
    /// interface Skeleton {
    ///   verses: { sid: string; from: number; to: number; textFrom: number; textTo: number }[];
    ///                  // the \v marker span, and the verse's own text span
    ///   blocks: SkeletonRow[];
    /// }
    /// interface SkeletonRow {
    ///   sid: string; where: "leading" | "inside"; ordinal: number;   // the address
    ///   marker: string;                                              // "q1"
    ///   from: number; to: number;                                    // the marker token's span
    ///   end: number;                          // from..end is the whole block, as onion's tree closes it
    ///   empty: boolean;                       // onion's empty paragraph; a source folds these away
    /// }
    /// ```
    ///
    /// `opts` is an [`OverlayOptions`](Self::overlay) — only `markers` and
    /// `utf16` are read here. A block is
    /// LEADING when it sits in the run immediately before its verse's `\v`
    /// with no verse text between, INSIDE when the verse's own text is above
    /// it; ordinals count from one per address. A `\c`, or a block marker
    /// outside the set, cuts a leading run. Sids read in capitals whatever the
    /// `\id` line's case.
    /// Both lists are in document order. A block ends where its paragraph
    /// closes — a heading or `\c` the marker set leaves out still ends it — so
    /// the next row's `from` is not its end.
    #[wasm_bindgen(unchecked_return_type = "Skeleton")]
    pub fn skeleton(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "OverlayOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (options, utf16) = overlay::options(opts.as_ref(), "skeleton")?;
        let wanted = BookId::from(id);
        let mut skeleton = self.sous.skeleton(&wanted, &options).map_err(door)?;
        let table = self.table(&wanted, utf16)?;
        overlay::rebase_skeleton(&mut skeleton, table.as_ref());
        overlay::json(&skeleton)
    }

    /// The edits that make `targetId`'s skeleton `sourceId`'s, exactly.
    ///
    /// ```ts
    /// interface OverlayOptions {
    ///   markers?: string[];                              // default: onion's paragraph+poetry block set, no titles
    ///   scope?: { chapter: number } | { sid: string };   // default: the whole book
    ///   utf16?: boolean;                                 // default false: byte offsets; true: UTF-16 units, like parse/find
    /// }
    /// ```
    ///
    /// A LEADING source block the target lacks is INSERTED before the verse's
    /// `\v`. An INSIDE one is not: where a verse's text splits is unknowable
    /// across languages, so the translator places it, and `targetNodeFor`
    /// says where. Inside blocks the target already has are respelled to the
    /// source's by ordinal. A target block the source lacks is REMOVED and its
    /// text joins the block before it. `\id mat` pairs with `\id MAT`. Footnotes and
    /// cross-references never cross; their locations are the target's own.
    ///
    /// The transaction is ascending and non-overlapping, so a host applies it
    /// through the document as ONE undo step — it is `onion-wasm`'s own
    /// `Edits`, the class `formatEdits` answers with, so an editor applies an
    /// overlay exactly as it applies a fix. Its spans are BYTES here unless
    /// `utf16` asks otherwise; `formatEdits`'s are always UTF-16.
    pub fn overlay(
        &mut self,
        target_id: &str,
        source_id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "OverlayOptions")] opts: Option<JsValue>,
    ) -> Result<onion_wasm::Edits, JsError> {
        let (options, utf16) = overlay::options(opts.as_ref(), "overlay")?;
        let target = BookId::from(target_id);
        let computed = self
            .sous
            .overlay(&target, &BookId::from(source_id), &options)
            .map_err(door)?;
        let table = self.table(&target, utf16)?;
        Ok(overlay::edits(&computed, table.as_ref()))
    }

    /// The same transaction applied — the target's own bytes under the
    /// source's structure. [`overlay`](Self::overlay) is what an editor wants;
    /// this is for a caller that only needs the string.
    #[wasm_bindgen(js_name = overlayText)]
    pub fn overlay_text(
        &mut self,
        target_id: &str,
        source_id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "OverlayOptions")] opts: Option<JsValue>,
    ) -> Result<String, JsError> {
        let (options, _) = overlay::options(opts.as_ref(), "overlayText")?;
        self.sous
            .overlay_text(&BookId::from(target_id), &BookId::from(source_id), &options)
            .map_err(door)
    }

    /// What the overlay did, and what it declined to do.
    ///
    /// ```ts
    /// interface BlockAddress { sid: string; where: "leading" | "inside"; ordinal: number;
    ///                           marker: string }   // the spelling that position held
    /// interface OverlayReport {
    ///   inserted:  { address: BlockAddress; marker: string; at: number }[];                 // leading blocks added, and blocks respelled
    ///   removed:   { address: BlockAddress; marker: string; from: number; to: number }[];    // target blocks the source lacks
    ///   collapsed: { sid: string; marker: string; count: number }[];                         // source empty-block runs folded to one
    ///   unpaired:  { sid: string; side: "target" | "source"; reason: "absent" | "bridge" | "ambiguous" }[];
    /// }
    /// ```
    ///
    /// An overlay is a SUGGESTION applied on request, never a finding.
    #[wasm_bindgen(js_name = overlayReport, unchecked_return_type = "OverlayReport")]
    pub fn overlay_report(
        &mut self,
        target_id: &str,
        source_id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "OverlayOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        let (options, utf16) = overlay::options(opts.as_ref(), "overlayReport")?;
        let target = BookId::from(target_id);
        let mut report = self
            .sous
            .overlay(&target, &BookId::from(source_id), &options)
            .map_err(door)?
            .report;
        let table = self.table(&target, utf16)?;
        overlay::rebase_report(&mut report, table.as_ref());
        overlay::json(&report)
    }

    /// A SOURCE block's address, answered in the target: where it is, or
    /// where the overlay would put it.
    ///
    /// ```ts
    /// type Equivalent =
    ///   | { found: SkeletonRow }                                            // same address on the other side
    ///   | { absent: true; insertAt: number; where: "leading" | "inside" }   // where overlay would put it
    ///   | { unpaired: true; reason: "absent" | "bridge" | "ambiguous" };    // the verse itself has no pair
    /// ```
    ///
    /// `address.marker` is REQUIRED and is checked against the side the
    /// address was taken from: if that position still exists but now spells
    /// something else, the call THROWS ("… names q2 but the node there is q1
    /// — the address is stale") rather than answering about another node. The
    /// position is still the key; the name is only the check.
    #[wasm_bindgen(js_name = targetNodeFor, unchecked_return_type = "Equivalent")]
    pub fn target_node_for(
        &mut self,
        target_id: &str,
        source_id: &str,
        #[wasm_bindgen(unchecked_param_type = "BlockAddress")] address: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "OverlayOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        self.node_for(target_id, source_id, address, opts, Side::Target)
    }

    /// A TARGET block's address, answered in the source — the mirror of
    /// [`targetNodeFor`](Self::target_node_for), and the same three answers.
    #[wasm_bindgen(js_name = sourceNodeFor, unchecked_return_type = "Equivalent")]
    pub fn source_node_for(
        &mut self,
        target_id: &str,
        source_id: &str,
        #[wasm_bindgen(unchecked_param_type = "BlockAddress")] address: JsValue,
        #[wasm_bindgen(unchecked_optional_param_type = "OverlayOptions")] opts: Option<JsValue>,
    ) -> Result<JsValue, JsError> {
        self.node_for(target_id, source_id, address, opts, Side::Source)
    }

    // ── Judging ─────────────────────────────────────────────────────────

    /// A copy of the settings the next [`publish`](Self::publish) judges with.
    pub fn config(&self) -> SousSettings {
        SousSettings::from(&self.sous.config().1)
    }

    /// Replaces them. No chapter is remapped and no book refolded — judging
    /// reads the config, mapping does not — so a knob flip costs a re-judge.
    #[wasm_bindgen(js_name = setConfig)]
    pub fn set_config(&mut self, settings: SousSettings) {
        let ((), mut substrate, mut words) = *self.sous.config();
        settings.apply(&mut substrate);
        settings.apply(&mut words);
        self.sous.set_config(((), substrate, words));
    }

    // ── Onion products, off the retained copy ───────────────────────────

    /// One registered book's diagnostics, off its retained text.
    ///
    /// Onion has no lint door of its own: a lint report crosses the wall as
    /// the `diagnostics` section of a parse buffer, so this is
    /// [`parse`](Self::parse) with that section alone asked for, read by the
    /// same `reader.ts`.
    pub fn lint(&mut self, id: &str) -> Result<Vec<u8>, JsError> {
        self.book_parse(
            id,
            crate::onion::wire::ParseOptions {
                diagnostics: true,
                ..Default::default()
            },
        )
    }

    /// One registered book, plated — the same buffer `onion_wasm::parse`
    /// returns for that text, with the lex, the tree and the lint walk reused
    /// for every chunk whose bytes did not change.
    ///
    /// Read it with the same `reader.ts` the stateless door's output uses:
    /// nothing here is a new rendering, only a cheaper route to the same
    /// bytes. A book that retains no text refuses.
    pub fn parse(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "ParseOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let opts = onion_wasm::options::parse_options(opts.as_ref(), "parse")
            .map_err(|e| JsError::new(&e))?;
        self.book_parse(id, opts)
    }

    /// One registered book's verse text, off the projection it already
    /// retains — no mask is cut and no text crosses in.
    ///
    /// A reference registered without its text retains no projection and
    /// refuses.
    #[wasm_bindgen(js_name = verseText)]
    pub fn verse_text(&mut self, id: &str) -> Result<String, JsError> {
        let book = self.book(id)?;
        let mask = book.mask().map_err(refusal)?;
        let text = book.text().map_err(refusal)?;
        Ok(mask.text(text.as_bytes()))
    }

    /// One registered book's mask map — which source spans its projection is
    /// made of, in order. The projection is a pure concatenation of those
    /// spans, so a host holding the source rebuilds it from the map alone.
    ///
    /// ```ts
    /// interface MaskOptions {
    ///   recipe?: "verseText" | "structure" | "text";   // default "verseText"
    ///   utf16?: boolean;                               // default false
    /// }
    /// mask(id: string, opts?: MaskOptions): Uint8Array;
    /// maskOf(text: string, opts?: MaskOptions): Uint8Array;
    /// ```
    ///
    /// Each recipe is named for what SURVIVES it: `"verseText"` text inside
    /// verse extents only, `"structure"` the paragraph/chapter/verse skeleton,
    /// `"text"` every text byte anywhere with nothing removed — the cut a diff
    /// run's non-markup bytes are in.
    ///
    /// `"verseText"` is read off the retained projection; the other two cut
    /// the retained text. Same scope as `find`: a book that retains no text
    /// errors by name.
    ///
    /// Read it with `usfm-galley/mask-reader`. The layout is generated from the
    /// same declaration the writer is, so no consumer learns one.
    pub fn mask(
        &mut self,
        id: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "MaskOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let opts = mask::options(opts.as_ref(), "mask", false)?;
        let wanted = self.projected(id)?;
        match opts.recipe {
            Recipe::VerseText => {
                let book = self.book(id)?;
                let cut = book.mask().map_err(refusal)?;
                let (table, source_len) = match opts.utf16 {
                    true => (
                        Some(book.utf16().map_err(refusal)?),
                        book.published_len().map_err(refusal)?,
                    ),
                    false => (None, book.text().map_err(refusal)?.len() as u32),
                };
                Ok(crate::mask::encode(cut, opts.recipe, table, source_len))
            }
            Recipe::Structure | Recipe::Text => {
                let (text, source_len, markers) = {
                    let book = self.book(id)?;
                    let text = book.text().map_err(refusal)?.to_owned();
                    let len = match opts.utf16 {
                        true => book.published_len().map_err(refusal)?,
                        false => text.len() as u32,
                    };
                    (text, len, book.markers().clone())
                };
                let table = self.table(&wanted, opts.utf16)?;
                let cut = self.sous.masked(&text, &opts.recipe.filter(), &markers);
                Ok(crate::mask::encode(
                    &cut,
                    opts.recipe,
                    table.as_ref(),
                    source_len,
                ))
            }
        }
    }

    // ── The same products over loose text ───────────────────────────────

    /// [`parse`](Self::parse) over text the host holds and has not registered
    /// — a preview pane, a file not yet in the project.
    ///
    /// The chunk cache keys on content, so an unregistered copy of a
    /// registered book still hits; what it costs over the id door is the
    /// string crossing the wall.
    #[wasm_bindgen(js_name = parseText)]
    pub fn parse_text(
        &mut self,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "ParseTextOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let (opts, markers) = onion_wasm::options::parse_text_options(opts.as_ref(), "parseText")
            .map_err(|e| JsError::new(&e))?;
        Ok(self.sous.parse(text, opts, &Markers::from(markers)))
    }

    /// The verse text of loose text. See [`parse_text`](Self::parse_text).
    ///
    /// The string alone: a consumer that needs to get back to the source asks
    /// [`mask_of`](Self::mask_of) for the same cut's map.
    #[wasm_bindgen(js_name = verseTextOf)]
    pub fn verse_text_of(
        &mut self,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "LexOptions")] opts: Option<JsValue>,
    ) -> Result<String, JsError> {
        self.text_of(
            text,
            &crate::onion::mask::Filter::verse_text(),
            opts,
            "verseTextOf",
        )
    }

    /// [`mask`](Self::mask) over text the host holds and has not registered,
    /// with the same options. Over a registered book's exact text the two
    /// doors answer the same buffer.
    #[wasm_bindgen(js_name = maskOf)]
    pub fn mask_of(
        &mut self,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "MaskTextOptions")] opts: Option<JsValue>,
    ) -> Result<Vec<u8>, JsError> {
        let opts = mask::options(opts.as_ref(), "maskOf", true)?;
        let cut = self.sous.masked(text, &opts.recipe.filter(), &opts.markers);
        let table = opts
            .utf16
            .then(|| mise::utf16::utf16_table(text.as_bytes()));
        let source_len = match opts.utf16 {
            true => mise::utf16::utf16_len(text.as_bytes()),
            false => text.len() as u32,
        };
        Ok(crate::mask::encode(
            &cut,
            opts.recipe,
            table.as_ref(),
            source_len,
        ))
    }

    /// The structure recipe's text, the verse-text mask's sibling. No book
    /// retains a structure projection, so this door takes text only.
    #[wasm_bindgen(js_name = structureTextOf)]
    pub fn structure_text_of(
        &mut self,
        text: &str,
        #[wasm_bindgen(unchecked_optional_param_type = "LexOptions")] opts: Option<JsValue>,
    ) -> Result<String, JsError> {
        self.text_of(
            text,
            &crate::onion::mask::Filter::structure(),
            opts,
            "structureTextOf",
        )
    }

    // ── Dirty and rework ────────────────────────────────────────────────

    /// Chunk starts plus one checksum each, and no text — the ~1 KB baseline
    /// user land keeps beside a file on disk.
    pub fn fingerprint(&self, text: &str) -> Fingerprint {
        Fingerprint(crate::pantry::fingerprint(text))
    }

    /// Ranges of `text` whose chunk this book's last update never saw — the
    /// chunks a host would have to re-derive, in `text`'s own byte offsets,
    /// as `from, to` pairs.
    ///
    /// `undefined` when the id is not registered, which is the question a
    /// host asks before deciding to register it.
    #[wasm_bindgen(js_name = changedSinceUpdate)]
    pub fn changed_since_update(&self, id: &str, text: &str) -> Option<Vec<u32>> {
        self.sous
            .pantry()
            .changed_since_update(&BookId::from(id), text)
            .map(|ranges| pairs(&ranges))
    }

    // ── Telemetry, not contract ─────────────────────────────────────────

    /// Chunk units computed rather than reused, cumulative.
    pub fn misses(&self) -> f64 {
        self.sous.pantry().chunk_stats().misses as f64
    }

    /// Resident bytes across the whole handle: the Pantry's texts and
    /// products, and the Expediter's own cached rows.
    #[wasm_bindgen(js_name = residentBytes)]
    pub fn resident_bytes(&self) -> f64 {
        self.sous.resident_bytes() as f64
    }

    /// Cached chunk units. Zero for a one-chapter book: galley does not cache
    /// what it cannot reuse.
    #[wasm_bindgen(js_name = entryCount)]
    pub fn entry_count(&self) -> f64 {
        self.sous.pantry().chunk_stats().len as f64
    }

    /// Chapters mapped by the last [`publish`](Self::publish).
    #[wasm_bindgen(js_name = lastMapped)]
    pub fn last_mapped(&self) -> f64 {
        self.sous.last_mapped() as f64
    }

    /// Of those, the ones that kept an observation and re-walked only part.
    #[wasm_bindgen(js_name = lastRemapped)]
    pub fn last_remapped(&self) -> f64 {
        self.sous.last_remapped() as f64
    }

    /// Books rescanned for sites rather than replaying cached rows.
    #[wasm_bindgen(js_name = lastLocated)]
    pub fn last_located(&self) -> f64 {
        self.sous.last_located() as f64
    }

    /// Targets re-paired against their declared source.
    #[wasm_bindgen(js_name = lastPaired)]
    pub fn last_paired(&self) -> f64 {
        self.sous.last_paired() as f64
    }

    /// Declared sources the source-copy lane would have read and could not,
    /// because they were registered while `settings.source_copy` was off and so
    /// kept no word lane.
    ///
    /// Nonzero after turning the lane on means "re-send those references'
    /// text", not "nothing was found".
    #[wasm_bindgen(js_name = lastWordlessReferences)]
    pub fn last_wordless_references(&self) -> f64 {
        self.sous.last_wordless_references() as f64
    }

    /// Whether a reference registered from now on keeps the name lane
    /// `names()` checks spellings against. One registered before keeps what
    /// it had until its text is sent again.
    #[wasm_bindgen(js_name = keepReferenceNames)]
    pub fn keep_reference_names(&mut self, on: bool) {
        self.sous.keep_reference_names(on);
    }

    /// Spellings of one name across the targets ([`NamesResult`]), checked
    /// against each book's reference where one kept the name lane. Never
    /// published: a reviewer asks for it.
    #[wasm_bindgen(unchecked_return_type = "NamesResult")]
    pub fn names(&self) -> Result<JsValue, JsError> {
        let report = self
            .sous
            .names(&sous_core::names::NameConfig::default())
            .map_err(|error| JsError::new(&error.to_string()))?;
        names::names_json(&report)
    }

    /// Ids of the target books the last publication left out because their
    /// text is not analyzable; `lastSkippedReasons()` holds why, index for
    /// index. Every other book published.
    #[wasm_bindgen(js_name = lastSkippedBooks)]
    pub fn last_skipped_books(&self) -> Vec<String> {
        self.sous
            .last_skipped_books()
            .iter()
            .map(|(id, _)| id.as_str().to_string())
            .collect()
    }

    /// Why each of `lastSkippedBooks()` was left out, in the same order, as
    /// text such as "chapter 1 overlaps an earlier chapter".
    #[wasm_bindgen(js_name = lastSkippedReasons)]
    pub fn last_skipped_reasons(&self) -> Vec<String> {
        self.sous
            .last_skipped_books()
            .iter()
            .map(|(_, error)| error.to_string())
            .collect()
    }
}

impl Galley {
    /// A handle bounded at `budget` bytes — [`new`](Self::new) without the
    /// options object, for a Rust caller.
    pub fn with_budget(budget: usize) -> Galley {
        Galley {
            sous: Expediter::new(Brigade::default(), budget),
        }
    }

    /// [`updateReference`](Self::update_reference) with `keepText` as a Rust
    /// argument.
    pub fn update_reference_with(
        &mut self,
        id: &str,
        text: &str,
        keep_text: bool,
    ) -> Result<String, JsError> {
        self.register(
            id,
            Role::Reference,
            retention(keep_text),
            Markers::Global,
            text,
        )
    }

    fn register(
        &mut self,
        id: &str,
        role: Role,
        retain: Retain,
        markers: Markers,
        text: &str,
    ) -> Result<String, JsError> {
        self.sous
            .update_with_markers(id, role, retain, markers, text)
            .map(|key| key.to_string())
            .map_err(|error| JsError::new(&error.to_string()))
    }

    /// One recipe's text over loose text, for the `…TextOf` doors.
    fn text_of(
        &mut self,
        text: &str,
        filter: &crate::onion::mask::Filter,
        opts: Option<JsValue>,
        door: &str,
    ) -> Result<String, JsError> {
        let markers =
            onion_wasm::options::lex_options(opts.as_ref(), door).map_err(|e| JsError::new(&e))?;
        let mask = self.sous.masked(text, filter, &Markers::from(markers));
        Ok(mask.text(text.as_bytes()))
    }

    /// [`parse`](Self::parse) over engine options, for a Rust caller.
    pub fn parse_with(
        &mut self,
        id: &str,
        opts: crate::onion::wire::ParseOptions,
    ) -> Result<Vec<u8>, JsError> {
        self.book_parse(id, opts)
    }

    /// [`parseText`](Self::parse_text) over engine options, for a Rust caller.
    pub fn parse_text_with(
        &mut self,
        text: &str,
        opts: crate::onion::wire::ParseOptions,
    ) -> Vec<u8> {
        self.sous.parse(text, opts, &Markers::Global)
    }

    /// One registered book that retains a verse-text projection, or the
    /// refusal naming the argument that would fix it.
    ///
    /// Shared by the doors that read the projection — find and the mask map —
    /// because answering "nothing here" for a book that retains nothing would
    /// say it was clean.
    fn projected(&self, id: &str) -> Result<BookId, JsError> {
        let wanted = BookId::from(id);
        if self.sous.pantry().searchable(&wanted) {
            return Ok(wanted);
        }
        Err(JsError::new(&match self.sous.pantry().role(&wanted) {
            None => format!("no book is registered as {id}"),
            Some(Role::Reference) => {
                format!("reference {id} retains no text; register it with keepText")
            }
            Some(Role::Target) => format!("target {id} retains no verse-text projection"),
        }))
    }

    /// One registered book, or the refusal an unknown id earns.
    /// Records a registration's `versification`, when it named one.
    fn declare(
        &mut self,
        id: &str,
        declared: Option<crate::versification::Declared>,
    ) -> Result<(), JsError> {
        match declared {
            Some(declared) => self
                .sous
                .declare(id, Some(declared))
                .map_err(|error| JsError::new(&error.to_string())),
            None => Ok(()),
        }
    }

    /// An unknown scheme name refused before anything is registered.
    fn check_declaration(
        &self,
        declared: Option<&crate::versification::Declared>,
    ) -> Result<(), JsError> {
        match declared {
            Some(crate::versification::Declared::Scheme(name)) => {
                self.named_scheme(name).map(|_| ())
            }
            _ => Ok(()),
        }
    }

    /// A built-in or defined scheme by name, or an error listing the
    /// built-in ones.
    fn named_scheme(&self, name: &str) -> Result<&canon::Scheme, JsError> {
        self.sous.versification().scheme(name).ok_or_else(|| {
            JsError::new(&crate::versification::UnknownScheme(name.to_owned()).to_string())
        })
    }

    /// A registered book, refused when the host `expect`ed other text: the
    /// id doors' guard against an id re-registered since the host last looked.
    fn current(&mut self, id: &str, expect: Option<u64>, door: &str) -> Result<Entry<'_>, JsError> {
        let entry = self.book(id)?;
        match expect {
            Some(want) if entry.source_hash() != want => Err(JsError::new(&format!(
                "{door}: {id} is stale: it holds text with sourceHash {:#x}, not {want:#x}",
                entry.source_hash()
            ))),
            _ => Ok(entry),
        }
    }

    fn book(&mut self, id: &str) -> Result<Entry<'_>, JsError> {
        self.sous
            .book(&BookId::from(id))
            .ok_or_else(|| JsError::new(&format!("no book is registered as {id}")))
    }

    /// Shared by the two node doors, which differ only in which side answers.
    fn node_for(
        &mut self,
        target_id: &str,
        source_id: &str,
        address: JsValue,
        opts: Option<JsValue>,
        want: Side,
    ) -> Result<JsValue, JsError> {
        let name = match want {
            Side::Target => "targetNodeFor",
            Side::Source => "sourceNodeFor",
        };
        let (options, utf16) = overlay::options(opts.as_ref(), name)?;
        let address = overlay::address(&address)?;
        let target = BookId::from(target_id);
        let source = BookId::from(source_id);
        let mut answer = self
            .sous
            .node_for(&target, &source, &address, &options, want)
            .map_err(door)?;
        // The answer's offsets are in the side that answered.
        let named = match want {
            Side::Target => target,
            Side::Source => source,
        };
        let table = self.table(&named, utf16)?;
        overlay::rebase_equivalent(&mut answer, table.as_ref());
        overlay::json(&answer)
    }

    /// One book's byte → UTF-16 table, cloned only when a caller asked for
    /// UTF-16 offsets; `None` is the byte answer the doors default to.
    fn table(&mut self, id: &BookId, utf16: bool) -> Result<Option<Utf16Table>, JsError> {
        if !utf16 {
            return Ok(None);
        }
        Ok(Some(
            self.book(id.as_str())?.utf16().map_err(refusal)?.clone(),
        ))
    }

    fn book_parse(
        &mut self,
        id: &str,
        opts: crate::onion::wire::ParseOptions,
    ) -> Result<Vec<u8>, JsError> {
        // Through the coordinator, so a book with a declared scheme carries
        // its versification findings in the same diagnostics section.
        self.sous
            .book_parse(&BookId::from(id), opts)
            .ok_or_else(|| JsError::new(&format!("no book is registered as {id}")))?
            .map_err(refusal)
    }
}

/// What `keepText` asks a reference to retain.
fn retention(keep_text: bool) -> Retain {
    match keep_text {
        true => Retain::Text,
        false => Retain::ProductsOnly,
    }
}

/// An overlay refusal, as the JS error carrying its text.
fn door(error: crate::overlay::OverlayError) -> JsError {
    JsError::new(&error.to_string())
}

/// `Place[]`, in UTF-16 code units when a `table` is given. Written as JSON
/// by hand and parsed once on the JS side: a serde `Value` per place cost
/// three times the parse on a whole Psalter. The address shape is
/// `resolution::address_json`'s with its `book`, which the conformance
/// script holds to `addressAt`'s.
fn places_object(
    book: mise::books::BookKey,
    places: &[crate::onion::resolve::Place],
    table: Option<&mise::utf16::Utf16Table>,
) -> JsValue {
    use crate::onion::resolve::{Address, Point};
    use std::fmt::Write;
    let at = |byte: u32| table.map_or(byte, |table| table.to_utf16(byte));
    let point = |out: &mut String, point: &Point| {
        let _ = write!(
            out,
            r#"{{"chapter":{},"verse":{}"#,
            point.chapter, point.verse
        );
        if let Some(segment) = &point.segment {
            let _ = write!(out, r#","segment":"{segment}""#);
        }
        out.push('}');
    };
    // Escaped once: a malformed `\id` can put anything in the code.
    let book = serde_json::to_string(&book.to_string()).expect("a string serializes");
    let mut out = String::with_capacity(places.len() * 150);
    out.push('[');
    for (n, place) in places.iter().enumerate() {
        if n > 0 {
            out.push(',');
        }
        out.push_str(r#"{"address":{"#);
        match &place.address {
            Address::Book => out.push_str(r#""kind":"book""#),
            Address::Intro => out.push_str(r#""kind":"intro""#),
            Address::Chapters { from, to } => {
                let _ = write!(out, r#""kind":"chapters","from":{from},"to":{to}"#);
            }
            Address::Verses { from, to } => {
                out.push_str(r#""kind":"verses","from":"#);
                point(&mut out, from);
                out.push_str(r#","to":"#);
                point(&mut out, to);
            }
        }
        let _ = write!(
            out,
            r#","book":{book}}},"from":{},"to":{},"opening":{}}}"#,
            at(place.from),
            at(place.to),
            at(place.opening)
        );
    }
    out.push(']');
    onion_wasm::object(&out)
}

/// `{ utf16?, expect? }`: the options every id door that answers a place
/// takes. `expect` is the `sourceHash` (onion's `xxh3Text` of the text) the
/// host believes the id holds; a door refuses when it holds other text.
pub(crate) fn id_options(
    opts: Option<&JsValue>,
    door: &str,
) -> Result<(bool, Option<u64>), JsError> {
    let bag =
        onion_wasm::options::bag(opts, door, &["utf16", "expect"]).map_err(|e| JsError::new(&e))?;
    let utf16 =
        onion_wasm::options::flag(bag.as_ref(), door, "utf16").map_err(|e| JsError::new(&e))?;
    let expect = match onion_wasm::options::get(bag.as_ref(), "expect") {
        None => None,
        Some(hash) => Some(u64::try_from(hash).map_err(|_| {
            JsError::new(&format!(
                "{door}: expect is a sourceHash, the bigint xxh3Text answers"
            ))
        })?),
    };
    Ok((utf16, expect))
}

/// The census's one refusal, naming the argument that fixes it rather than
/// the state that caused it — the shape `find` set for a book that retains
/// too little to answer.
fn census_refusal(error: crate::pantry::PantryError) -> JsError {
    match error {
        crate::pantry::PantryError::NoProjection { id } => JsError::new(&format!(
            "{id} retains no UTF-16 table; register it with keepText, or ask for byte offsets"
        )),
        other => refusal(other),
    }
}

/// A Pantry refusal, as the JS error carrying its text.
fn refusal(error: crate::pantry::PantryError) -> JsError {
    JsError::new(&error.to_string())
}

/// Byte ranges as the flat `from, to` pairs a `Uint32Array` carries.
fn pairs(ranges: &[core::ops::Range<u32>]) -> Vec<u32> {
    ranges
        .iter()
        .flat_map(|range| [range.start, range.end])
        .collect()
}

/// One book's chunk starts and their checksums — no text, ~1 KB, opaque.
///
/// Dirty and rework are two questions, and this answers both separately:
/// [`differs_from`](Self::differs_from) is positional, so a chapter that only
/// moved is dirty; [`changed_chunks`](Self::changed_chunks) is set membership
/// over the checksums, so that same chapter needs no rework.
///
/// A handle, so JS frees it: `print.free()` when the baseline is dropped.
#[wasm_bindgen]
pub struct Fingerprint(crate::pantry::Fingerprint);

#[wasm_bindgen]
impl Fingerprint {
    /// Whether the two byte strings differ at all.
    #[wasm_bindgen(js_name = differsFrom)]
    pub fn differs_from(&self, current: &Fingerprint) -> bool {
        self.0.differs_from(&current.0)
    }

    /// Ranges of `current`'s text whose chunk this fingerprint never saw, as
    /// flat `from, to` pairs.
    #[wasm_bindgen(js_name = changedChunks)]
    pub fn changed_chunks(&self, current: &Fingerprint) -> Vec<u32> {
        pairs(&self.0.changed_chunks(&current.0))
    }

    /// Chunks in the text this fingerprint was taken from.
    #[wasm_bindgen(js_name = chunkCount)]
    pub fn chunk_count(&self) -> u32 {
        self.0.chunk_count() as u32
    }
}
