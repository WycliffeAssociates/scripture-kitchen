/* tslint:disable */
/* eslint-disable */

/** A `\category` word, as the USFM spec spells it. */
export type CustomMarkerCategory =
| "header" | "title" | "introduction" | "sectionpara" | "versepara" | "list" | "otherpara"
| "crossreference" | "footnote"
| "char" | "introchar" | "listchar" | "footnotechar" | "crossreferencechar"
| "milestone" | "attribute" | "cell" | "standalone" | "internal";

/** One user `\z` marker. */
export interface CustomMarker {
    name: string;
    category: CustomMarkerCategory;
    /** The `markers.ext` description; shown, never lexed by. */
    description?: string;
    /** The attribute names `markers.ext` lists; shown, never lexed by. */
    attributes?: readonly string[];
}

/** An entry a list could not keep. `line` only where a file gave one. */
export interface MalformedCustomMarker {
    name?: string;
    reason: string;
    line?: number;
}

declare const customMarkersBrand: unique symbol;

/** A judged list, from `customMarkers` or `customMarkersFromMarkersExt`. */
export type CustomMarkers = {
    /** The entries kept; every door lexes by exactly these. */
    readonly markers: readonly CustomMarker[];
    readonly relaxZPrefix: boolean;
    /** The entries refused, and why. */
    readonly malformed: readonly MalformedCustomMarker[];
} & { readonly [customMarkersBrand]: "CustomMarkers" };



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
    /** The project's books, which win a prefix tie (`phi` is PHM when only PHM is held). */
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



/** `parse`'s options, and `Galley.parse`/`parseText`'s. Every key defaults to false. */
export interface ParseOptions {
    /** Run the lint walk. The one expensive optional. */
    diagnostics?: boolean;
    /** Build the chapter and verse index. Cheap, and needs no tree. */
    toc?: boolean;
    /** Emit every offset as a UTF-16 code unit instead of a byte. */
    utf16?: boolean;
}

/** The list a door that takes text lexes `\z` markers by. */
export interface LexOptions {
    /** Default: the list `setCustomMarkers` installed. */
    customMarkers?: CustomMarkers;
}

/** `parse(text, opts)`, and galley's `parseText`. */
export interface ParseTextOptions extends ParseOptions, LexOptions {}

/** `diff`'s options. */
export interface DiffOptions extends LexOptions {
    /** The runs a changed unit is highlighted by: UAX-29 words, graphemes, or none. */
    text: "none" | "words" | "chars";
    /** Send unchanged units too, in their places; default false. */
    unchanged?: boolean;
}

/** `attrs`'s options. */
export interface AttrsOptions {
    /** `from`/`to` and every word returned are UTF-16 code units; default bytes. */
    utf16?: boolean;
}

/** galley's `resolve(id, address, opts)`. */
export interface ResolveOptions {
    /** Offsets as UTF-16 code units; default bytes. */
    utf16?: boolean;
}

/** `resolve(text, address, opts)`, and galley's `resolveOf`. */
export interface ResolveTextOptions extends ResolveOptions, LexOptions {}

/** A place in scripture, Sefer's `Address`. A `book` key is read past: the book is the caller's to match. */
export type Address =
| { kind: "book" }
| { kind: "intro" }
| { kind: "chapters"; from: number; to: number }
| { kind: "verses"; from: AddressPoint; to: AddressPoint };

export interface AddressPoint {
    chapter: number;
    verse: number;
    /** `a` in `3a`; absent for the whole verse. */
    segment?: string;
}

/** `diff`'s answer: every changed unit (and with `unchanged`, every unit), in the
 * current document's order. Spans are UTF-16 offsets into each side's own text. */
export interface DiffSkeleton {
    baselineLen: number;
    currentLen: number;
    unchangedCount: number;
    units: DiffUnit[];
}

export interface DiffUnit {
    /** Opaque: decisions name it, nothing parses it. */
    unitId: string;
    kind: "shared" | "added" | "deleted" | "coalesced";
    status: "unchanged" | "modified" | "added" | "deleted";
    baselineSid: string | null;
    currentSid: string | null;
    baseline: [number, number];
    current: [number, number];
    relabeled: boolean;
    baselineCount: number;
    currentCount: number;
    isDup: boolean;
    coveredBy: { sid: string; side: "baseline" | "current" } | null;
    isWhitespaceChange: boolean;
    isUsfmStructureChange: boolean;
    /** Present only when `text` asked for runs and the unit has any. */
    text?: { baseline: DiffRun[]; current: DiffRun[] };
}

export interface DiffRun {
    from: number;
    to: number;
    kind: "unchanged" | "added" | "removed";
    what: "markup" | "text" | "whitespace";
    note: boolean;
}

/** `merge`'s choices: unit id to the side it keeps. */
export type Decisions = Record<string, "baseline" | "current">;

/** What `resolve` answers. Offsets are half-open. */
export type Resolution =
| { found: { from: number; to: number; opening: number; covers: Address; coarser: boolean; para?: { from: number; to: number } } }
| { missing: "intro" | "chapter" | "verse"; within?: { from: number; to: number } }
| { ambiguous: { from: number; to: number; opening: number; para?: { from: number; to: number } }[] };

/** `customMarkers`'s options. */
export interface CustomMarkerOptions {
    /** Admit a legacy name without the `z` that the spec does not define. */
    relaxZPrefix?: boolean;
}



/**
 * A citation reader: what a person types in a go-to box or a note, read
 * against the book names it was made with. Make one per project (and
 * language), then `read` on every keystroke.
 */
export class Citations {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Every book the words before the numbers could mean, in canon order:
     * a filter under a go-to box. `"john 3"` lists JHN, 1JN, 2JN and 3JN (and
     * REV, "Revelation of John"). No peripheral or XXA–XXG unless `books`
     * listed it or `peripherals` asked.
     */
    booksMatching(text: string): string[];
    /**
     * `names`: per book code, what the project calls it in any language it
     * names books in, and registered abbreviations (`{ MAT: ["Mateo", "Mt"] }`).
     * `intro`: words for the introduction (`["introducción"]`). `books`: codes
     * the project holds outside the 66 and the deuterocanon (a peripheral like
     * `FRT`, a `\z` book): named, and offered by `booksMatching`.
     * `peripherals: true` offers every book there, XXA–XXG included.
     */
    constructor(opts?: CitationNames);
    /**
     * `{ ok: true, text, addresses, assumed }` or `{ ok: false, text,
     * problem, word? }`, as Sefer's `Citation`. `grammar` is `"navigation"`
     * (the default: prefixes, `3,1` as `3:1`) or `"prose"`; `held` is the
     * project's books, which win a prefix tie.
     */
    read(text: string, opts?: CiteOptions): Citation;
}

/**
 * One transaction of proposed splices: `[from, to]` pairs, one concatenated
 * ASCII insert blob, one length per edit.
 *
 * The same shape a fix crosses in — an editor session applies both the same
 * way, and `lens[i] == 0` is a pure deletion. `spans` and `lens` are always
 * in the SAME unit, because `lens` slices `text` at offsets `spans` place:
 * the formatter's doors here answer in UTF-16 throughout, and a producer in
 * another crate names its own unit (`galley`'s overlay answers bytes unless
 * asked for UTF-16).
 *
 * **At most one edit per position.** A pure insert landing where the edit
 * before it ends is folded into that edit, so an applier's order among
 * same-position edits can never matter:
 *
 * ```text
 * engine    [66,66) "\n\q2"  [66,66) "\n\q3"  [66,66) "\n\q4"
 * crosses   [66,66) "\n\q2\n\q3\n\q4"
 * ```
 *
 * Applied either way the text is the same; only the entry count differs.
 */
export class Edits {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly lens: Uint32Array;
    readonly spans: Uint32Array;
    readonly text: string;
}

/**
 * One book's chunk starts and their checksums — no text, ~1 KB, opaque.
 *
 * Dirty and rework are two questions, and this answers both separately:
 * [`differs_from`](Self::differs_from) is positional, so a chapter that only
 * moved is dirty; [`changed_chunks`](Self::changed_chunks) is set membership
 * over the checksums, so that same chapter needs no rework.
 *
 * A handle, so JS frees it: `print.free()` when the baseline is dropped.
 */
export class Fingerprint {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    /**
     * Ranges of `current`'s text whose chunk this fingerprint never saw, as
     * flat `from, to` pairs.
     */
    changedChunks(current: Fingerprint): Uint32Array;
    /**
     * Chunks in the text this fingerprint was taken from.
     */
    chunkCount(): number;
    /**
     * Whether the two byte strings differ at all.
     */
    differsFrom(current: Fingerprint): boolean;
}

/**
 * The formatter's switches, defaulted to [`FormatOptions::default`].
 *
 * A tagged struct rather than a dozen positional booleans: the `.d.ts` names
 * each switch, and adding one later does not renumber a call site.
 */
export class FormatOpts {
    free(): void;
    [Symbol.dispose](): void;
    constructor();
    /**
     * The list the text lexes `\z` markers by, instead of the one
     * `setCustomMarkers` installed. Throws where a door refuses its
     * `customMarkers` option.
     */
    setCustomMarkers(markers: CustomMarkers): void;
    /**
     * Marker names, no backslash, comma-separated — `"s5"` for the
     * unfoldingWord chunk marker. Every occurrence is deleted outright.
     */
    setRemoveMarkers(names: string): void;
    /**
     * Lint codes (the `diagnostics.json` indices) whose existing fixes join
     * the format transaction. An index naming no code is ignored.
     */
    setRepairs(codes: Uint32Array): void;
    block_marker_own_line: boolean;
    bridge_empty_verses: boolean;
    /**
     * 0 = keep a break on a character-marker boundary, 1 = join it into a
     * space (the aligned-corpus shape).
     */
    char_marker_breaks: number;
    collapse_blank_lines: boolean;
    dedupe_verse_number: boolean;
    delimiter_single: boolean;
    designator_ws_single: boolean;
    marker_ws_at_line_start: boolean;
    /**
     * 0 = LF, 1 = CRLF.
     */
    newline: number;
    normalize_newlines: boolean;
    trim_text_edges: boolean;
    /**
     * 0 = keep the line break in front of a `\v` (the default: one verse
     * per line), 1 = fold it into a space.
     */
    verse_breaks: number;
}

/**
 * The corpus, resident: one [`Expediter`], one Pantry, one snapshot out.
 *
 * One per project, not per document. Books go in whole by caller id and come
 * back as one complete publication; the Pantry inside owns the chunk cache,
 * so the onion methods read the same warm chunks the analysis does.
 */
export class Galley {
    free(): void;
    [Symbol.dispose](): void;
    /**
     * The place at an offset in one registered book's text, as a
     * `BookAddress`: the introduction, a chapter's head, its title
     * (verse 0), or the verse whose tile holds the offset, parts included.
     * The inverse of `resolve`; the offset is in bytes unless `utf16`, and one
     * outside `0..=len` (or not an integer) is refused.
     */
    addressAt(id: string, offset: number, opts?: IdOptions): BookAddress;
    /**
     * [`addressAt`](Self::address_at) over text the host holds and has not
     * registered, with `resolveOf`'s options.
     */
    addressAtOf(text: string, offset: number, opts?: ResolveTextOptions): BookAddress;
    /**
     * Ranges of `text` whose chunk this book's last update never saw — the
     * chunks a host would have to re-derive, in `text`'s own byte offsets,
     * as `from, to` pairs.
     *
     * `undefined` when the id is not registered, which is the question a
     * host asks before deciding to register it.
     */
    changedSinceUpdate(id: string, text: string): Uint32Array | undefined;
    /**
     * A copy of the settings the next [`publish`](Self::publish) judges with.
     */
    config(): SousSettings;
    /**
     * Adds a project's own versification scheme, by name, from a Copenhagen
     * mapping object (`JSON.parse` of a `.json` mapping, such as one
     * converted from a Paratext `.vrs`). Replaces one defined under the same
     * name; a built-in name (`"ulb"`) is refused. Every entry is checked, and
     * the first bad one throws, naming it.
     */
    defineScheme(name: string, mapping: VersificationMapping): void;
    /**
     * Cached chunk units. Zero for a one-chapter book: galley does not cache
     * what it cannot reuse.
     */
    entryCount(): number;
    /**
     * Every hit of `needle` in ONE registered book's verse-text projection,
     * as the find buffer ([`crate::find::wire`] and `wasm.md` state the
     * layout: magic and version, then little-endian `u32`, UTF-16 offsets,
     * both coordinate spaces per hit).
     *
     * ```ts
     * interface FindOptions {
     *   caseSensitive?: boolean;                        // default false
     *   wholeWord?: boolean;                            // default false
     *   limit?: number;                                 // default 0: no bound
     *   scope?: "targets" | "references" | "all";       // findAll only; default "targets"
     * }
     * find(id: string, needle: string, opts?: FindOptions): Uint8Array;
     * findAll(needle: string, opts?: FindOptions): Uint8Array;
     * ```
     *
     * The search runs over the PROJECTION — what a reader sees — so a needle
     * inside a footnote is not found, and a needle that spans one comes back
     * as one source range per contiguous piece. That is the whole reason the
     * buffer carries a piece count per hit.
     *
     * Literal only: `needle` is never a pattern. `wholeWord` is the words
     * rule galley restates in `find.md`; `caseSensitive` off is the simple
     * lowercase fold, not a collator. `limit` bounds hits across the whole
     * call, and `0` (the default) means no bound. `scope` names ONE book, so
     * it belongs to `findAll` only — present here it throws. Any registered
     * book that retains text and a projection may be searched — a target, or
     * a reference registered with `keepText`. One that retains neither errors
     * by name, because answering "no hits" would say it was clean.
     */
    find(id: string, needle: string, opts?: FindOptions): Uint8Array;
    /**
     * The same over every searchable book in `opts.scope`, in canonical book
     * order — the project-wide find. See [`find`](Self::find) for
     * `FindOptions`.
     *
     * `scope` is `"targets"` (the default when omitted), `"references"`, or
     * `"all"`, which searches the targets and then the references. A
     * reference registered without `keepText` is in no scope: it retains
     * nothing to search, so it is not listed either.
     *
     * The buffer's `bookIndex` indexes its own id table, which names every
     * book searched whether or not it matched, so a consumer never has to ask
     * a second question to learn which book a hit is in.
     */
    findAll(needle: string, opts?: FindOptions): Uint8Array;
    /**
     * Chunk starts plus one checksum each, and no text — the ~1 KB baseline
     * user land keeps beside a file on disk.
     */
    fingerprint(text: string): Fingerprint;
    /**
     * Whether a reference registered from now on keeps the name lane
     * `names()` checks spellings against. One registered before keeps what
     * it had until its text is sent again.
     */
    keepReferenceNames(on: boolean): void;
    /**
     * Books rescanned for sites rather than replaying cached rows.
     */
    lastLocated(): number;
    /**
     * Chapters mapped by the last [`publish`](Self::publish).
     */
    lastMapped(): number;
    /**
     * Targets re-paired against their declared source.
     */
    lastPaired(): number;
    /**
     * Of those, the ones that kept an observation and re-walked only part.
     */
    lastRemapped(): number;
    /**
     * Ids of the target books the last publication left out because their
     * text is not analyzable; `lastSkippedReasons()` holds why, index for
     * index. Every other book published.
     */
    lastSkippedBooks(): string[];
    /**
     * Why each of `lastSkippedBooks()` was left out, in the same order, as
     * text such as "chapter 1 overlaps an earlier chapter".
     */
    lastSkippedReasons(): string[];
    /**
     * Declared sources the source-copy lane would have read and could not,
     * because they were registered while `settings.source_copy` was off and so
     * kept no word lane.
     *
     * Nonzero after turning the lane on means "re-send those references'
     * text", not "nothing was found".
     */
    lastWordlessReferences(): number;
    /**
     * One registered book's diagnostics, off its retained text.
     *
     * Onion has no lint door of its own: a lint report crosses the wall as
     * the `diagnostics` section of a parse buffer, so this is
     * [`parse`](Self::parse) with that section alone asked for, read by the
     * same `reader.ts`.
     */
    lint(id: string): Uint8Array;
    /**
     * Where `verse` (`"GEN 31:55"`), numbered by scheme `from`, is under
     * scheme `to` ([`MappedVerse`]). Either name may be a built-in
     * or a defined scheme.
     */
    mapVerse(from: string, to: string, verse: string): MappedVerse;
    /**
     * One registered book's mask map — which source spans its projection is
     * made of, in order. The projection is a pure concatenation of those
     * spans, so a host holding the source rebuilds it from the map alone.
     *
     * ```ts
     * interface MaskOptions {
     *   recipe?: "verseText" | "structure" | "text";   // default "verseText"
     *   utf16?: boolean;                               // default false
     * }
     * mask(id: string, opts?: MaskOptions): Uint8Array;
     * maskOf(text: string, opts?: MaskOptions): Uint8Array;
     * ```
     *
     * Each recipe is named for what SURVIVES it: `"verseText"` text inside
     * verse extents only, `"structure"` the paragraph/chapter/verse skeleton,
     * `"text"` every text byte anywhere with nothing removed — the cut a diff
     * run's non-markup bytes are in.
     *
     * `"verseText"` is read off the retained projection; the other two cut
     * the retained text. Same scope as `find`: a book that retains no text
     * errors by name.
     *
     * Read it with `usfm-galley/mask-reader`. The layout is generated from the
     * same declaration the writer is, so no consumer learns one.
     */
    mask(id: string, opts?: MaskOptions): Uint8Array;
    /**
     * [`mask`](Self::mask) over text the host holds and has not registered,
     * with the same options. Over a registered book's exact text the two
     * doors answer the same buffer.
     */
    maskOf(text: string, opts?: MaskTextOptions): Uint8Array;
    /**
     * Chunk units computed rather than reused, cumulative.
     */
    misses(): number;
    /**
     * Spellings of one name across the targets ([`NamesResult`]), checked
     * against each book's reference where one kept the name lane. Never
     * published: a reviewer asks for it.
     */
    names(): NamesResult;
    /**
     * `{ budgetBytes? }` bounds resident products; omit it for 16 MB.
     */
    constructor(opts?: GalleyOptions);
    /**
     * The edits that make `targetId`'s skeleton `sourceId`'s, exactly.
     *
     * ```ts
     * interface OverlayOptions {
     *   markers?: string[];                              // default: onion's paragraph+poetry block set, no titles
     *   scope?: { chapter: number } | { sid: string };   // default: the whole book
     *   utf16?: boolean;                                 // default false: byte offsets; true: UTF-16 units, like parse/find
     * }
     * ```
     *
     * A LEADING source block the target lacks is INSERTED before the verse's
     * `\v`. An INSIDE one is not: where a verse's text splits is unknowable
     * across languages, so the translator places it, and `targetNodeFor`
     * says where. Inside blocks the target already has are respelled to the
     * source's by ordinal. A target block the source lacks is REMOVED and its
     * text joins the block before it. `\id mat` pairs with `\id MAT`. Footnotes and
     * cross-references never cross; their locations are the target's own.
     *
     * The transaction is ascending and non-overlapping, so a host applies it
     * through the document as ONE undo step — it is `onion-wasm`'s own
     * `Edits`, the class `formatEdits` answers with, so an editor applies an
     * overlay exactly as it applies a fix. Its spans are BYTES here unless
     * `utf16` asks otherwise; `formatEdits`'s are always UTF-16.
     */
    overlay(target_id: string, source_id: string, opts?: OverlayOptions): Edits;
    /**
     * What the overlay did, and what it declined to do.
     *
     * ```ts
     * interface BlockAddress { sid: string; where: "leading" | "inside"; ordinal: number;
     *                           marker: string }   // the spelling that position held
     * interface OverlayReport {
     *   inserted:  { address: BlockAddress; marker: string; at: number }[];                 // leading blocks added, and blocks respelled
     *   removed:   { address: BlockAddress; marker: string; from: number; to: number }[];    // target blocks the source lacks
     *   collapsed: { sid: string; marker: string; count: number }[];                         // source empty-block runs folded to one
     *   unpaired:  { sid: string; side: "target" | "source"; reason: "absent" | "bridge" | "ambiguous" }[];
     * }
     * ```
     *
     * An overlay is a SUGGESTION applied on request, never a finding.
     */
    overlayReport(target_id: string, source_id: string, opts?: OverlayOptions): OverlayReport;
    /**
     * The same transaction applied — the target's own bytes under the
     * source's structure. [`overlay`](Self::overlay) is what an editor wants;
     * this is for a caller that only needs the string.
     */
    overlayText(target_id: string, source_id: string, opts?: OverlayOptions): string;
    /**
     * A whole book walked in step across two schemes
     * ([`PairedVerses`]`[]`): each unit is the verses on each side that map
     * only to each other. `book` is a USFM code (`"PSA"`).
     */
    pairs(from: string, to: string, book: string): PairedVerses[];
    /**
     * One registered book, plated — the same buffer `onion_wasm::parse`
     * returns for that text, with the lex, the tree and the lint walk reused
     * for every chunk whose bytes did not change.
     *
     * Read it with the same `reader.ts` the stateless door's output uses:
     * nothing here is a new rendering, only a cheaper route to the same
     * bytes. A book that retains no text refuses.
     */
    parse(id: string, opts?: ParseOptions): Uint8Array;
    /**
     * [`parse`](Self::parse) over text the host holds and has not registered
     * — a preview pane, a file not yet in the project.
     *
     * The chunk cache keys on content, so an unregistered copy of a
     * registered book still hits; what it costs over the id door is the
     * string crossing the wall.
     */
    parseText(text: string, opts?: ParseTextOptions): Uint8Array;
    /**
     * Every place in one registered book, in order (`Place[]`): the
     * introduction, each chapter's head, each title (verse 0) and each
     * verse's tile, with the address `addressAt` answers anywhere inside it.
     * `opening..to` tile the text, so the list is what a host steps through
     * ("one more above"), groups hunks by, and keys a place on.
     */
    places(id: string, opts?: IdOptions): Place[];
    /**
     * [`places`](Self::places) over text the host holds and has not
     * registered, with `resolveOf`'s options.
     */
    placesOf(text: string, opts?: ResolveTextOptions): Place[];
    /**
     * One complete corpus publication over every target, in canonical book
     * order, in raw-book UTF-16 — the buffer `FindingsSnapshot.open` reads.
     *
     * A snapshot replaces the previous one whole; row positions are valid
     * only inside the buffer they came from.
     */
    publish(): Uint8Array;
    /**
     * Drop a book, its text, and its cached rows. `false` when the id was
     * never registered.
     */
    remove(id: string): boolean;
    /**
     * Resident bytes across the whole handle: the Pantry's texts and
     * products, and the Expediter's own cached rows.
     */
    residentBytes(): number;
    /**
     * Where an address is in one registered book's text: found,
     * missing or ambiguous, never a silent nearest. The rules are
     * `onion/src/resolve.md`; the answer is a [`Resolution`] in bytes unless
     * `utf16` asks otherwise.
     *
     * A reference registered without `keepText` answers a book, an intro or
     * chapters from its `Toc`, in bytes; a verse needs the text (segment
     * letters, the opening walk) and is refused by name.
     */
    resolve(id: string, address: Address, opts?: IdOptions): Resolution;
    /**
     * [`resolve`](Self::resolve) over text the host holds and has not
     * registered, with the same options. Over a registered book's exact text
     * the two doors answer the same, and every address kind answers,
     * since the text is here.
     */
    resolveOf(text: string, address: Address, opts?: ResolveTextOptions): Resolution;
    /**
     * The scheme a registered book follows (its own declaration, or its
     * source's for `"followSource"`), or `undefined`.
     */
    schemeOf(id: string): string | undefined;
    /**
     * Replaces them. No chapter is remapped and no book refolded — judging
     * reads the config, mapping does not — so a knob flip costs a re-judge.
     */
    setConfig(settings: SousSettings): void;
    /**
     * One registered book's block structure — either side, and the
     * whole truth for drawing.
     *
     * ```ts
     * interface Skeleton {
     *   verses: { sid: string; from: number; to: number; textFrom: number; textTo: number }[];
     *                  // the \v marker span, and the verse's own text span
     *   blocks: SkeletonRow[];
     * }
     * interface SkeletonRow {
     *   sid: string; where: "leading" | "inside"; ordinal: number;   // the address
     *   marker: string;                                              // "q1"
     *   from: number; to: number;                                    // the marker token's span
     *   end: number;                          // from..end is the whole block, as onion's tree closes it
     *   empty: boolean;                       // onion's empty paragraph; a source folds these away
     * }
     * ```
     *
     * `opts` is an [`OverlayOptions`](Self::overlay) — only `markers` and
     * `utf16` are read here. A block is
     * LEADING when it sits in the run immediately before its verse's `\v`
     * with no verse text between, INSIDE when the verse's own text is above
     * it; ordinals count from one per address. A `\c`, or a block marker
     * outside the set, cuts a leading run. Sids read in capitals whatever the
     * `\id` line's case.
     * Both lists are in document order. A block ends where its paragraph
     * closes — a heading or `\c` the marker set leaves out still ends it — so
     * the next row's `from` is not its end.
     */
    skeleton(id: string, opts?: OverlayOptions): Skeleton;
    /**
     * Which built-in scheme the books in `scope` follow, from what they
     * have ([`SniffResult`]). A suggestion for a book that declares
     * nothing: nothing here applies it.
     *
     * `{ scope }` is `findAll`'s, default `"targets"`; every book in it must
     * retain its text (a reference needs `keepText`). Sniff the whole text
     * at once: one book alone has few rules to vote with.
     */
    sniff(opts?: { scope?: Scope }): SniffResult;
    /**
     * The `sourceHash` of the text an id holds: onion's `xxh3Text` of it, a
     * bigint. What the id doors' `expect` checks against.
     */
    sourceHash(id: string): bigint;
    /**
     * A TARGET block's address, answered in the source — the mirror of
     * [`targetNodeFor`](Self::target_node_for), and the same three answers.
     */
    sourceNodeFor(target_id: string, source_id: string, address: BlockAddress, opts?: OverlayOptions): Equivalent;
    /**
     * The SRS spelling of a span of one registered book's text, or
     * `undefined` outside any verse; offsets in bytes unless `utf16`.
     */
    srsAt(id: string, from: number, to: number, opts?: IdOptions): string | undefined;
    /**
     * [`srsAt`](Self::srs_at) over text the host holds.
     */
    srsAtOf(text: string, from: number, to: number, opts?: ResolveTextOptions): string | undefined;
    /**
     * Where an SRS reference is in one registered book's text (`JON 2:8!2-4`,
     * `JON 1:13!f!5`, `MAT 1:1!5+2`); offsets in bytes unless `utf16`.
     */
    srsLocate(id: string, reference: string, opts?: IdOptions): SrsLocation;
    /**
     * [`srsLocate`](Self::srs_locate) over text the host holds.
     */
    srsLocateOf(text: string, reference: string, opts?: ResolveTextOptions): SrsLocation;
    /**
     * The structure recipe's text, the verse-text mask's sibling. No book
     * retains a structure projection, so this door takes text only.
     */
    structureTextOf(text: string, opts?: LexOptions): string;
    /**
     * A SOURCE block's address, answered in the target: where it is, or
     * where the overlay would put it.
     *
     * ```ts
     * type Equivalent =
     *   | { found: SkeletonRow }                                            // same address on the other side
     *   | { absent: true; insertAt: number; where: "leading" | "inside" }   // where overlay would put it
     *   | { unpaired: true; reason: "absent" | "bridge" | "ambiguous" };    // the verse itself has no pair
     * ```
     *
     * `address.marker` is REQUIRED and is checked against the side the
     * address was taken from: if that position still exists but now spells
     * something else, the call THROWS ("… names q2 but the node there is q1
     * — the address is stale") rather than answering about another node. The
     * position is still the key; the name is only the check.
     */
    targetNodeFor(target_id: string, source_id: string, address: BlockAddress, opts?: OverlayOptions): Equivalent;
    /**
     * One registered book's census — its chapter rows and verse anchors, off
     * the `Toc` that `update` built and the Pantry pins.
     *
     * Nothing is derived here: no chunk is resolved, no text is read, no wire
     * is plated. `{ utf16 }` rebases every offset through the book's own
     * retained table; the default is bytes.
     *
     * Read it with `usfm-galley/toc-reader`. The layout is generated from the
     * same declaration the writer is, so no consumer learns one.
     */
    toc(id: string, opts?: TocOptions): Uint8Array;
    /**
     * The same over every registered book in `scope`, in canonical book order
     * — the project-wide census, and the call that takes one parse per book
     * off a project's open.
     *
     * The scope is wider than `findAll`'s on purpose: a reference that kept no
     * text still kept its `Toc`, so it is listed. The one thing it cannot
     * answer is `utf16`, because the table that rebases offsets travels with
     * the text.
     */
    tocAll(opts?: CensusOptions): Uint8Array;
    /**
     * Register or replace one whole book under the caller's `id`, as a
     * target: it keeps its text, and it publishes findings.
     *
     * Returns the `\id` line's canonical book code — `"MRK"` — which is what
     * orders the publication. Idempotent: the same text costs a checksum.
     *
     * `text` must be LF-normalized, the contract every door here documents.
     *
     * `{ customMarkers }` is the `\z` list the book lexes by for as long as
     * it is registered; omitted, it follows `setCustomMarkers`. Registering
     * a book under another list re-derives that book alone.
     */
    update(id: string, text: string, opts?: UpdateOptions): string;
    /**
     * The same, as a declared source: one projected grapheme length per
     * verse and no text at all, so a reference costs a fraction of a target.
     *
     * A reference publishes no findings of its own; it is the denominator
     * the length lane compares a target's verses against.
     *
     * `{ keepText }` — omitted is `false` — makes it keep the text and the
     * projection a target keeps too, which is what [`find`](Self::find) and
     * `findAll`'s `"references"` scope read. It costs what a target costs
     * minus the resident analysis; a source nobody searches should stay off
     * it. `{ customMarkers }` is [`update`](Self::update)'s.
     */
    updateReference(id: string, text: string, opts?: ReferenceOptions): string;
    /**
     * One registered book's verse text, off the projection it already
     * retains — no mask is cut and no text crosses in.
     *
     * A reference registered without its text retains no projection and
     * refuses.
     */
    verseText(id: string): string;
    /**
     * The verse text of loose text. See [`parse_text`](Self::parse_text).
     *
     * The string alone: a consumer that needs to get back to the source asks
     * [`mask_of`](Self::mask_of) for the same cut's map.
     */
    verseTextOf(text: string, opts?: LexOptions): string;
}

/**
 * The judging settings that cross the wall, flat, so bindgen writes
 * the getters and setters and JS assigns `settings.casing = false`.
 *
 * Not on the wall: the two ladders' bands (a `Staircase` is a
 * validated ladder, not a plain field), the tri-state policies, and
 * the rarity roster. No consumer has asked for them; everything not a
 * knob keeps the current config's value through
 * [`apply`](SousSettings::apply), so widening this later breaks
 * nothing.
 */
export class SousSettings {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    book_rate_min_bp: number;
    book_rate_min_uses: number;
    book_rate_ratio: number;
    book_rate: boolean;
    bracket_max_verses: number;
    brackets: boolean;
    casing_ignore_upper: boolean;
    casing_slip_max: number;
    casing_slip_usual_min: number;
    casing: boolean;
    doubled_bare: boolean;
    doubled_separated: boolean;
    doubled: boolean;
    doubles_productive_bp: number;
    exact_neighbor: boolean;
    lengths_enabled: boolean;
    letter_runs: boolean;
    min_verses: number;
    placement: boolean;
    pooled_neighbor: boolean;
    presence: boolean;
    rarity: boolean;
    run_shape: boolean;
    sentence_spacing_max_bp: number;
    sentence_spacing_singles_min: number;
    sentence_spacing: boolean;
    sentence_start_upper_bp: number;
    sentence_start: boolean;
    source_copy_min_run: number;
    source_copy: boolean;
    support_floor: number;
    terminal_lower_share_bp: number;
    terminal_upper_share_bp: number;
    word_length_max_uses: number;
    word_length_sigma: number;
    word_length: boolean;
    word_support_floor: number;
    z_long: number;
    z_short: number;
}

/**
 * The same merge as replay splices over the BASELINE — the hot-path shape, for
 * an editor that would rather apply a transaction than replace a document.
 *
 * `spans` is `[from, to]` per splice in BASELINE UTF-16; `inserts` is
 * `[from, to]` per splice in CURRENT UTF-16, the text to put there. An empty
 * insert is a deletion; `from == to` in `spans` is an insertion.
 */
export class Splices {
    private constructor();
    free(): void;
    [Symbol.dispose](): void;
    readonly inserts: Uint32Array;
    readonly spans: Uint32Array;
}

/**
 * One attribute name against one marker row: the `AttrResolution` code.
 *
 * An empty name is the bare default-value form, which resolves through the
 * row's own default — so it is a legitimate argument, not a mistake.
 */
export function attrResolve(name: string, marker: number): number;

/**
 * The k/v view of one `AttrList` token, flat.
 *
 * `[from, to)` is the list token's span in the CALLER's space — UTF-16 under
 * `{ utf16: true }`, bytes otherwise — and every word comes back in that same
 * space.
 *
 * ```text
 * |lemma="grace" x-y="z"   ->  [nameFrom nameTo valueFrom valueTo] x 2, NONE, NONE
 * |grace                   ->  one quadruple, its name span EMPTY at the value
 * |lemma="grace            ->  no quadruple, then UnterminatedQuote and the quote's offset
 * ```
 *
 * Four words per attribute, then two: the `MalformedAttr` code and its
 * offset, both `NONE` when the list parsed clean. A malformed tail is always
 * the last event, so it can only be the last pair of words.
 */
export function attrs(text: string, from: number, to: number, opts?: AttrsOptions): Uint32Array;

/**
 * The first `\id`'s book code — `"GEN"`. EMPTY when the document declares
 * none (real in the wild: BSB Ecclesiastes); the `missing-id` diagnostic is
 * where that becomes a finding, not here.
 */
export function book(text: string, opts?: LexOptions): string;

/**
 * A list of user markers, judged once and held as plain data.
 *
 * ```js
 * const mine = customMarkers([{ name: "zmyf", category: "footnote" }]);
 * mine.malformed;                                            // → []
 * galley.update("books/MRK.usfm", text, { customMarkers: mine });
 * parse(refText, { customMarkers: mine });
 *
 * customMarkers([{ name: "s5", category: "standalone" }], { relaxZPrefix: true });
 * ```
 *
 * `markers` holds the entries kept and `malformed` the ones refused: no name,
 * a name that is not `z`-initial, an unknown category word, a duplicate. A
 * bad entry costs only itself. Installs nothing.
 *
 * Throws when `list` is not an array of `{ name, category }` strings (with
 * an optional string `description` and string-array `attributes`), or
 * `opts` is not `CustomMarkerOptions`.
 */
export function customMarkers(list: readonly CustomMarker[], opts?: CustomMarkerOptions): CustomMarkers;

/**
 * A `markers.ext` file, read into the same object [`custom_markers`] makes,
 * with `relaxZPrefix` false.
 *
 * ```js
 * const mine = customMarkersFromMarkersExt(text);
 * for (const { name, reason, line } of mine.malformed) show(line, name, reason);
 * galley.update("books/MRK.usfm", text, { customMarkers: mine });
 * ```
 *
 * A bad entry costs only itself and lands in `malformed` with its line; the
 * file never fails as a whole. Installs nothing.
 */
export function customMarkersFromMarkersExt(text: string): CustomMarkers;

/**
 * The diff skeleton (`DiffSkeleton`): the changed units of two documents, in the
 * current document's order. Spans are UTF-16 offsets into each side's own document.
 *
 * ```ts
 * interface DiffOptions {
 *   text: "none" | "words" | "chars";   // required
 *   unchanged?: boolean;                // send unchanged units too; default false
 * }
 * diff(baseline: string, current: string, opts: DiffOptions): DiffSkeleton;
 * ```
 *
 * `text` is the intra-verse runs a `modified`, `added` or `deleted` unit is
 * highlighted by, at UAX-29 word or grapheme grain; `"none"` computes nothing
 * — no CST, no mask. It is required: which of the three a screen draws is the
 * caller's to say. An unknown key, a wrong type or an unknown mode throws by
 * name.
 *
 * `unchanged: true` adds every unchanged unit in its place, for a view that
 * draws the whole book from the skeleton. Nothing else changes: the ids, the
 * spans and the runs are the same in both.
 */
export function diff(baseline: string, current: string, opts: DiffOptions): DiffSkeleton;

/**
 * The formatted document. `format_edits` applied, in one call.
 */
export function format(text: string, opts: FormatOpts): string;

/**
 * The formatter's edit list, offsets converted to UTF-16 here.
 *
 * The index is built per call: an edit list is small and the conversion is
 * random-access (edits are sorted, but a stride index is ~0.1ms and this is a
 * user-triggered path, not a keystroke one).
 */
export function formatEdits(text: string, opts: FormatOpts): Edits;

/**
 * The same transaction bounded to `from..to` (UTF-16, the offsets the editor
 * already holds — a chapter's span out of the `chapters` read).
 *
 * The range crosses the wall in UTF-16 and is translated here, on the same
 * index the edits go out through. The policy is the library's: an edit is kept
 * only if its whole span is inside, a multi-edit claim only if all of it is,
 * and a pure insertion sitting ON either edge is inside.
 */
export function formatEditsIn(text: string, from: number, to: number, opts: FormatOpts): Edits;

/**
 * The machine spelling of one address or a list: `"MAT 1:20-2:3; MRK 1:1"`.
 */
export function formatReference(refs: BookAddress | BookAddress[]): string;

/**
 * The reference at a CodeMirror offset — `"MRK 6:3"`, `"MRK 6:1-3"` for a
 * bridge, `"MRK 6"` ahead of a chapter's first verse, `"MRK"` in front matter,
 * `"###"` when the book declares no `\id`.
 *
 * TOTAL: an offset past the end names the last chapter rather than nothing,
 * because every caller of this is labelling a position it already has.
 *
 * One of the two exports on the sketch's method list that the reads
 * could not supply: the sid RENDERING is a format with rules (bridges, absent
 * chapters, an unknown book), and a JS re-implementation of it in every
 * consumer is the drift the no-strings-cross rule exists to prevent.
 */
export function locate(text: string, utf16: number, opts?: LexOptions): string;

/**
 * One mask recipe's text, and the map back to the source it was cut from.
 *
 * Not a section of a dish: a mask is a different question with its own
 * parameter, and most callers never want one. Not hot and not large either,
 * so it takes the string like any other call rather than the buffer.
 *
 * `ranges` are the kept SOURCE spans — sorted, disjoint, maximal — and
 * `starts[i]` is the prefix sum, so `ranges[i]`'s bytes sit at `starts[i]..`
 * in `text`. That pair is the map: a finding at a masked offset maps back by
 * a binary search on `starts`.
 *
 * Offsets stay in UTF-8 bytes. The mask is onion-to-sous and never reaches an
 * editor, which is the only consumer that counts in UTF-16.
 */
export function mask(text: string, recipe: string, opts?: LexOptions): object;

/**
 * The merged document. An unknown unit id REJECTS loudly — the caller must
 * re-diff, and there is no fuzzy stale-id fallback.
 */
export function merge(baseline: string, current: string, decisions: Decisions, _default: string, opts?: LexOptions): string;

export function mergeSplices(baseline: string, current: string, decisions: Decisions, _default: string, opts?: LexOptions): Splices;

/**
 * THE read call. One document in, one buffer out.
 *
 * ```ts
 * interface ParseTextOptions {
 *   diagnostics?: boolean;          // run the lint walk; default false
 *   toc?: boolean;                  // build the chapter and verse index; default false
 *   utf16?: boolean;                // every offset as a UTF-16 code unit; default bytes
 *   customMarkers?: CustomMarkers;  // the `\z` list to lex by; default the installed one
 * }
 * parse(text: string, opts?: ParseTextOptions): Uint8Array;
 * ```
 *
 * The buffer is a plated parse — tokens, the tree, and whatever `opts` asked
 * for besides — read by `reader.ts`, which is generated from the same schema
 * as the writer. Nothing is retained wasm-side: the `Uint8Array` is JS's, the
 * collector reclaims it, and there is no `free`.
 *
 * A misspelled key is a compile error through the declared `ParseOptions`,
 * and a THROW at the wall for a caller the compiler never saw: an unknown key
 * is refused by name rather than read as `false` ([`options`]).
 *
 * `text` must be LF-normalized (see the module doc); a debug build asserts it.
 */
export function parse(text: string, opts?: ParseTextOptions): Uint8Array;

/**
 * The machine spelling (the Scripture Referencing Standard's basic
 * reference), read strictly: `{ ok: true, addresses }`, or `{ ok: false,
 * error, at }` with a stable error name and a UTF-16 offset. `book` reads a
 * list whose first reference leaves its book out (`"5:3-12"`).
 */
export function parseReference(text: string, opts?: { book?: string }): ReferenceParse;

/**
 * A reference in the standard's full spelling, read: `{ ok: true, canonical,
 * within }`, where `within` is the basic reference each range lies in (a
 * `BookAddress`, or `null` for a named reference, `end`, or a range across
 * books), or `{ ok: false, error, at }` with a UTF-16 offset.
 */
export function parseSrs(text: string): SrsParse;

/**
 * Where an address is in one text, as JSON: found, missing or ambiguous,
 * never a silent nearest. The rules are `onion/src/resolve.md`, the cases
 * `testData/resolve/cases.json`, whose `expect` is this door's answer.
 *
 * ```js
 * resolve(text, { kind: "verses", from: { chapter: 1, verse: 2 }, to: { chapter: 1, verse: 2 } })
 *   // → { found: { from: 8, to: 19, opening: 5, covers: {…}, coarser: false } }
 * resolve(text, { kind: "chapters", from: 3, to: 3 }, { utf16: true })
 *   // → { missing: "chapter" }
 * ```
 *
 * Offsets are bytes unless `utf16` asks otherwise. galley's
 * `Galley.resolveOf` answers the same over text, and `Galley.resolve` over a
 * registered book.
 */
export function resolve(text: string, address: Address, opts?: ResolveTextOptions): Resolution;

/**
 * Installs a list process-wide: the one every door lexes by when it is given
 * no `customMarkers`.
 *
 * ```js
 * setCustomMarkers(customMarkersFromMarkersExt(text));
 * setCustomMarkers(customMarkers([]));                       // clears
 * ```
 *
 * Every registered marker then behaves as its `\category` — a `footnote`
 * takes a caller and a note scope, a `milestone` pairs `-s`/`-e` and takes
 * attributes — because the engine resolves it to the spec row that category
 * behaves as. An unregistered `\z` marker stays what it has always been.
 *
 * A resident `Galley` re-derives the books registered without a list; a book
 * registered with one keeps its own.
 *
 * Throws where a door refuses its `customMarkers` option.
 */
export function setCustomMarkers(markers: CustomMarkers): void;

/**
 * What a person reads: `"Mateo 5:3-7"`. The book's name and the word for an
 * introduction are the caller's, in the project's language.
 */
export function showReference(address: BookAddress, book_name: string, intro: string): string;

/**
 * A CodeMirror offset as a source byte offset. Rebuilds the 1.6% stride index
 * per call (~0.1ms) — honest and stateless at a handful of calls per user
 * interaction, which is what a cursor-to-sid lookup is.
 */
export function toByte(text: string, utf16: number): number;

/**
 * A source byte offset as a CodeMirror offset. Same deal.
 */
export function toUtf16(text: string, byte: number): number;

/**
 * XXH3-64, seed 0, over the bytes — the hash every dish header stamps as
 * `sourceHash`, for whatever a host wants to key: a file fetched over the
 * network, a chapter slice cut at a TOC row.
 *
 * ```js
 * xxh3(bytes)                          // → 0x…n, a bigint (u64)
 * xxh3Text(text) === xxh3(new TextEncoder().encode(text))
 * xxh3Text(text) === parse(text, …).sourceHash
 * ```
 */
export function xxh3(bytes: Uint8Array): bigint;

/**
 * [`xxh3`] over a string's UTF-8, without a `TextEncoder` round trip on the
 * JS side.
 */
export function xxh3Text(text: string): bigint;

export type InitInput = RequestInfo | URL | Response | BufferSource | WebAssembly.Module;

export interface InitOutput {
    readonly memory: WebAssembly.Memory;
    readonly __wbg_citations_free: (a: number, b: number) => void;
    readonly __wbg_fingerprint_free: (a: number, b: number) => void;
    readonly __wbg_galley_free: (a: number, b: number) => void;
    readonly __wbg_get_soussettings_book_rate: (a: number) => number;
    readonly __wbg_get_soussettings_book_rate_min_bp: (a: number) => number;
    readonly __wbg_get_soussettings_book_rate_min_uses: (a: number) => number;
    readonly __wbg_get_soussettings_book_rate_ratio: (a: number) => number;
    readonly __wbg_get_soussettings_bracket_max_verses: (a: number) => number;
    readonly __wbg_get_soussettings_brackets: (a: number) => number;
    readonly __wbg_get_soussettings_casing: (a: number) => number;
    readonly __wbg_get_soussettings_casing_ignore_upper: (a: number) => number;
    readonly __wbg_get_soussettings_casing_slip_max: (a: number) => number;
    readonly __wbg_get_soussettings_casing_slip_usual_min: (a: number) => number;
    readonly __wbg_get_soussettings_doubled: (a: number) => number;
    readonly __wbg_get_soussettings_doubled_bare: (a: number) => number;
    readonly __wbg_get_soussettings_doubled_separated: (a: number) => number;
    readonly __wbg_get_soussettings_doubles_productive_bp: (a: number) => number;
    readonly __wbg_get_soussettings_exact_neighbor: (a: number) => number;
    readonly __wbg_get_soussettings_lengths_enabled: (a: number) => number;
    readonly __wbg_get_soussettings_letter_runs: (a: number) => number;
    readonly __wbg_get_soussettings_min_verses: (a: number) => number;
    readonly __wbg_get_soussettings_placement: (a: number) => number;
    readonly __wbg_get_soussettings_pooled_neighbor: (a: number) => number;
    readonly __wbg_get_soussettings_presence: (a: number) => number;
    readonly __wbg_get_soussettings_rarity: (a: number) => number;
    readonly __wbg_get_soussettings_run_shape: (a: number) => number;
    readonly __wbg_get_soussettings_sentence_spacing: (a: number) => number;
    readonly __wbg_get_soussettings_sentence_spacing_max_bp: (a: number) => number;
    readonly __wbg_get_soussettings_sentence_spacing_singles_min: (a: number) => number;
    readonly __wbg_get_soussettings_sentence_start: (a: number) => number;
    readonly __wbg_get_soussettings_sentence_start_upper_bp: (a: number) => number;
    readonly __wbg_get_soussettings_source_copy: (a: number) => number;
    readonly __wbg_get_soussettings_source_copy_min_run: (a: number) => number;
    readonly __wbg_get_soussettings_support_floor: (a: number) => number;
    readonly __wbg_get_soussettings_terminal_lower_share_bp: (a: number) => number;
    readonly __wbg_get_soussettings_terminal_upper_share_bp: (a: number) => number;
    readonly __wbg_get_soussettings_word_length: (a: number) => number;
    readonly __wbg_get_soussettings_word_length_max_uses: (a: number) => number;
    readonly __wbg_get_soussettings_word_length_sigma: (a: number) => number;
    readonly __wbg_get_soussettings_word_support_floor: (a: number) => number;
    readonly __wbg_get_soussettings_z_long: (a: number) => number;
    readonly __wbg_get_soussettings_z_short: (a: number) => number;
    readonly __wbg_set_soussettings_book_rate: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_book_rate_min_bp: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_book_rate_min_uses: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_book_rate_ratio: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_bracket_max_verses: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_brackets: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_casing: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_casing_ignore_upper: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_casing_slip_max: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_casing_slip_usual_min: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_doubled: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_doubled_bare: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_doubled_separated: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_doubles_productive_bp: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_exact_neighbor: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_lengths_enabled: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_letter_runs: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_min_verses: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_placement: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_pooled_neighbor: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_presence: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_rarity: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_run_shape: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_sentence_spacing: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_sentence_spacing_max_bp: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_sentence_spacing_singles_min: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_sentence_start: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_sentence_start_upper_bp: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_source_copy: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_source_copy_min_run: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_support_floor: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_terminal_lower_share_bp: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_terminal_upper_share_bp: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_word_length: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_word_length_max_uses: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_word_length_sigma: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_word_support_floor: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_z_long: (a: number, b: number) => void;
    readonly __wbg_set_soussettings_z_short: (a: number, b: number) => void;
    readonly __wbg_soussettings_free: (a: number, b: number) => void;
    readonly citations_booksMatching: (a: number, b: number, c: number) => [number, number];
    readonly citations_new: (a: number) => [number, number, number];
    readonly citations_read: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly fingerprint_changedChunks: (a: number, b: number) => [number, number];
    readonly fingerprint_chunkCount: (a: number) => number;
    readonly fingerprint_differsFrom: (a: number, b: number) => number;
    readonly formatReference: (a: any) => [number, number, number, number];
    readonly galley_addressAt: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly galley_addressAtOf: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly galley_changedSinceUpdate: (a: number, b: number, c: number, d: number, e: number) => [number, number];
    readonly galley_config: (a: number) => number;
    readonly galley_defineScheme: (a: number, b: number, c: number, d: any) => [number, number];
    readonly galley_entryCount: (a: number) => number;
    readonly galley_find: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly galley_findAll: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_fingerprint: (a: number, b: number, c: number) => number;
    readonly galley_keepReferenceNames: (a: number, b: number) => void;
    readonly galley_lastLocated: (a: number) => number;
    readonly galley_lastMapped: (a: number) => number;
    readonly galley_lastPaired: (a: number) => number;
    readonly galley_lastRemapped: (a: number) => number;
    readonly galley_lastSkippedBooks: (a: number) => [number, number];
    readonly galley_lastSkippedReasons: (a: number) => [number, number];
    readonly galley_lastWordlessReferences: (a: number) => number;
    readonly galley_lint: (a: number, b: number, c: number) => [number, number, number, number];
    readonly galley_mapVerse: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number];
    readonly galley_mask: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_maskOf: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_misses: (a: number) => number;
    readonly galley_names: (a: number) => [number, number, number];
    readonly galley_new: (a: number) => [number, number, number];
    readonly galley_overlay: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly galley_overlayReport: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly galley_overlayText: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly galley_pairs: (a: number, b: number, c: number, d: number, e: number, f: number, g: number) => [number, number, number];
    readonly galley_parse: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_parseText: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_places: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly galley_placesOf: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly galley_publish: (a: number) => [number, number, number, number];
    readonly galley_remove: (a: number, b: number, c: number) => number;
    readonly galley_residentBytes: (a: number) => number;
    readonly galley_resolve: (a: number, b: number, c: number, d: any, e: number) => [number, number, number];
    readonly galley_resolveOf: (a: number, b: number, c: number, d: any, e: number) => [number, number, number];
    readonly galley_schemeOf: (a: number, b: number, c: number) => [number, number];
    readonly galley_setConfig: (a: number, b: number) => void;
    readonly galley_skeleton: (a: number, b: number, c: number, d: number) => [number, number, number];
    readonly galley_sniff: (a: number, b: number) => [number, number, number];
    readonly galley_sourceHash: (a: number, b: number, c: number) => [bigint, number, number];
    readonly galley_sourceNodeFor: (a: number, b: number, c: number, d: number, e: number, f: any, g: number) => [number, number, number];
    readonly galley_srsAt: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly galley_srsAtOf: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly galley_srsLocate: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly galley_srsLocateOf: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number];
    readonly galley_structureTextOf: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_targetNodeFor: (a: number, b: number, c: number, d: number, e: number, f: any, g: number) => [number, number, number];
    readonly galley_toc: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly galley_tocAll: (a: number, b: number) => [number, number, number, number];
    readonly galley_update: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly galley_updateReference: (a: number, b: number, c: number, d: number, e: number, f: number) => [number, number, number, number];
    readonly galley_verseText: (a: number, b: number, c: number) => [number, number, number, number];
    readonly galley_verseTextOf: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly parseReference: (a: number, b: number, c: number) => [number, number, number];
    readonly parseSrs: (a: number, b: number) => any;
    readonly showReference: (a: any, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly __wbg_edits_free: (a: number, b: number) => void;
    readonly __wbg_formatopts_free: (a: number, b: number) => void;
    readonly __wbg_get_formatopts_block_marker_own_line: (a: number) => number;
    readonly __wbg_get_formatopts_bridge_empty_verses: (a: number) => number;
    readonly __wbg_get_formatopts_char_marker_breaks: (a: number) => number;
    readonly __wbg_get_formatopts_collapse_blank_lines: (a: number) => number;
    readonly __wbg_get_formatopts_dedupe_verse_number: (a: number) => number;
    readonly __wbg_get_formatopts_delimiter_single: (a: number) => number;
    readonly __wbg_get_formatopts_designator_ws_single: (a: number) => number;
    readonly __wbg_get_formatopts_marker_ws_at_line_start: (a: number) => number;
    readonly __wbg_get_formatopts_newline: (a: number) => number;
    readonly __wbg_get_formatopts_normalize_newlines: (a: number) => number;
    readonly __wbg_get_formatopts_trim_text_edges: (a: number) => number;
    readonly __wbg_get_formatopts_verse_breaks: (a: number) => number;
    readonly __wbg_set_formatopts_block_marker_own_line: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_bridge_empty_verses: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_char_marker_breaks: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_collapse_blank_lines: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_dedupe_verse_number: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_delimiter_single: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_designator_ws_single: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_marker_ws_at_line_start: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_newline: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_normalize_newlines: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_trim_text_edges: (a: number, b: number) => void;
    readonly __wbg_set_formatopts_verse_breaks: (a: number, b: number) => void;
    readonly __wbg_splices_free: (a: number, b: number) => void;
    readonly attrResolve: (a: number, b: number, c: number) => number;
    readonly attrs: (a: number, b: number, c: number, d: number, e: number) => [number, number, number, number];
    readonly book: (a: number, b: number, c: number) => [number, number, number, number];
    readonly customMarkers: (a: any, b: number) => [number, number, number];
    readonly customMarkersFromMarkersExt: (a: number, b: number) => any;
    readonly diff: (a: number, b: number, c: number, d: number, e: any) => [number, number, number];
    readonly edits_lens: (a: number) => [number, number];
    readonly edits_spans: (a: number) => [number, number];
    readonly edits_text: (a: number) => [number, number];
    readonly format: (a: number, b: number, c: number) => [number, number];
    readonly formatEdits: (a: number, b: number, c: number) => number;
    readonly formatEditsIn: (a: number, b: number, c: number, d: number, e: number) => number;
    readonly formatopts_new: () => number;
    readonly formatopts_setCustomMarkers: (a: number, b: any) => [number, number];
    readonly formatopts_setRemoveMarkers: (a: number, b: number, c: number) => void;
    readonly formatopts_setRepairs: (a: number, b: number, c: number) => void;
    readonly locate: (a: number, b: number, c: number, d: number) => [number, number, number, number];
    readonly mask: (a: number, b: number, c: number, d: number, e: number) => [number, number, number];
    readonly merge: (a: number, b: number, c: number, d: number, e: any, f: number, g: number, h: number) => [number, number, number, number];
    readonly mergeSplices: (a: number, b: number, c: number, d: number, e: any, f: number, g: number, h: number) => [number, number, number];
    readonly parse: (a: number, b: number, c: number) => [number, number, number, number];
    readonly resolve: (a: number, b: number, c: any, d: number) => [number, number, number];
    readonly setCustomMarkers: (a: any) => [number, number];
    readonly splices_inserts: (a: number) => [number, number];
    readonly splices_spans: (a: number) => [number, number];
    readonly toByte: (a: number, b: number, c: number) => number;
    readonly toUtf16: (a: number, b: number, c: number) => number;
    readonly xxh3: (a: number, b: number) => bigint;
    readonly xxh3Text: (a: number, b: number) => bigint;
    readonly __wbindgen_malloc: (a: number, b: number) => number;
    readonly __wbindgen_realloc: (a: number, b: number, c: number, d: number) => number;
    readonly __wbindgen_exn_store: (a: number) => void;
    readonly __externref_table_alloc: () => number;
    readonly __wbindgen_externrefs: WebAssembly.Table;
    readonly __externref_table_dealloc: (a: number) => void;
    readonly __wbindgen_free: (a: number, b: number, c: number) => void;
    readonly __externref_drop_slice: (a: number, b: number) => void;
    readonly __wbindgen_start: () => void;
}

export type SyncInitInput = BufferSource | WebAssembly.Module;

/**
 * Instantiates the given `module`, which can either be bytes or
 * a precompiled `WebAssembly.Module`.
 *
 * @param {{ module: SyncInitInput }} module - Passing `SyncInitInput` directly is deprecated.
 *
 * @returns {InitOutput}
 */
export function initSync(module: { module: SyncInitInput } | SyncInitInput): InitOutput;

/**
 * If `module_or_path` is {RequestInfo} or {URL}, makes a request and
 * for everything else, calls `WebAssembly.instantiate` directly.
 *
 * @param {{ module_or_path: InitInput | Promise<InitInput> }} module_or_path - Passing `InitInput` directly is deprecated.
 *
 * @returns {Promise<InitOutput>}
 */
export default function __wbg_init (module_or_path?: { module_or_path: InitInput | Promise<InitInput> } | InitInput | Promise<InitInput>): Promise<InitOutput>;
