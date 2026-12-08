/* @ts-self-types="./usfm_galley.d.ts" */

/**
 * A citation reader: what a person types in a go-to box or a note, read
 * against the book names it was made with. Make one per project (and
 * language), then `read` on every keystroke.
 */
export class Citations {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        CitationsFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_citations_free(ptr, 0);
    }
    /**
     * Every book the words before the numbers could mean, in canon order:
     * a filter under a go-to box. `"john 3"` lists JHN, 1JN, 2JN and 3JN (and
     * REV, "Revelation of John"). No peripheral or XXA–XXG unless `books`
     * listed it or `peripherals` asked.
     * @param {string} text
     * @returns {string[]}
     */
    booksMatching(text) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.citations_booksMatching(this.__wbg_ptr, ptr0, len0);
        var v2 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v2;
    }
    /**
     * `names`: per book code, what the project calls it in any language it
     * names books in, and registered abbreviations (`{ MAT: ["Mateo", "Mt"] }`).
     * `intro`: words for the introduction (`["introducción"]`). `books`: codes
     * the project holds outside the 66 and the deuterocanon (a peripheral like
     * `FRT`, a `\z` book): named, and offered by `booksMatching`.
     * `peripherals: true` offers every book there, XXA–XXG included.
     * @param {CitationNames} [opts]
     */
    constructor(opts) {
        const ret = wasm.citations_new(isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        CitationsFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * `{ ok: true, text, addresses, assumed }` or `{ ok: false, text,
     * problem, word? }`, as Sefer's `Citation`. `grammar` is `"navigation"`
     * (the default: prefixes, `3,1` as `3:1`) or `"prose"`; `held` is the
     * project's books, which win a prefix tie.
     * @param {string} text
     * @param {CiteOptions} [opts]
     * @returns {Citation}
     */
    read(text, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.citations_read(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
}
if (Symbol.dispose) Citations.prototype[Symbol.dispose] = Citations.prototype.free;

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
    static __wrap(ptr) {
        const obj = Object.create(Edits.prototype);
        obj.__wbg_ptr = ptr;
        EditsFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        EditsFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_edits_free(ptr, 0);
    }
    /**
     * @returns {Uint32Array}
     */
    get lens() {
        const ret = wasm.edits_lens(this.__wbg_ptr);
        var v1 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @returns {Uint32Array}
     */
    get spans() {
        const ret = wasm.edits_spans(this.__wbg_ptr);
        var v1 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @returns {string}
     */
    get text() {
        let deferred1_0;
        let deferred1_1;
        try {
            const ret = wasm.edits_text(this.__wbg_ptr);
            deferred1_0 = ret[0];
            deferred1_1 = ret[1];
            return getStringFromWasm0(ret[0], ret[1]);
        } finally {
            wasm.__wbindgen_free(deferred1_0, deferred1_1, 1);
        }
    }
}
if (Symbol.dispose) Edits.prototype[Symbol.dispose] = Edits.prototype.free;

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
    static __wrap(ptr) {
        const obj = Object.create(Fingerprint.prototype);
        obj.__wbg_ptr = ptr;
        FingerprintFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        FingerprintFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_fingerprint_free(ptr, 0);
    }
    /**
     * Ranges of `current`'s text whose chunk this fingerprint never saw, as
     * flat `from, to` pairs.
     * @param {Fingerprint} current
     * @returns {Uint32Array}
     */
    changedChunks(current) {
        _assertClass(current, Fingerprint);
        const ret = wasm.fingerprint_changedChunks(this.__wbg_ptr, current.__wbg_ptr);
        var v1 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * Chunks in the text this fingerprint was taken from.
     * @returns {number}
     */
    chunkCount() {
        const ret = wasm.fingerprint_chunkCount(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * Whether the two byte strings differ at all.
     * @param {Fingerprint} current
     * @returns {boolean}
     */
    differsFrom(current) {
        _assertClass(current, Fingerprint);
        const ret = wasm.fingerprint_differsFrom(this.__wbg_ptr, current.__wbg_ptr);
        return ret !== 0;
    }
}
if (Symbol.dispose) Fingerprint.prototype[Symbol.dispose] = Fingerprint.prototype.free;

/**
 * The formatter's switches, defaulted to [`FormatOptions::default`].
 *
 * A tagged struct rather than a dozen positional booleans: the `.d.ts` names
 * each switch, and adding one later does not renumber a call site.
 */
export class FormatOpts {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        FormatOptsFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_formatopts_free(ptr, 0);
    }
    constructor() {
        const ret = wasm.formatopts_new();
        this.__wbg_ptr = ret;
        FormatOptsFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
    /**
     * The list the text lexes `\z` markers by, instead of the one
     * `setCustomMarkers` installed. Throws where a door refuses its
     * `customMarkers` option.
     * @param {CustomMarkers} markers
     */
    setCustomMarkers(markers) {
        const ret = wasm.formatopts_setCustomMarkers(this.__wbg_ptr, markers);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Marker names, no backslash, comma-separated — `"s5"` for the
     * unfoldingWord chunk marker. Every occurrence is deleted outright.
     * @param {string} names
     */
    setRemoveMarkers(names) {
        const ptr0 = passStringToWasm0(names, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.formatopts_setRemoveMarkers(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * Lint codes (the `diagnostics.json` indices) whose existing fixes join
     * the format transaction. An index naming no code is ignored.
     * @param {Uint32Array} codes
     */
    setRepairs(codes) {
        const ptr0 = passArray32ToWasm0(codes, wasm.__wbindgen_malloc);
        const len0 = WASM_VECTOR_LEN;
        wasm.formatopts_setRepairs(this.__wbg_ptr, ptr0, len0);
    }
    /**
     * @returns {boolean}
     */
    get block_marker_own_line() {
        const ret = wasm.__wbg_get_formatopts_block_marker_own_line(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get bridge_empty_verses() {
        const ret = wasm.__wbg_get_formatopts_bridge_empty_verses(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * 0 = keep a break on a character-marker boundary, 1 = join it into a
     * space (the aligned-corpus shape).
     * @returns {number}
     */
    get char_marker_breaks() {
        const ret = wasm.__wbg_get_formatopts_char_marker_breaks(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get collapse_blank_lines() {
        const ret = wasm.__wbg_get_formatopts_collapse_blank_lines(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get dedupe_verse_number() {
        const ret = wasm.__wbg_get_formatopts_dedupe_verse_number(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get delimiter_single() {
        const ret = wasm.__wbg_get_formatopts_delimiter_single(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get designator_ws_single() {
        const ret = wasm.__wbg_get_formatopts_designator_ws_single(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get marker_ws_at_line_start() {
        const ret = wasm.__wbg_get_formatopts_marker_ws_at_line_start(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * 0 = LF, 1 = CRLF.
     * @returns {number}
     */
    get newline() {
        const ret = wasm.__wbg_get_formatopts_newline(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get normalize_newlines() {
        const ret = wasm.__wbg_get_formatopts_normalize_newlines(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get trim_text_edges() {
        const ret = wasm.__wbg_get_formatopts_trim_text_edges(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * 0 = keep the line break in front of a `\v` (the default: one verse
     * per line), 1 = fold it into a space.
     * @returns {number}
     */
    get verse_breaks() {
        const ret = wasm.__wbg_get_formatopts_verse_breaks(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @param {boolean} arg0
     */
    set block_marker_own_line(arg0) {
        wasm.__wbg_set_formatopts_block_marker_own_line(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set bridge_empty_verses(arg0) {
        wasm.__wbg_set_formatopts_bridge_empty_verses(this.__wbg_ptr, arg0);
    }
    /**
     * 0 = keep a break on a character-marker boundary, 1 = join it into a
     * space (the aligned-corpus shape).
     * @param {number} arg0
     */
    set char_marker_breaks(arg0) {
        wasm.__wbg_set_formatopts_char_marker_breaks(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set collapse_blank_lines(arg0) {
        wasm.__wbg_set_formatopts_collapse_blank_lines(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set dedupe_verse_number(arg0) {
        wasm.__wbg_set_formatopts_dedupe_verse_number(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set delimiter_single(arg0) {
        wasm.__wbg_set_formatopts_delimiter_single(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set designator_ws_single(arg0) {
        wasm.__wbg_set_formatopts_designator_ws_single(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set marker_ws_at_line_start(arg0) {
        wasm.__wbg_set_formatopts_marker_ws_at_line_start(this.__wbg_ptr, arg0);
    }
    /**
     * 0 = LF, 1 = CRLF.
     * @param {number} arg0
     */
    set newline(arg0) {
        wasm.__wbg_set_formatopts_newline(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set normalize_newlines(arg0) {
        wasm.__wbg_set_formatopts_normalize_newlines(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set trim_text_edges(arg0) {
        wasm.__wbg_set_formatopts_trim_text_edges(this.__wbg_ptr, arg0);
    }
    /**
     * 0 = keep the line break in front of a `\v` (the default: one verse
     * per line), 1 = fold it into a space.
     * @param {number} arg0
     */
    set verse_breaks(arg0) {
        wasm.__wbg_set_formatopts_verse_breaks(this.__wbg_ptr, arg0);
    }
}
if (Symbol.dispose) FormatOpts.prototype[Symbol.dispose] = FormatOpts.prototype.free;

/**
 * The corpus, resident: one [`Expediter`], one Pantry, one snapshot out.
 *
 * One per project, not per document. Books go in whole by caller id and come
 * back as one complete publication; the Pantry inside owns the chunk cache,
 * so the onion methods read the same warm chunks the analysis does.
 */
export class Galley {
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        GalleyFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_galley_free(ptr, 0);
    }
    /**
     * The place at an offset in one registered book's text, as a
     * `BookAddress`: the introduction, a chapter's head, its title
     * (verse 0), or the verse whose tile holds the offset, parts included.
     * The inverse of `resolve`; the offset is in bytes unless `utf16`, and one
     * outside `0..=len` (or not an integer) is refused.
     * @param {string} id
     * @param {number} offset
     * @param {IdOptions} [opts]
     * @returns {BookAddress}
     */
    addressAt(id, offset, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_addressAt(this.__wbg_ptr, ptr0, len0, offset, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * [`addressAt`](Self::address_at) over text the host holds and has not
     * registered, with `resolveOf`'s options.
     * @param {string} text
     * @param {number} offset
     * @param {ResolveTextOptions} [opts]
     * @returns {BookAddress}
     */
    addressAtOf(text, offset, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_addressAtOf(this.__wbg_ptr, ptr0, len0, offset, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Ranges of `text` whose chunk this book's last update never saw — the
     * chunks a host would have to re-derive, in `text`'s own byte offsets,
     * as `from, to` pairs.
     *
     * `undefined` when the id is not registered, which is the question a
     * host asks before deciding to register it.
     * @param {string} id
     * @param {string} text
     * @returns {Uint32Array | undefined}
     */
    changedSinceUpdate(id, text) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_changedSinceUpdate(this.__wbg_ptr, ptr0, len0, ptr1, len1);
        let v3;
        if (ret[0] !== 0) {
            v3 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
            wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        }
        return v3;
    }
    /**
     * A copy of the settings the next [`publish`](Self::publish) judges with.
     * @returns {SousSettings}
     */
    config() {
        const ret = wasm.galley_config(this.__wbg_ptr);
        return SousSettings.__wrap(ret);
    }
    /**
     * Adds a project's own versification scheme, by name, from a Copenhagen
     * mapping object (`JSON.parse` of a `.json` mapping, such as one
     * converted from a Paratext `.vrs`). Replaces one defined under the same
     * name; a built-in name (`"ulb"`) is refused. Every entry is checked, and
     * the first bad one throws, naming it.
     * @param {string} name
     * @param {VersificationMapping} mapping
     */
    defineScheme(name, mapping) {
        const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_defineScheme(this.__wbg_ptr, ptr0, len0, mapping);
        if (ret[1]) {
            throw takeFromExternrefTable0(ret[0]);
        }
    }
    /**
     * Cached chunk units. Zero for a one-chapter book: galley does not cache
     * what it cannot reuse.
     * @returns {number}
     */
    entryCount() {
        const ret = wasm.galley_entryCount(this.__wbg_ptr);
        return ret;
    }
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
     * @param {string} id
     * @param {string} needle
     * @param {FindOptions} [opts]
     * @returns {Uint8Array}
     */
    find(id, needle, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(needle, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_find(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v3 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v3;
    }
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
     * @param {string} needle
     * @param {FindOptions} [opts]
     * @returns {Uint8Array}
     */
    findAll(needle, opts) {
        const ptr0 = passStringToWasm0(needle, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_findAll(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * Chunk starts plus one checksum each, and no text — the ~1 KB baseline
     * user land keeps beside a file on disk.
     * @param {string} text
     * @returns {Fingerprint}
     */
    fingerprint(text) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_fingerprint(this.__wbg_ptr, ptr0, len0);
        return Fingerprint.__wrap(ret);
    }
    /**
     * Whether a reference registered from now on keeps the name lane
     * `names()` checks spellings against. One registered before keeps what
     * it had until its text is sent again.
     * @param {boolean} on
     */
    keepReferenceNames(on) {
        wasm.galley_keepReferenceNames(this.__wbg_ptr, on);
    }
    /**
     * Books rescanned for sites rather than replaying cached rows.
     * @returns {number}
     */
    lastLocated() {
        const ret = wasm.galley_lastLocated(this.__wbg_ptr);
        return ret;
    }
    /**
     * Chapters mapped by the last [`publish`](Self::publish).
     * @returns {number}
     */
    lastMapped() {
        const ret = wasm.galley_lastMapped(this.__wbg_ptr);
        return ret;
    }
    /**
     * Targets re-paired against their declared source.
     * @returns {number}
     */
    lastPaired() {
        const ret = wasm.galley_lastPaired(this.__wbg_ptr);
        return ret;
    }
    /**
     * Of those, the ones that kept an observation and re-walked only part.
     * @returns {number}
     */
    lastRemapped() {
        const ret = wasm.galley_lastRemapped(this.__wbg_ptr);
        return ret;
    }
    /**
     * Ids of the target books the last publication left out because their
     * text is not analyzable; `lastSkippedReasons()` holds why, index for
     * index. Every other book published.
     * @returns {string[]}
     */
    lastSkippedBooks() {
        const ret = wasm.galley_lastSkippedBooks(this.__wbg_ptr);
        var v1 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * Why each of `lastSkippedBooks()` was left out, in the same order, as
     * text such as "chapter 1 overlaps an earlier chapter".
     * @returns {string[]}
     */
    lastSkippedReasons() {
        const ret = wasm.galley_lastSkippedReasons(this.__wbg_ptr);
        var v1 = getArrayJsValueFromWasm0(ret[0], ret[1]);
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * Declared sources the source-copy lane would have read and could not,
     * because they were registered while `settings.source_copy` was off and so
     * kept no word lane.
     *
     * Nonzero after turning the lane on means "re-send those references'
     * text", not "nothing was found".
     * @returns {number}
     */
    lastWordlessReferences() {
        const ret = wasm.galley_lastWordlessReferences(this.__wbg_ptr);
        return ret;
    }
    /**
     * One registered book's diagnostics, off its retained text.
     *
     * Onion has no lint door of its own: a lint report crosses the wall as
     * the `diagnostics` section of a parse buffer, so this is
     * [`parse`](Self::parse) with that section alone asked for, read by the
     * same `reader.ts`.
     * @param {string} id
     * @returns {Uint8Array}
     */
    lint(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_lint(this.__wbg_ptr, ptr0, len0);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * Where `verse` (`"GEN 31:55"`), numbered by scheme `from`, is under
     * scheme `to` ([`MappedVerse`]). Either name may be a built-in
     * or a defined scheme.
     * @param {string} from
     * @param {string} to
     * @param {string} verse
     * @returns {MappedVerse}
     */
    mapVerse(from, to, verse) {
        const ptr0 = passStringToWasm0(from, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(to, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(verse, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.galley_mapVerse(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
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
     * @param {string} id
     * @param {MaskOptions} [opts]
     * @returns {Uint8Array}
     */
    mask(id, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_mask(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * [`mask`](Self::mask) over text the host holds and has not registered,
     * with the same options. Over a registered book's exact text the two
     * doors answer the same buffer.
     * @param {string} text
     * @param {MaskTextOptions} [opts]
     * @returns {Uint8Array}
     */
    maskOf(text, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_maskOf(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * Chunk units computed rather than reused, cumulative.
     * @returns {number}
     */
    misses() {
        const ret = wasm.galley_misses(this.__wbg_ptr);
        return ret;
    }
    /**
     * Spellings of one name across the targets ([`NamesResult`]), checked
     * against each book's reference where one kept the name lane. Never
     * published: a reviewer asks for it.
     * @returns {NamesResult}
     */
    names() {
        const ret = wasm.galley_names(this.__wbg_ptr);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * `{ budgetBytes? }` bounds resident products; omit it for 16 MB.
     * @param {GalleyOptions} [opts]
     */
    constructor(opts) {
        const ret = wasm.galley_new(isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        this.__wbg_ptr = ret[0];
        GalleyFinalization.register(this, this.__wbg_ptr, this);
        return this;
    }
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
     * @param {string} target_id
     * @param {string} source_id
     * @param {OverlayOptions} [opts]
     * @returns {Edits}
     */
    overlay(target_id, source_id, opts) {
        const ptr0 = passStringToWasm0(target_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(source_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_overlay(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return Edits.__wrap(ret[0]);
    }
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
     * @param {string} target_id
     * @param {string} source_id
     * @param {OverlayOptions} [opts]
     * @returns {OverlayReport}
     */
    overlayReport(target_id, source_id, opts) {
        const ptr0 = passStringToWasm0(target_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(source_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_overlayReport(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * The same transaction applied — the target's own bytes under the
     * source's structure. [`overlay`](Self::overlay) is what an editor wants;
     * this is for a caller that only needs the string.
     * @param {string} target_id
     * @param {string} source_id
     * @param {OverlayOptions} [opts]
     * @returns {string}
     */
    overlayText(target_id, source_id, opts) {
        let deferred4_0;
        let deferred4_1;
        try {
            const ptr0 = passStringToWasm0(target_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passStringToWasm0(source_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            const ret = wasm.galley_overlayText(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
            var ptr3 = ret[0];
            var len3 = ret[1];
            if (ret[3]) {
                ptr3 = 0; len3 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred4_0 = ptr3;
            deferred4_1 = len3;
            return getStringFromWasm0(ptr3, len3);
        } finally {
            wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
        }
    }
    /**
     * A whole book walked in step across two schemes
     * ([`PairedVerses`]`[]`): each unit is the verses on each side that map
     * only to each other. `book` is a USFM code (`"PSA"`).
     * @param {string} from
     * @param {string} to
     * @param {string} book
     * @returns {PairedVerses[]}
     */
    pairs(from, to, book) {
        const ptr0 = passStringToWasm0(from, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(to, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(book, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.galley_pairs(this.__wbg_ptr, ptr0, len0, ptr1, len1, ptr2, len2);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * One registered book, plated — the same buffer `onion_wasm::parse`
     * returns for that text, with the lex, the tree and the lint walk reused
     * for every chunk whose bytes did not change.
     *
     * Read it with the same `reader.ts` the stateless door's output uses:
     * nothing here is a new rendering, only a cheaper route to the same
     * bytes. A book that retains no text refuses.
     * @param {string} id
     * @param {ParseOptions} [opts]
     * @returns {Uint8Array}
     */
    parse(id, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_parse(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * [`parse`](Self::parse) over text the host holds and has not registered
     * — a preview pane, a file not yet in the project.
     *
     * The chunk cache keys on content, so an unregistered copy of a
     * registered book still hits; what it costs over the id door is the
     * string crossing the wall.
     * @param {string} text
     * @param {ParseTextOptions} [opts]
     * @returns {Uint8Array}
     */
    parseText(text, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_parseText(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * Every place in one registered book, in order (`Place[]`): the
     * introduction, each chapter's head, each title (verse 0) and each
     * verse's tile, with the address `addressAt` answers anywhere inside it.
     * `opening..to` tile the text, so the list is what a host steps through
     * ("one more above"), groups hunks by, and keys a place on.
     * @param {string} id
     * @param {IdOptions} [opts]
     * @returns {Place[]}
     */
    places(id, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_places(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * [`places`](Self::places) over text the host holds and has not
     * registered, with `resolveOf`'s options.
     * @param {string} text
     * @param {ResolveTextOptions} [opts]
     * @returns {Place[]}
     */
    placesOf(text, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_placesOf(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * One complete corpus publication over every target, in canonical book
     * order, in raw-book UTF-16 — the buffer `FindingsSnapshot.open` reads.
     *
     * A snapshot replaces the previous one whole; row positions are valid
     * only inside the buffer they came from.
     * @returns {Uint8Array}
     */
    publish() {
        const ret = wasm.galley_publish(this.__wbg_ptr);
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
    /**
     * Drop a book, its text, and its cached rows. `false` when the id was
     * never registered.
     * @param {string} id
     * @returns {boolean}
     */
    remove(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_remove(this.__wbg_ptr, ptr0, len0);
        return ret !== 0;
    }
    /**
     * Resident bytes across the whole handle: the Pantry's texts and
     * products, and the Expediter's own cached rows.
     * @returns {number}
     */
    residentBytes() {
        const ret = wasm.galley_residentBytes(this.__wbg_ptr);
        return ret;
    }
    /**
     * Where an address is in one registered book's text: found,
     * missing or ambiguous, never a silent nearest. The rules are
     * `onion/src/resolve.md`; the answer is a [`Resolution`] in bytes unless
     * `utf16` asks otherwise.
     *
     * A reference registered without `keepText` answers a book, an intro or
     * chapters from its `Toc`, in bytes; a verse needs the text (segment
     * letters, the opening walk) and is refused by name.
     * @param {string} id
     * @param {Address} address
     * @param {IdOptions} [opts]
     * @returns {Resolution}
     */
    resolve(id, address, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_resolve(this.__wbg_ptr, ptr0, len0, address, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * [`resolve`](Self::resolve) over text the host holds and has not
     * registered, with the same options. Over a registered book's exact text
     * the two doors answer the same, and every address kind answers,
     * since the text is here.
     * @param {string} text
     * @param {Address} address
     * @param {ResolveTextOptions} [opts]
     * @returns {Resolution}
     */
    resolveOf(text, address, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_resolveOf(this.__wbg_ptr, ptr0, len0, address, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * The scheme a registered book follows (its own declaration, or its
     * source's for `"followSource"`), or `undefined`.
     * @param {string} id
     * @returns {string | undefined}
     */
    schemeOf(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_schemeOf(this.__wbg_ptr, ptr0, len0);
        let v2;
        if (ret[0] !== 0) {
            v2 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v2;
    }
    /**
     * Replaces them. No chapter is remapped and no book refolded — judging
     * reads the config, mapping does not — so a knob flip costs a re-judge.
     * @param {SousSettings} settings
     */
    setConfig(settings) {
        _assertClass(settings, SousSettings);
        var ptr0 = settings.__destroy_into_raw();
        wasm.galley_setConfig(this.__wbg_ptr, ptr0);
    }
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
     * @param {string} id
     * @param {OverlayOptions} [opts]
     * @returns {Skeleton}
     */
    skeleton(id, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_skeleton(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * Which built-in scheme the books in `scope` follow, from what they
     * have ([`SniffResult`]). A suggestion for a book that declares
     * nothing: nothing here applies it.
     *
     * `{ scope }` is `findAll`'s, default `"targets"`; every book in it must
     * retain its text (a reference needs `keepText`). Sniff the whole text
     * at once: one book alone has few rules to vote with.
     * @param {{ scope?: Scope }} [opts]
     * @returns {SniffResult}
     */
    sniff(opts) {
        const ret = wasm.galley_sniff(this.__wbg_ptr, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * The `sourceHash` of the text an id holds: onion's `xxh3Text` of it, a
     * bigint. What the id doors' `expect` checks against.
     * @param {string} id
     * @returns {bigint}
     */
    sourceHash(id) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_sourceHash(this.__wbg_ptr, ptr0, len0);
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return BigInt.asUintN(64, ret[0]);
    }
    /**
     * A TARGET block's address, answered in the source — the mirror of
     * [`targetNodeFor`](Self::target_node_for), and the same three answers.
     * @param {string} target_id
     * @param {string} source_id
     * @param {BlockAddress} address
     * @param {OverlayOptions} [opts]
     * @returns {Equivalent}
     */
    sourceNodeFor(target_id, source_id, address, opts) {
        const ptr0 = passStringToWasm0(target_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(source_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_sourceNodeFor(this.__wbg_ptr, ptr0, len0, ptr1, len1, address, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * The SRS spelling of a span of one registered book's text, or
     * `undefined` outside any verse; offsets in bytes unless `utf16`.
     * @param {string} id
     * @param {number} from
     * @param {number} to
     * @param {IdOptions} [opts]
     * @returns {string | undefined}
     */
    srsAt(id, from, to, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_srsAt(this.__wbg_ptr, ptr0, len0, from, to, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        let v2;
        if (ret[0] !== 0) {
            v2 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v2;
    }
    /**
     * [`srsAt`](Self::srs_at) over text the host holds.
     * @param {string} text
     * @param {number} from
     * @param {number} to
     * @param {ResolveTextOptions} [opts]
     * @returns {string | undefined}
     */
    srsAtOf(text, from, to, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_srsAtOf(this.__wbg_ptr, ptr0, len0, from, to, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        let v2;
        if (ret[0] !== 0) {
            v2 = getStringFromWasm0(ret[0], ret[1]);
            wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        }
        return v2;
    }
    /**
     * Where an SRS reference is in one registered book's text (`JON 2:8!2-4`,
     * `JON 1:13!f!5`, `MAT 1:1!5+2`); offsets in bytes unless `utf16`.
     * @param {string} id
     * @param {string} reference
     * @param {IdOptions} [opts]
     * @returns {SrsLocation}
     */
    srsLocate(id, reference, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(reference, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_srsLocate(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * [`srsLocate`](Self::srs_locate) over text the host holds.
     * @param {string} text
     * @param {string} reference
     * @param {ResolveTextOptions} [opts]
     * @returns {SrsLocation}
     */
    srsLocateOf(text, reference, opts) {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(reference, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_srsLocateOf(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
    /**
     * The structure recipe's text, the verse-text mask's sibling. No book
     * retains a structure projection, so this door takes text only.
     * @param {string} text
     * @param {LexOptions} [opts]
     * @returns {string}
     */
    structureTextOf(text, opts) {
        let deferred3_0;
        let deferred3_1;
        try {
            const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ret = wasm.galley_structureTextOf(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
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
     * @param {string} target_id
     * @param {string} source_id
     * @param {BlockAddress} address
     * @param {OverlayOptions} [opts]
     * @returns {Equivalent}
     */
    targetNodeFor(target_id, source_id, address, opts) {
        const ptr0 = passStringToWasm0(target_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(source_id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.galley_targetNodeFor(this.__wbg_ptr, ptr0, len0, ptr1, len1, address, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[2]) {
            throw takeFromExternrefTable0(ret[1]);
        }
        return takeFromExternrefTable0(ret[0]);
    }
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
     * @param {string} id
     * @param {TocOptions} [opts]
     * @returns {Uint8Array}
     */
    toc(id, opts) {
        const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.galley_toc(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v2;
    }
    /**
     * The same over every registered book in `scope`, in canonical book order
     * — the project-wide census, and the call that takes one parse per book
     * off a project's open.
     *
     * The scope is wider than `findAll`'s on purpose: a reference that kept no
     * text still kept its `Toc`, so it is listed. The one thing it cannot
     * answer is `utf16`, because the table that rebases offsets travels with
     * the text.
     * @param {CensusOptions} [opts]
     * @returns {Uint8Array}
     */
    tocAll(opts) {
        const ret = wasm.galley_tocAll(this.__wbg_ptr, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        if (ret[3]) {
            throw takeFromExternrefTable0(ret[2]);
        }
        var v1 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
        return v1;
    }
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
     * @param {string} id
     * @param {string} text
     * @param {UpdateOptions} [opts]
     * @returns {string}
     */
    update(id, text, opts) {
        let deferred4_0;
        let deferred4_1;
        try {
            const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            const ret = wasm.galley_update(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
            var ptr3 = ret[0];
            var len3 = ret[1];
            if (ret[3]) {
                ptr3 = 0; len3 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred4_0 = ptr3;
            deferred4_1 = len3;
            return getStringFromWasm0(ptr3, len3);
        } finally {
            wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
        }
    }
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
     * @param {string} id
     * @param {string} text
     * @param {ReferenceOptions} [opts]
     * @returns {string}
     */
    updateReference(id, text, opts) {
        let deferred4_0;
        let deferred4_1;
        try {
            const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ptr1 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            const ret = wasm.galley_updateReference(this.__wbg_ptr, ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
            var ptr3 = ret[0];
            var len3 = ret[1];
            if (ret[3]) {
                ptr3 = 0; len3 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred4_0 = ptr3;
            deferred4_1 = len3;
            return getStringFromWasm0(ptr3, len3);
        } finally {
            wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
        }
    }
    /**
     * One registered book's verse text, off the projection it already
     * retains — no mask is cut and no text crosses in.
     *
     * A reference registered without its text retains no projection and
     * refuses.
     * @param {string} id
     * @returns {string}
     */
    verseText(id) {
        let deferred3_0;
        let deferred3_1;
        try {
            const ptr0 = passStringToWasm0(id, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ret = wasm.galley_verseText(this.__wbg_ptr, ptr0, len0);
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
    /**
     * The verse text of loose text. See [`parse_text`](Self::parse_text).
     *
     * The string alone: a consumer that needs to get back to the source asks
     * [`mask_of`](Self::mask_of) for the same cut's map.
     * @param {string} text
     * @param {LexOptions} [opts]
     * @returns {string}
     */
    verseTextOf(text, opts) {
        let deferred3_0;
        let deferred3_1;
        try {
            const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len0 = WASM_VECTOR_LEN;
            const ret = wasm.galley_verseTextOf(this.__wbg_ptr, ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
            var ptr2 = ret[0];
            var len2 = ret[1];
            if (ret[3]) {
                ptr2 = 0; len2 = 0;
                throw takeFromExternrefTable0(ret[2]);
            }
            deferred3_0 = ptr2;
            deferred3_1 = len2;
            return getStringFromWasm0(ptr2, len2);
        } finally {
            wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
        }
    }
}
if (Symbol.dispose) Galley.prototype[Symbol.dispose] = Galley.prototype.free;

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
    static __wrap(ptr) {
        const obj = Object.create(SousSettings.prototype);
        obj.__wbg_ptr = ptr;
        SousSettingsFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SousSettingsFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_soussettings_free(ptr, 0);
    }
    /**
     * @returns {number}
     */
    get book_rate_min_bp() {
        const ret = wasm.__wbg_get_soussettings_book_rate_min_bp(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {number}
     */
    get book_rate_min_uses() {
        const ret = wasm.__wbg_get_soussettings_book_rate_min_uses(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get book_rate_ratio() {
        const ret = wasm.__wbg_get_soussettings_book_rate_ratio(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {boolean}
     */
    get book_rate() {
        const ret = wasm.__wbg_get_soussettings_book_rate(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get bracket_max_verses() {
        const ret = wasm.__wbg_get_soussettings_bracket_max_verses(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get brackets() {
        const ret = wasm.__wbg_get_soussettings_brackets(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get casing_ignore_upper() {
        const ret = wasm.__wbg_get_soussettings_casing_ignore_upper(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get casing_slip_max() {
        const ret = wasm.__wbg_get_soussettings_casing_slip_max(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get casing_slip_usual_min() {
        const ret = wasm.__wbg_get_soussettings_casing_slip_usual_min(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get casing() {
        const ret = wasm.__wbg_get_soussettings_casing(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get doubled_bare() {
        const ret = wasm.__wbg_get_soussettings_doubled_bare(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get doubled_separated() {
        const ret = wasm.__wbg_get_soussettings_doubled_separated(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get doubled() {
        const ret = wasm.__wbg_get_soussettings_doubled(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get doubles_productive_bp() {
        const ret = wasm.__wbg_get_soussettings_doubles_productive_bp(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {boolean}
     */
    get exact_neighbor() {
        const ret = wasm.__wbg_get_soussettings_exact_neighbor(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get lengths_enabled() {
        const ret = wasm.__wbg_get_soussettings_lengths_enabled(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get letter_runs() {
        const ret = wasm.__wbg_get_soussettings_letter_runs(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get min_verses() {
        const ret = wasm.__wbg_get_soussettings_min_verses(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get placement() {
        const ret = wasm.__wbg_get_soussettings_placement(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get pooled_neighbor() {
        const ret = wasm.__wbg_get_soussettings_pooled_neighbor(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get presence() {
        const ret = wasm.__wbg_get_soussettings_presence(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get rarity() {
        const ret = wasm.__wbg_get_soussettings_rarity(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {boolean}
     */
    get run_shape() {
        const ret = wasm.__wbg_get_soussettings_run_shape(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get sentence_spacing_max_bp() {
        const ret = wasm.__wbg_get_soussettings_sentence_spacing_max_bp(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {number}
     */
    get sentence_spacing_singles_min() {
        const ret = wasm.__wbg_get_soussettings_sentence_spacing_singles_min(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get sentence_spacing() {
        const ret = wasm.__wbg_get_soussettings_sentence_spacing(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get sentence_start_upper_bp() {
        const ret = wasm.__wbg_get_soussettings_sentence_start_upper_bp(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {boolean}
     */
    get sentence_start() {
        const ret = wasm.__wbg_get_soussettings_sentence_start(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get source_copy_min_run() {
        const ret = wasm.__wbg_get_soussettings_source_copy_min_run(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {boolean}
     */
    get source_copy() {
        const ret = wasm.__wbg_get_soussettings_source_copy(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get support_floor() {
        const ret = wasm.__wbg_get_soussettings_support_floor(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get terminal_lower_share_bp() {
        const ret = wasm.__wbg_get_soussettings_terminal_lower_share_bp(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {number}
     */
    get terminal_upper_share_bp() {
        const ret = wasm.__wbg_get_soussettings_terminal_upper_share_bp(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {number}
     */
    get word_length_max_uses() {
        const ret = wasm.__wbg_get_soussettings_word_length_max_uses(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get word_length_sigma() {
        const ret = wasm.__wbg_get_soussettings_word_length_sigma(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {boolean}
     */
    get word_length() {
        const ret = wasm.__wbg_get_soussettings_word_length(this.__wbg_ptr);
        return ret !== 0;
    }
    /**
     * @returns {number}
     */
    get word_support_floor() {
        const ret = wasm.__wbg_get_soussettings_word_support_floor(this.__wbg_ptr);
        return ret >>> 0;
    }
    /**
     * @returns {number}
     */
    get z_long() {
        const ret = wasm.__wbg_get_soussettings_z_long(this.__wbg_ptr);
        return ret;
    }
    /**
     * @returns {number}
     */
    get z_short() {
        const ret = wasm.__wbg_get_soussettings_z_short(this.__wbg_ptr);
        return ret;
    }
    /**
     * @param {number} arg0
     */
    set book_rate_min_bp(arg0) {
        wasm.__wbg_set_soussettings_book_rate_min_bp(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set book_rate_min_uses(arg0) {
        wasm.__wbg_set_soussettings_book_rate_min_uses(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set book_rate_ratio(arg0) {
        wasm.__wbg_set_soussettings_book_rate_ratio(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set book_rate(arg0) {
        wasm.__wbg_set_soussettings_book_rate(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set bracket_max_verses(arg0) {
        wasm.__wbg_set_soussettings_bracket_max_verses(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set brackets(arg0) {
        wasm.__wbg_set_soussettings_brackets(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set casing_ignore_upper(arg0) {
        wasm.__wbg_set_soussettings_casing_ignore_upper(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set casing_slip_max(arg0) {
        wasm.__wbg_set_soussettings_casing_slip_max(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set casing_slip_usual_min(arg0) {
        wasm.__wbg_set_soussettings_casing_slip_usual_min(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set casing(arg0) {
        wasm.__wbg_set_soussettings_casing(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set doubled_bare(arg0) {
        wasm.__wbg_set_soussettings_doubled_bare(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set doubled_separated(arg0) {
        wasm.__wbg_set_soussettings_doubled_separated(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set doubled(arg0) {
        wasm.__wbg_set_soussettings_doubled(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set doubles_productive_bp(arg0) {
        wasm.__wbg_set_soussettings_doubles_productive_bp(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set exact_neighbor(arg0) {
        wasm.__wbg_set_soussettings_exact_neighbor(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set lengths_enabled(arg0) {
        wasm.__wbg_set_soussettings_lengths_enabled(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set letter_runs(arg0) {
        wasm.__wbg_set_soussettings_letter_runs(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set min_verses(arg0) {
        wasm.__wbg_set_soussettings_min_verses(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set placement(arg0) {
        wasm.__wbg_set_soussettings_placement(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set pooled_neighbor(arg0) {
        wasm.__wbg_set_soussettings_pooled_neighbor(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set presence(arg0) {
        wasm.__wbg_set_soussettings_presence(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set rarity(arg0) {
        wasm.__wbg_set_soussettings_rarity(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set run_shape(arg0) {
        wasm.__wbg_set_soussettings_run_shape(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set sentence_spacing_max_bp(arg0) {
        wasm.__wbg_set_soussettings_sentence_spacing_max_bp(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set sentence_spacing_singles_min(arg0) {
        wasm.__wbg_set_soussettings_sentence_spacing_singles_min(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set sentence_spacing(arg0) {
        wasm.__wbg_set_soussettings_sentence_spacing(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set sentence_start_upper_bp(arg0) {
        wasm.__wbg_set_soussettings_sentence_start_upper_bp(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set sentence_start(arg0) {
        wasm.__wbg_set_soussettings_sentence_start(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set source_copy_min_run(arg0) {
        wasm.__wbg_set_soussettings_source_copy_min_run(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set source_copy(arg0) {
        wasm.__wbg_set_soussettings_source_copy(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set support_floor(arg0) {
        wasm.__wbg_set_soussettings_support_floor(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set terminal_lower_share_bp(arg0) {
        wasm.__wbg_set_soussettings_terminal_lower_share_bp(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set terminal_upper_share_bp(arg0) {
        wasm.__wbg_set_soussettings_terminal_upper_share_bp(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set word_length_max_uses(arg0) {
        wasm.__wbg_set_soussettings_word_length_max_uses(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set word_length_sigma(arg0) {
        wasm.__wbg_set_soussettings_word_length_sigma(this.__wbg_ptr, arg0);
    }
    /**
     * @param {boolean} arg0
     */
    set word_length(arg0) {
        wasm.__wbg_set_soussettings_word_length(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set word_support_floor(arg0) {
        wasm.__wbg_set_soussettings_word_support_floor(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set z_long(arg0) {
        wasm.__wbg_set_soussettings_z_long(this.__wbg_ptr, arg0);
    }
    /**
     * @param {number} arg0
     */
    set z_short(arg0) {
        wasm.__wbg_set_soussettings_z_short(this.__wbg_ptr, arg0);
    }
}
if (Symbol.dispose) SousSettings.prototype[Symbol.dispose] = SousSettings.prototype.free;

/**
 * The same merge as replay splices over the BASELINE — the hot-path shape, for
 * an editor that would rather apply a transaction than replace a document.
 *
 * `spans` is `[from, to]` per splice in BASELINE UTF-16; `inserts` is
 * `[from, to]` per splice in CURRENT UTF-16, the text to put there. An empty
 * insert is a deletion; `from == to` in `spans` is an insertion.
 */
export class Splices {
    static __wrap(ptr) {
        const obj = Object.create(Splices.prototype);
        obj.__wbg_ptr = ptr;
        SplicesFinalization.register(obj, obj.__wbg_ptr, obj);
        return obj;
    }
    __destroy_into_raw() {
        const ptr = this.__wbg_ptr;
        this.__wbg_ptr = 0;
        SplicesFinalization.unregister(this);
        return ptr;
    }
    free() {
        const ptr = this.__destroy_into_raw();
        wasm.__wbg_splices_free(ptr, 0);
    }
    /**
     * @returns {Uint32Array}
     */
    get inserts() {
        const ret = wasm.splices_inserts(this.__wbg_ptr);
        var v1 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
    /**
     * @returns {Uint32Array}
     */
    get spans() {
        const ret = wasm.splices_spans(this.__wbg_ptr);
        var v1 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
        wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
        return v1;
    }
}
if (Symbol.dispose) Splices.prototype[Symbol.dispose] = Splices.prototype.free;

/**
 * One attribute name against one marker row: the `AttrResolution` code.
 *
 * An empty name is the bare default-value form, which resolves through the
 * row's own default — so it is a legitimate argument, not a mistake.
 * @param {string} name
 * @param {number} marker
 * @returns {number}
 */
export function attrResolve(name, marker) {
    const ptr0 = passStringToWasm0(name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.attrResolve(ptr0, len0, marker);
    return ret >>> 0;
}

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
 * @param {string} text
 * @param {number} from
 * @param {number} to
 * @param {AttrsOptions} [opts]
 * @returns {Uint32Array}
 */
export function attrs(text, from, to, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.attrs(ptr0, len0, from, to, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[3]) {
        throw takeFromExternrefTable0(ret[2]);
    }
    var v2 = getArrayU32FromWasm0(ret[0], ret[1]).slice();
    wasm.__wbindgen_free(ret[0], ret[1] * 4, 4);
    return v2;
}

/**
 * The first `\id`'s book code — `"GEN"`. EMPTY when the document declares
 * none (real in the wild: BSB Ecclesiastes); the `missing-id` diagnostic is
 * where that becomes a finding, not here.
 * @param {string} text
 * @param {LexOptions} [opts]
 * @returns {string}
 */
export function book(text, opts) {
    let deferred3_0;
    let deferred3_1;
    try {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.book(ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        var ptr2 = ret[0];
        var len2 = ret[1];
        if (ret[3]) {
            ptr2 = 0; len2 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred3_0 = ptr2;
        deferred3_1 = len2;
        return getStringFromWasm0(ptr2, len2);
    } finally {
        wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
    }
}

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
 * @param {readonly CustomMarker[]} list
 * @param {CustomMarkerOptions} [opts]
 * @returns {CustomMarkers}
 */
export function customMarkers(list, opts) {
    const ret = wasm.customMarkers(list, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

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
 * @param {string} text
 * @returns {CustomMarkers}
 */
export function customMarkersFromMarkersExt(text) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.customMarkersFromMarkersExt(ptr0, len0);
    return ret;
}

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
 * @param {string} baseline
 * @param {string} current
 * @param {DiffOptions} opts
 * @returns {DiffSkeleton}
 */
export function diff(baseline, current, opts) {
    const ptr0 = passStringToWasm0(baseline, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ptr1 = passStringToWasm0(current, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len1 = WASM_VECTOR_LEN;
    const ret = wasm.diff(ptr0, len0, ptr1, len1, opts);
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

/**
 * The formatted document. `format_edits` applied, in one call.
 * @param {string} text
 * @param {FormatOpts} opts
 * @returns {string}
 */
export function format(text, opts) {
    let deferred2_0;
    let deferred2_1;
    try {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        _assertClass(opts, FormatOpts);
        const ret = wasm.format(ptr0, len0, opts.__wbg_ptr);
        deferred2_0 = ret[0];
        deferred2_1 = ret[1];
        return getStringFromWasm0(ret[0], ret[1]);
    } finally {
        wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
    }
}

/**
 * The formatter's edit list, offsets converted to UTF-16 here.
 *
 * The index is built per call: an edit list is small and the conversion is
 * random-access (edits are sorted, but a stride index is ~0.1ms and this is a
 * user-triggered path, not a keystroke one).
 * @param {string} text
 * @param {FormatOpts} opts
 * @returns {Edits}
 */
export function formatEdits(text, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    _assertClass(opts, FormatOpts);
    const ret = wasm.formatEdits(ptr0, len0, opts.__wbg_ptr);
    return Edits.__wrap(ret);
}

/**
 * The same transaction bounded to `from..to` (UTF-16, the offsets the editor
 * already holds — a chapter's span out of the `chapters` read).
 *
 * The range crosses the wall in UTF-16 and is translated here, on the same
 * index the edits go out through. The policy is the library's: an edit is kept
 * only if its whole span is inside, a multi-edit claim only if all of it is,
 * and a pure insertion sitting ON either edge is inside.
 * @param {string} text
 * @param {number} from
 * @param {number} to
 * @param {FormatOpts} opts
 * @returns {Edits}
 */
export function formatEditsIn(text, from, to, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    _assertClass(opts, FormatOpts);
    const ret = wasm.formatEditsIn(ptr0, len0, from, to, opts.__wbg_ptr);
    return Edits.__wrap(ret);
}

/**
 * The machine spelling of one address or a list: `"MAT 1:20-2:3; MRK 1:1"`.
 * @param {BookAddress | BookAddress[]} refs
 * @returns {string}
 */
export function formatReference(refs) {
    let deferred2_0;
    let deferred2_1;
    try {
        const ret = wasm.formatReference(refs);
        var ptr1 = ret[0];
        var len1 = ret[1];
        if (ret[3]) {
            ptr1 = 0; len1 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred2_0 = ptr1;
        deferred2_1 = len1;
        return getStringFromWasm0(ptr1, len1);
    } finally {
        wasm.__wbindgen_free(deferred2_0, deferred2_1, 1);
    }
}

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
 * @param {string} text
 * @param {number} utf16
 * @param {LexOptions} [opts]
 * @returns {string}
 */
export function locate(text, utf16, opts) {
    let deferred3_0;
    let deferred3_1;
    try {
        const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ret = wasm.locate(ptr0, len0, utf16, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        var ptr2 = ret[0];
        var len2 = ret[1];
        if (ret[3]) {
            ptr2 = 0; len2 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred3_0 = ptr2;
        deferred3_1 = len2;
        return getStringFromWasm0(ptr2, len2);
    } finally {
        wasm.__wbindgen_free(deferred3_0, deferred3_1, 1);
    }
}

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
 * @param {string} text
 * @param {string} recipe
 * @param {LexOptions} [opts]
 * @returns {object}
 */
export function mask(text, recipe, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ptr1 = passStringToWasm0(recipe, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len1 = WASM_VECTOR_LEN;
    const ret = wasm.mask(ptr0, len0, ptr1, len1, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

/**
 * The merged document. An unknown unit id REJECTS loudly — the caller must
 * re-diff, and there is no fuzzy stale-id fallback.
 * @param {string} baseline
 * @param {string} current
 * @param {Decisions} decisions
 * @param {string} _default
 * @param {LexOptions} [opts]
 * @returns {string}
 */
export function merge(baseline, current, decisions, _default, opts) {
    let deferred5_0;
    let deferred5_1;
    try {
        const ptr0 = passStringToWasm0(baseline, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(current, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ptr2 = passStringToWasm0(_default, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len2 = WASM_VECTOR_LEN;
        const ret = wasm.merge(ptr0, len0, ptr1, len1, decisions, ptr2, len2, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
        var ptr4 = ret[0];
        var len4 = ret[1];
        if (ret[3]) {
            ptr4 = 0; len4 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred5_0 = ptr4;
        deferred5_1 = len4;
        return getStringFromWasm0(ptr4, len4);
    } finally {
        wasm.__wbindgen_free(deferred5_0, deferred5_1, 1);
    }
}

/**
 * @param {string} baseline
 * @param {string} current
 * @param {Decisions} decisions
 * @param {string} _default
 * @param {LexOptions} [opts]
 * @returns {Splices}
 */
export function mergeSplices(baseline, current, decisions, _default, opts) {
    const ptr0 = passStringToWasm0(baseline, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ptr1 = passStringToWasm0(current, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len1 = WASM_VECTOR_LEN;
    const ptr2 = passStringToWasm0(_default, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len2 = WASM_VECTOR_LEN;
    const ret = wasm.mergeSplices(ptr0, len0, ptr1, len1, decisions, ptr2, len2, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return Splices.__wrap(ret[0]);
}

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
 * @param {string} text
 * @param {ParseTextOptions} [opts]
 * @returns {Uint8Array}
 */
export function parse(text, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.parse(ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[3]) {
        throw takeFromExternrefTable0(ret[2]);
    }
    var v2 = getArrayU8FromWasm0(ret[0], ret[1]).slice();
    wasm.__wbindgen_free(ret[0], ret[1] * 1, 1);
    return v2;
}

/**
 * The machine spelling (the Scripture Referencing Standard's basic
 * reference), read strictly: `{ ok: true, addresses }`, or `{ ok: false,
 * error, at }` with a stable error name and a UTF-16 offset. `book` reads a
 * list whose first reference leaves its book out (`"5:3-12"`).
 * @param {string} text
 * @param {{ book?: string }} [opts]
 * @returns {ReferenceParse}
 */
export function parseReference(text, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.parseReference(ptr0, len0, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

/**
 * A reference in the standard's full spelling, read: `{ ok: true, canonical,
 * within }`, where `within` is the basic reference each range lies in (a
 * `BookAddress`, or `null` for a named reference, `end`, or a range across
 * books), or `{ ok: false, error, at }` with a UTF-16 offset.
 * @param {string} text
 * @returns {SrsParse}
 */
export function parseSrs(text) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.parseSrs(ptr0, len0);
    return ret;
}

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
 * @param {string} text
 * @param {Address} address
 * @param {ResolveTextOptions} [opts]
 * @returns {Resolution}
 */
export function resolve(text, address, opts) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.resolve(ptr0, len0, address, isLikeNone(opts) ? 0 : addToExternrefTable0(opts));
    if (ret[2]) {
        throw takeFromExternrefTable0(ret[1]);
    }
    return takeFromExternrefTable0(ret[0]);
}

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
 * @param {CustomMarkers} markers
 */
export function setCustomMarkers(markers) {
    const ret = wasm.setCustomMarkers(markers);
    if (ret[1]) {
        throw takeFromExternrefTable0(ret[0]);
    }
}

/**
 * What a person reads: `"Mateo 5:3-7"`. The book's name and the word for an
 * introduction are the caller's, in the project's language.
 * @param {BookAddress} address
 * @param {string} book_name
 * @param {string} intro
 * @returns {string}
 */
export function showReference(address, book_name, intro) {
    let deferred4_0;
    let deferred4_1;
    try {
        const ptr0 = passStringToWasm0(book_name, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len0 = WASM_VECTOR_LEN;
        const ptr1 = passStringToWasm0(intro, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
        const len1 = WASM_VECTOR_LEN;
        const ret = wasm.showReference(address, ptr0, len0, ptr1, len1);
        var ptr3 = ret[0];
        var len3 = ret[1];
        if (ret[3]) {
            ptr3 = 0; len3 = 0;
            throw takeFromExternrefTable0(ret[2]);
        }
        deferred4_0 = ptr3;
        deferred4_1 = len3;
        return getStringFromWasm0(ptr3, len3);
    } finally {
        wasm.__wbindgen_free(deferred4_0, deferred4_1, 1);
    }
}

/**
 * A CodeMirror offset as a source byte offset. Rebuilds the 1.6% stride index
 * per call (~0.1ms) — honest and stateless at a handful of calls per user
 * interaction, which is what a cursor-to-sid lookup is.
 * @param {string} text
 * @param {number} utf16
 * @returns {number}
 */
export function toByte(text, utf16) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.toByte(ptr0, len0, utf16);
    return ret >>> 0;
}

/**
 * A source byte offset as a CodeMirror offset. Same deal.
 * @param {string} text
 * @param {number} byte
 * @returns {number}
 */
export function toUtf16(text, byte) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.toUtf16(ptr0, len0, byte);
    return ret >>> 0;
}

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
 * @param {Uint8Array} bytes
 * @returns {bigint}
 */
export function xxh3(bytes) {
    const ptr0 = passArray8ToWasm0(bytes, wasm.__wbindgen_malloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.xxh3(ptr0, len0);
    return BigInt.asUintN(64, ret);
}

/**
 * [`xxh3`] over a string's UTF-8, without a `TextEncoder` round trip on the
 * JS side.
 * @param {string} text
 * @returns {bigint}
 */
export function xxh3Text(text) {
    const ptr0 = passStringToWasm0(text, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
    const len0 = WASM_VECTOR_LEN;
    const ret = wasm.xxh3Text(ptr0, len0);
    return BigInt.asUintN(64, ret);
}
function __wbg_get_imports() {
    const import0 = {
        __proto__: null,
        __wbg_Error_408e67f47ca7b58b: function(arg0, arg1) {
            const ret = Error(getStringFromWasm0(arg0, arg1));
            return ret;
        },
        __wbg___wbindgen_bigint_get_as_i64_c4ecf48528083721: function(arg0, arg1) {
            const v = arg1;
            const ret = typeof(v) === 'bigint' ? v : undefined;
            getDataViewMemory0().setBigInt64(arg0 + 8 * 1, isLikeNone(ret) ? BigInt(0) : ret, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, !isLikeNone(ret), true);
        },
        __wbg___wbindgen_boolean_get_c9c83ebd41b34df3: function(arg0) {
            const v = arg0;
            const ret = typeof(v) === 'boolean' ? v : undefined;
            return isLikeNone(ret) ? 0xFFFFFF : ret ? 1 : 0;
        },
        __wbg___wbindgen_debug_string_a57024b9c6e4a48b: function(arg0, arg1) {
            const ret = debugString(arg1);
            const ptr1 = passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            const len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg___wbindgen_is_null_7d13f41e1a2d5140: function(arg0) {
            const ret = arg0 === null;
            return ret;
        },
        __wbg___wbindgen_is_object_a2790eb24c211ea0: function(arg0) {
            const val = arg0;
            const ret = typeof(val) === 'object' && val !== null;
            return ret;
        },
        __wbg___wbindgen_is_string_e6f02f0ea5f20a32: function(arg0) {
            const ret = typeof(arg0) === 'string';
            return ret;
        },
        __wbg___wbindgen_is_undefined_6cff064c44e0d823: function(arg0) {
            const ret = arg0 === undefined;
            return ret;
        },
        __wbg___wbindgen_jsval_eq_0a18949a61670320: function(arg0, arg1) {
            const ret = arg0 === arg1;
            return ret;
        },
        __wbg___wbindgen_number_get_136b9679cab35cfb: function(arg0, arg1) {
            const obj = arg1;
            const ret = typeof(obj) === 'number' ? obj : undefined;
            getDataViewMemory0().setFloat64(arg0 + 8 * 1, isLikeNone(ret) ? 0 : ret, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, !isLikeNone(ret), true);
        },
        __wbg___wbindgen_string_get_d154f1e671052120: function(arg0, arg1) {
            const obj = arg1;
            const ret = typeof(obj) === 'string' ? obj : undefined;
            var ptr1 = isLikeNone(ret) ? 0 : passStringToWasm0(ret, wasm.__wbindgen_malloc, wasm.__wbindgen_realloc);
            var len1 = WASM_VECTOR_LEN;
            getDataViewMemory0().setInt32(arg0 + 4 * 1, len1, true);
            getDataViewMemory0().setInt32(arg0 + 4 * 0, ptr1, true);
        },
        __wbg___wbindgen_throw_bb96b2010945f0bc: function(arg0, arg1) {
            throw new Error(getStringFromWasm0(arg0, arg1));
        },
        __wbg_entries_7774d489e1da5f4f: function(arg0) {
            const ret = Object.entries(arg0);
            return ret;
        },
        __wbg_from_74f3d90e0ff11240: function(arg0) {
            const ret = Array.from(arg0);
            return ret;
        },
        __wbg_get_971a0c45d172643f: function() { return handleError(function (arg0, arg1) {
            const ret = Reflect.get(arg0, arg1);
            return ret;
        }, arguments); },
        __wbg_get_c0c8f8d7da0c03dd: function(arg0, arg1) {
            const ret = arg0[arg1 >>> 0];
            return ret;
        },
        __wbg_get_unchecked_e20b893aeafc3fca: function(arg0, arg1) {
            const ret = arg0[arg1 >>> 0];
            return ret;
        },
        __wbg_isArray_6339f732981044bf: function(arg0) {
            const ret = Array.isArray(arg0);
            return ret;
        },
        __wbg_keys_ec7f8c0c2370d91d: function(arg0) {
            const ret = Object.keys(arg0);
            return ret;
        },
        __wbg_length_ecfa2c63d3d0d82c: function(arg0) {
            const ret = arg0.length;
            return ret;
        },
        __wbg_new_116be93542d39019: function() {
            const ret = new Array();
            return ret;
        },
        __wbg_new_ebe3e0f6837f0879: function() {
            const ret = new Object();
            return ret;
        },
        __wbg_new_from_slice_8aed4f0384605526: function(arg0, arg1) {
            const ret = new Uint32Array(getArrayU32FromWasm0(arg0, arg1));
            return ret;
        },
        __wbg_parse_1cc93481b0865939: function() { return handleError(function (arg0, arg1) {
            const ret = JSON.parse(getStringFromWasm0(arg0, arg1));
            return ret;
        }, arguments); },
        __wbg_push_adb0107829f02d75: function(arg0, arg1) {
            const ret = arg0.push(arg1);
            return ret;
        },
        __wbg_set_8155bb79a948541b: function() { return handleError(function (arg0, arg1, arg2) {
            const ret = Reflect.set(arg0, arg1, arg2);
            return ret;
        }, arguments); },
        __wbg_stringify_f93a4ebae9231922: function() { return handleError(function (arg0) {
            const ret = JSON.stringify(arg0);
            return ret;
        }, arguments); },
        __wbindgen_cast_0000000000000001: function(arg0) {
            // Cast intrinsic for `F64 -> Externref`.
            const ret = arg0;
            return ret;
        },
        __wbindgen_cast_0000000000000002: function(arg0, arg1) {
            // Cast intrinsic for `Ref(String) -> Externref`.
            const ret = getStringFromWasm0(arg0, arg1);
            return ret;
        },
        __wbindgen_cast_0000000000000003: function(arg0) {
            // Cast intrinsic for `U64 -> Externref`.
            const ret = BigInt.asUintN(64, arg0);
            return ret;
        },
        __wbindgen_init_externref_table: function() {
            const table = wasm.__wbindgen_externrefs;
            const offset = table.grow(4);
            table.set(0, undefined);
            table.set(offset + 0, undefined);
            table.set(offset + 1, null);
            table.set(offset + 2, true);
            table.set(offset + 3, false);
        },
    };
    return {
        __proto__: null,
        "./usfm_galley_bg.js": import0,
    };
}

const CitationsFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_citations_free(ptr, 1));
const EditsFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_edits_free(ptr, 1));
const FingerprintFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_fingerprint_free(ptr, 1));
const FormatOptsFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_formatopts_free(ptr, 1));
const GalleyFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_galley_free(ptr, 1));
const SousSettingsFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_soussettings_free(ptr, 1));
const SplicesFinalization = (typeof FinalizationRegistry === 'undefined')
    ? { register: () => {}, unregister: () => {} }
    : new FinalizationRegistry(ptr => wasm.__wbg_splices_free(ptr, 1));

function addToExternrefTable0(obj) {
    const idx = wasm.__externref_table_alloc();
    wasm.__wbindgen_externrefs.set(idx, obj);
    return idx;
}

function _assertClass(instance, klass) {
    if (!(instance instanceof klass)) {
        throw new Error(`expected instance of ${klass.name}`);
    }
}

function debugString(val) {
    // primitive types
    const type = typeof val;
    if (type == 'number' || type == 'boolean' || val == null) {
        return  `${val}`;
    }
    if (type == 'string') {
        return `"${val}"`;
    }
    if (type == 'symbol') {
        const description = val.description;
        if (description == null) {
            return 'Symbol';
        } else {
            return `Symbol(${description})`;
        }
    }
    if (type == 'function') {
        const name = val.name;
        if (typeof name == 'string' && name.length > 0) {
            return `Function(${name})`;
        } else {
            return 'Function';
        }
    }
    // objects
    if (Array.isArray(val)) {
        const length = val.length;
        let debug = '[';
        if (length > 0) {
            debug += debugString(val[0]);
        }
        for(let i = 1; i < length; i++) {
            debug += ', ' + debugString(val[i]);
        }
        debug += ']';
        return debug;
    }
    // Test for built-in
    const builtInMatches = /\[object ([^\]]+)\]/.exec(toString.call(val));
    let className;
    if (builtInMatches && builtInMatches.length > 1) {
        className = builtInMatches[1];
    } else {
        // Failed to match the standard '[object ClassName]'
        return toString.call(val);
    }
    if (className == 'Object') {
        // we're a user defined class or Object
        // JSON.stringify avoids problems with cycles, and is generally much
        // easier than looping through ownProperties of `val`.
        try {
            return 'Object(' + JSON.stringify(val) + ')';
        } catch (_) {
            return 'Object';
        }
    }
    // errors
    if (val instanceof Error) {
        return `${val.name}: ${val.message}\n${val.stack}`;
    }
    // TODO we could test for more things here, like `Set`s and `Map`s.
    return className;
}

function getArrayJsValueFromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    const mem = getDataViewMemory0();
    const result = [];
    for (let i = ptr; i < ptr + 4 * len; i += 4) {
        result.push(wasm.__wbindgen_externrefs.get(mem.getUint32(i, true)));
    }
    wasm.__externref_drop_slice(ptr, len);
    return result;
}

function getArrayU32FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint32ArrayMemory0().subarray(ptr / 4, ptr / 4 + len);
}

function getArrayU8FromWasm0(ptr, len) {
    ptr = ptr >>> 0;
    return getUint8ArrayMemory0().subarray(ptr / 1, ptr / 1 + len);
}

let cachedDataViewMemory0 = null;
function getDataViewMemory0() {
    if (cachedDataViewMemory0 === null || cachedDataViewMemory0.buffer.detached === true || (cachedDataViewMemory0.buffer.detached === undefined && cachedDataViewMemory0.buffer !== wasm.memory.buffer)) {
        cachedDataViewMemory0 = new DataView(wasm.memory.buffer);
    }
    return cachedDataViewMemory0;
}

function getStringFromWasm0(ptr, len) {
    return decodeText(ptr >>> 0, len);
}

let cachedUint32ArrayMemory0 = null;
function getUint32ArrayMemory0() {
    if (cachedUint32ArrayMemory0 === null || cachedUint32ArrayMemory0.byteLength === 0) {
        cachedUint32ArrayMemory0 = new Uint32Array(wasm.memory.buffer);
    }
    return cachedUint32ArrayMemory0;
}

let cachedUint8ArrayMemory0 = null;
function getUint8ArrayMemory0() {
    if (cachedUint8ArrayMemory0 === null || cachedUint8ArrayMemory0.byteLength === 0) {
        cachedUint8ArrayMemory0 = new Uint8Array(wasm.memory.buffer);
    }
    return cachedUint8ArrayMemory0;
}

function handleError(f, args) {
    try {
        return f.apply(this, args);
    } catch (e) {
        const idx = addToExternrefTable0(e);
        wasm.__wbindgen_exn_store(idx);
    }
}

function isLikeNone(x) {
    return x === undefined || x === null;
}

function passArray32ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 4, 4) >>> 0;
    getUint32ArrayMemory0().set(arg, ptr / 4);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passArray8ToWasm0(arg, malloc) {
    const ptr = malloc(arg.length * 1, 1) >>> 0;
    getUint8ArrayMemory0().set(arg, ptr / 1);
    WASM_VECTOR_LEN = arg.length;
    return ptr;
}

function passStringToWasm0(arg, malloc, realloc) {
    if (realloc === undefined) {
        const buf = cachedTextEncoder.encode(arg);
        const ptr = malloc(buf.length, 1) >>> 0;
        getUint8ArrayMemory0().subarray(ptr, ptr + buf.length).set(buf);
        WASM_VECTOR_LEN = buf.length;
        return ptr;
    }

    let len = arg.length;
    let ptr = malloc(len, 1) >>> 0;

    const mem = getUint8ArrayMemory0();

    let offset = 0;

    for (; offset < len; offset++) {
        const code = arg.charCodeAt(offset);
        if (code > 0x7F) break;
        mem[ptr + offset] = code;
    }
    if (offset !== len) {
        if (offset !== 0) {
            arg = arg.slice(offset);
        }
        ptr = realloc(ptr, len, len = offset + arg.length * 3, 1) >>> 0;
        const view = getUint8ArrayMemory0().subarray(ptr + offset, ptr + len);
        const ret = cachedTextEncoder.encodeInto(arg, view);

        offset += ret.written;
        ptr = realloc(ptr, len, offset, 1) >>> 0;
    }

    WASM_VECTOR_LEN = offset;
    return ptr;
}

function takeFromExternrefTable0(idx) {
    const value = wasm.__wbindgen_externrefs.get(idx);
    wasm.__externref_table_dealloc(idx);
    return value;
}

let cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
cachedTextDecoder.decode();
const MAX_SAFARI_DECODE_BYTES = 2146435072;
let numBytesDecoded = 0;
function decodeText(ptr, len) {
    numBytesDecoded += len;
    if (numBytesDecoded >= MAX_SAFARI_DECODE_BYTES) {
        cachedTextDecoder = new TextDecoder('utf-8', { ignoreBOM: true, fatal: true });
        cachedTextDecoder.decode();
        numBytesDecoded = len;
    }
    return cachedTextDecoder.decode(getUint8ArrayMemory0().subarray(ptr, ptr + len));
}

const cachedTextEncoder = new TextEncoder();

if (!('encodeInto' in cachedTextEncoder)) {
    cachedTextEncoder.encodeInto = function (arg, view) {
        const buf = cachedTextEncoder.encode(arg);
        view.set(buf);
        return {
            read: arg.length,
            written: buf.length
        };
    };
}

let WASM_VECTOR_LEN = 0;

let wasmModule, wasmInstance, wasm;
function __wbg_finalize_init(instance, module) {
    wasmInstance = instance;
    wasm = instance.exports;
    wasmModule = module;
    cachedDataViewMemory0 = null;
    cachedUint32ArrayMemory0 = null;
    cachedUint8ArrayMemory0 = null;
    wasm.__wbindgen_start();
    return wasm;
}

async function __wbg_load(module, imports) {
    if (typeof Response === 'function' && module instanceof Response) {
        if (!module.ok) {
            throw new Error(`failed to fetch Wasm: ${module.status} ${module.statusText} fetching '${module.url}'`);
        }

        if (typeof WebAssembly.instantiateStreaming === 'function') {
            try {
                return await WebAssembly.instantiateStreaming(module, imports);
            } catch (e) {
                const validResponse = expectedResponseType(module.type);

                if (validResponse && module.headers.get('Content-Type') !== 'application/wasm') {
                    console.warn("`WebAssembly.instantiateStreaming` failed because your server does not serve Wasm with `application/wasm` MIME type. Falling back to `WebAssembly.instantiate` which is slower. Original error:\n", e);

                } else { throw e; }
            }
        }

        const bytes = await module.arrayBuffer();
        return await WebAssembly.instantiate(bytes, imports);
    } else {
        const instance = await WebAssembly.instantiate(module, imports);

        if (instance instanceof WebAssembly.Instance) {
            return { instance, module };
        } else {
            return instance;
        }
    }

    function expectedResponseType(type) {
        switch (type) {
            case 'basic': case 'cors': case 'default': return true;
        }
        return false;
    }
}

function initSync(module) {
    if (wasm !== undefined) return wasm;


    if (module !== undefined) {
        if (Object.getPrototypeOf(module) === Object.prototype) {
            ({module} = module)
        } else {
            console.warn('using deprecated parameters for `initSync()`; pass a single object instead')
        }
    }

    const imports = __wbg_get_imports();
    if (!(module instanceof WebAssembly.Module)) {
        module = new WebAssembly.Module(module);
    }
    const instance = new WebAssembly.Instance(module, imports);
    return __wbg_finalize_init(instance, module);
}

async function __wbg_init(module_or_path) {
    if (wasm !== undefined) return wasm;


    if (module_or_path !== undefined) {
        if (Object.getPrototypeOf(module_or_path) === Object.prototype) {
            ({module_or_path} = module_or_path)
        } else {
            console.warn('using deprecated parameters for the initialization function; pass a single object instead')
        }
    }

    if (module_or_path === undefined) {
        module_or_path = new URL('usfm_galley_bg.wasm', import.meta.url);
    }
    const imports = __wbg_get_imports();

    if (typeof module_or_path === 'string' || (typeof Request === 'function' && module_or_path instanceof Request) || (typeof URL === 'function' && module_or_path instanceof URL)) {
        module_or_path = fetch(module_or_path);
    }

    const { instance, module } = await __wbg_load(await module_or_path, imports);

    return __wbg_finalize_init(instance, module);
}

export { initSync, __wbg_init as default };
