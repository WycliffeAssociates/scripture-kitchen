/**
 * The Sous reader against the resident publisher, across the wall.
 *
 *   cd galley
 *   wasm-pack build --target nodejs --release --out-dir pkg-node -- --features wasm
 *   node tests/sous_conformance.mjs pkg-node [corpus-dir]
 *
 * Node 24 strips types, so this imports the reader as shipped — no build step.
 * It reads `galley/sous-reader.ts`, the copy the package exports, which
 * codegen writes from the same schema as `sous-chef/reader.ts`.
 *
 * The Rust half lives in `galley/tests/sous_goldens.rs` (native) and
 * `galley/tests/wasm_wall.rs` (in-module). What is left, and what this
 * asserts, is that the buffer reaching JAVASCRIPT is the same buffer, and that
 * the TypeScript reader agrees about what it says.
 *
 * With a corpus directory it also runs the keystroke lifecycle on that corpus
 * and prints the four steps a host actually pays for. Timing is a report, not
 * an assertion.
 */
import { readFileSync, readdirSync, existsSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const pkg = resolve(process.argv[2] ?? "pkg-node");
const corpusDir = process.argv[3];
const here = import.meta.dirname;

// wasm-pack's nodejs target writes CommonJS; imported from ESM, the real
// `module.exports` is the `default` key.
const doors = (await import(join(pkg, "usfm_galley.js"))).default;
const { Galley } = doors;
// The package's own copy of the reader — `usfm-galley/sous-reader`, which
// codegen writes beside `sous-chef/reader.ts` from the one schema.
const { FindingsSnapshot } = await import(resolve(here, "../sous-reader.ts"));
// The census reader, likewise generated and likewise shipped —
// `usfm-galley/toc-reader`.
const { Census, FORMAT_VERSION, HEADER_VERSION_OFFSET } = await import(
  resolve(here, "../toc-reader.ts")
);
// And find's, likewise generated — `usfm-galley/find-reader`.
const { Hits, HitRow } = await import(resolve(here, "../find-reader.ts"));
// And the mask map's — `usfm-galley/mask-reader`.
const { MaskMap, HEADER_VERSION_OFFSET: MASK_VERSION_AT, FORMAT_VERSION: MASK_VERSION } =
  await import(resolve(here, "../mask-reader.ts"));

const fixture = (name) => readFileSync(resolve(here, "fixtures/sous", name), "utf8");
const golden = (name) => new Uint8Array(readFileSync(resolve(here, "goldens/sous", name)));

let failures = 0;
const check = (ok, what) => {
  if (!ok) {
    console.error(`  FAIL  ${what}`);
    failures++;
  }
};
const eq = (a, b, what) => check(a === b, `${what}: ${a} !== ${b}`);
const sameBytes = (a, b) => a.length === b.length && a.every((byte, at) => byte === b[at]);

// --- every door is on the module ------------------------------------------

// The list, not a subset: onion-wasm's shims arrive because galley's cdylib
// links the object they sit in, and a dropped door is otherwise silent.
const EXPORTS = [
  "Citations",
  "Edits",
  "Fingerprint",
  "FormatOpts",
  "Galley",
  "SousSettings",
  "Splices",
  "attrResolve",
  "attrs",
  "book",
  "customMarkers",
  "customMarkersFromMarkersExt",
  "diff",
  "format",
  "formatEdits",
  "formatEditsIn",
  "formatReference",
  "locate",
  "mask",
  "merge",
  "mergeSplices",
  "parse",
  "parseReference",
  "parseSrs",
  "resolve",
  "setCustomMarkers",
  "showReference",
  "toByte",
  "toUtf16",
  "xxh3",
  "xxh3Text",
];
const exported = Object.keys(doors).sort();
console.log(`exports (${exported.length}): ${exported.join(" ")}`);
eq(exported.join(" "), EXPORTS.join(" "), "the module exports exactly the door list");

// One onion door, answered through this module.
eq(doors.toUtf16("\\v 1 a\u{1F600}b", 10), 8, "toUtf16 counts the surrogate pair");

// --- user `\z` markers, through the superset module -----------------------
//
// The reason the export list above is pinned: a door reachable only from
// `onion-wasm` is unreachable from the build a host vendors. Both halves are
// exercised HERE, through galley's own module, not only in onion's
// conformance.
{
  const read = doors.customMarkersFromMarkersExt(
    "\\marker zmyf\n\\category footnote\n\\description A note.\n" +
      "\\marker bad\n\\category char\n",
  );
  eq(read.markers.length, 1, "one marker kept");
  eq(read.markers[0].name, "zmyf", "…named as the file spells it");
  eq(read.markers[0].category, "footnote", "…with the spec's own category word");
  eq(read.relaxZPrefix, false, "a file is strict");
  eq(read.malformed.length, 1, "and one entry refused");
  eq(read.malformed[0].line, 4, "a file report carries its line");
  eq(read.malformed[0].reason, "name does not start with z", "…and why");

  // Read through a second galley door, so the effect is a reading a host
  // would actually render. Unregistered, `\zmyf` is row 0: the walker's
  // pop-all recovery means no note subtree forms and the note's prose rides
  // into verse text. Registered, the subtree drops the way `\f`'s does.
  const book = "\\id GEN\n\\c 1\n\\p \\v 1 Jesus wept\\zmyf + \\ft why\\zmyf*.\n";
  const reading = () => doors.mask(book, "verseText").text.trim();
  check(reading().includes("why"), "reading a file installs nothing");

  eq(doors.setCustomMarkers(read), undefined, "installing answers nothing");
  eq(reading(), "Jesus wept.", "…and the same bytes now read as a footnote");

  // A bad ENTRY is a report on the object, not a failure; a wrong shape throws.
  const { malformed } = doors.customMarkers([
    { name: "znope", category: "bogus" },
    { name: "nope", category: "char" },
  ]);
  eq(malformed.length, 2, "both entries refused");
  eq(malformed[0].reason, "unknown category word", "the category is judged at the door");
  eq(malformed[1].reason, "name does not start with z", "the name is judged by the registry");
  check(malformed[0].line === undefined, "a list report carries no line, rather than a zero");
  const throws = (call) => {
    try {
      call();
    } catch (error) {
      return String(error.message ?? error);
    }
    return "";
  };
  check(throws(() => doors.customMarkers("[]")).length > 0, "a list that is not an array throws");
  check(
    throws(() => doors.setCustomMarkers({ markers: [{ name: "nope", category: "char" }], relaxZPrefix: false }))
      .includes("setCustomMarkers"),
    "an entry the registry refuses is never installed",
  );

  // A legacy name needs the named option, and never lands on a spec marker.
  const legacy = [{ name: "s5", category: "standalone" }, { name: "s1", category: "standalone" }];
  eq(doors.customMarkers(legacy).malformed[0].reason, "name does not start with z", "strict by default");
  const relaxed = doors.customMarkers(legacy, { relaxZPrefix: true });
  eq(relaxed.malformed.length, 1, "only the spec name is refused");
  eq(relaxed.malformed[0].name, "s1", "…and it is s1");
  eq(relaxed.relaxZPrefix, true, "the option rides on the object");
  check(throws(() => doors.customMarkers([], { relaxZPrefix: "yes" })).length > 0, "a non-boolean relaxZPrefix throws");

  // Clear, so nothing below this block sees a registry it did not install.
  doors.setCustomMarkers(doors.customMarkers([]));
  check(reading().includes("why"), "cleared");
}

// --- custom markers per book: each text lexes by its own project's list ----
//
// One Galley holds a main text and a reference text whose projects declare
// `\zfoo` differently. Neither registration reaches the other book, the
// installed list reaches only a book registered without a list, and an equal
// list built apart is the same list.
{
  const { customMarkers, setCustomMarkers } = doors;
  const body = (code) =>
    `\\id ${code}\n\\c 1\n\\p\n\\v 1 Jesus wept\\zfoo + \\ft why\\zfoo*.\n` +
    "\\c 2\n\\p\n\\v 1 Again.\n\\c 3\n\\p\n\\v 1 Third.\n";
  const footnote = customMarkers([{ name: "zfoo", category: "footnote" }]);
  const charSpan = customMarkers([{ name: "zfoo", category: "char" }]);
  eq(footnote.malformed.length, 0, "a clean list reports nothing");
  const g = new Galley();
  g.update("books/MRK.usfm", body("MRK"), { customMarkers: footnote });
  g.updateReference("ref/MRK.usfm", body("MRK"), { keepText: true, customMarkers: charSpan });
  check(!g.verseText("books/MRK.usfm").includes("why"), "the main text reads \\zfoo as a footnote");
  check(g.verseText("ref/MRK.usfm").includes("why"), "the reference reads the same bytes as a char span");

  const mainDish = g.parse("books/MRK.usfm");
  check(!sameBytes(mainDish, g.parse("ref/MRK.usfm")), "the same bytes parse differently");
  let misses = g.misses();
  g.updateReference("ref/MRK.usfm", body("MRK").replace("Again", "Once more"), {
    keepText: true,
    customMarkers: charSpan,
  });
  check(g.misses() > misses, "the edited reference re-derived");
  misses = g.misses();
  check(sameBytes(g.parse("books/MRK.usfm"), mainDish), "the main text is unchanged");
  eq(g.misses(), misses, "…and served warm: registering the reference re-derived nothing of it");

  g.update("books/MRK.usfm", body("MRK"), { customMarkers: charSpan });
  check(g.verseText("books/MRK.usfm").includes("why"), "re-registering under another list re-derives the book");
  g.update("books/MRK.usfm", body("MRK"), { customMarkers: footnote });
  check(sameBytes(g.parse("books/MRK.usfm"), mainDish), "back under its own list");

  misses = g.misses();
  const byHand = { markers: [{ category: "footnote", name: "zfoo" }], relaxZPrefix: false, malformed: [] };
  g.update("books/MRK.usfm", body("MRK"), { customMarkers: byHand });
  check(sameBytes(g.parse("books/MRK.usfm"), mainDish), "an equal list, built by hand, reads the same");
  eq(g.misses(), misses, "…and shares its warm chunks");

  g.update("books/JHN.usfm", body("JHN"));
  check(g.verseText("books/JHN.usfm").includes("why"), "no customMarkers: the installed list, empty");
  setCustomMarkers(footnote);
  try {
    check(!g.verseText("books/JHN.usfm").includes("why"), "the book without a list follows setCustomMarkers");
    check(g.verseText("ref/MRK.usfm").includes("why"), "a book with its own list does not");
    check(sameBytes(g.parse("books/MRK.usfm"), mainDish), "…nor does the main text");
  } finally {
    setCustomMarkers(customMarkers([]));
  }
  check(g.verseText("books/JHN.usfm").includes("why"), "cleared, and followed again");
  check(sameBytes(g.parse("books/MRK.usfm"), mainDish), "the main text kept its list throughout");
  check(g.publish().length > 0, "the corpus still publishes");

  // The text doors take the same option, over a reference text nobody registered.
  const theirs = customMarkers([{ name: "zfoo", category: "footnote" }]);
  const loose = body("LUK");
  const opts = { customMarkers: theirs };
  check(g.verseTextOf(loose).includes("why"), "verseTextOf without a list: the installed one");
  check(!g.verseTextOf(loose, opts).includes("why"), "verseTextOf by the list");
  check(!g.structureTextOf(loose, opts).includes("why"), "structureTextOf by the list");
  check(!sameBytes(g.parseText(loose, opts), g.parseText(loose)), "parseText by the list");
  check(
    !sameBytes(g.maskOf(loose, { recipe: "text", customMarkers: theirs }), g.maskOf(loose, { recipe: "text" })),
    "maskOf by the list",
  );
  const verse = { kind: "verses", from: { chapter: 1, verse: 1 }, to: { chapter: 1, verse: 1 } };
  check(g.resolveOf(loose, verse, { utf16: true, ...opts }).found, "resolveOf takes the list");
  let refused = "";
  try {
    g.parse("books/MRK.usfm", opts);
  } catch (error) {
    refused = String(error.message ?? error);
  }
  check(refused.includes('unknown option "customMarkers"'), `a registered book's door refuses a list: ${refused}`);
  g.free();
}

// --- the engine's hash, for a host's own bytes -----------------------------

{
  const text = "\\id GEN\n\\c 1\n\\p\n\\v 1 In the beginning\n";
  const hash = doors.xxh3Text(text);
  eq(typeof hash, "bigint", "a u64 crosses as a bigint");
  eq(doors.xxh3(new TextEncoder().encode(text)), hash, "text and bytes agree");
  const dish = doors.parse(text);
  const stamped = new DataView(dish.buffer, dish.byteOffset).getBigUint64(24, true);
  eq(hash, stamped, "the same value the dish header stamps");
  eq(doors.xxh3(new Uint8Array()), 0x2d06800538d394c2n, "XXH3-64 seed 0, pinned");
}

// --- the three publications cross unchanged -------------------------------

const galley = new Galley();
eq(galley.update("books/GEN.usfm", fixture("GEN.usfm")), "GEN", "update returns the book code");
galley.update("books/RUT.usfm", fixture("RUT.usfm"));
galley.update("books/JON.usfm", fixture("JON.usfm"));
galley.updateReference("ref/RUT.usfm", fixture("ref/RUT.usfm"));
galley.updateReference("ref/JON.usfm", fixture("ref/JON.usfm"));

const coldBytes = galley.publish();
check(sameBytes(coldBytes, golden("cold.bin")), "the cold publication equals cold.bin");

galley.update("books/GEN.usfm", fixture("GEN-edited.usfm"));
const editBytes = galley.publish();
check(sameBytes(editBytes, golden("edit.bin")), "the edit publication equals edit.bin");

const settings = galley.config();
check(settings.casing, "casing ships on");
settings.casing = false;
settings.sentence_start_upper_bp = 9990;
settings.z_short = 2.0;
check(!settings.source_copy, "the source-copy lane ships off");
settings.source_copy = true;
galley.setConfig(settings);
// A reference registered before the lane was on kept no word lane; the host
// re-sends its text, and the publication says how many needed it.
galley.publish();
eq(galley.lastWordlessReferences(), 2, "both references need re-sending");
galley.updateReference("ref/RUT.usfm", fixture("ref/RUT.usfm"));
galley.updateReference("ref/JON.usfm", fixture("ref/JON.usfm"));
const knobsBytes = galley.publish();
check(sameBytes(knobsBytes, golden("knobs.bin")), "the settings publication equals knobs.bin");

// Names answer on request: a reference keeps the lane only once asked and
// sent again, and keeping it moves no published byte.
eq(galley.names().namelessReferences.join(" "), "ref/RUT.usfm ref/JON.usfm", "no reference kept names yet, in target order");
galley.keepReferenceNames(true);
galley.updateReference("ref/RUT.usfm", fixture("ref/RUT.usfm"));
galley.updateReference("ref/JON.usfm", fixture("ref/JON.usfm"));
const named = galley.names();
eq(named.namelessReferences.length, 0, "both references now keep names");
check(named.groups.every((group) => group.variants.every((v) => ["confirmed", "dropped", "unconfirmed"].includes(v.verdict))), "verdicts are the three names");
check(sameBytes(galley.publish(), golden("knobs.bin")), "the name lane moves no published byte");

// --- and the reader agrees about what they say ----------------------------

const cold = FindingsSnapshot.open(coldBytes);
const edit = FindingsSnapshot.open(editBytes);
const knobsSnap = FindingsSnapshot.open(knobsBytes);

const kinds = (snapshot) => {
  const seen = new Set();
  for (let index = 0; index < snapshot.length; index++) {
    const book = snapshot.book(index);
    for (let row = 0; row < book.count; row++) seen.add(book.at(row).kind);
  }
  return seen;
};
const coldKinds = kinds(cold);
for (const kind of ["Hygiene", "Convention", "LengthProportionality", "Presence"]) {
  check(coldKinds.has(kind), `cold.bin holds a ${kind} row`);
}

const rowsOf = (snapshot, id) => JSON.stringify(snapshot.findingsFor(id));
check(
  rowsOf(cold, "books/GEN.usfm") !== rowsOf(edit, "books/GEN.usfm"),
  "one changed word moves GEN's rows",
);
for (const id of ["books/RUT.usfm", "books/JON.usfm"]) {
  eq(rowsOf(cold, id), rowsOf(edit, id), `${id} is untouched by an edit to GEN`);
}

check(kinds(knobsSnap).has("SourceCopy"), "the settings publication holds a SourceCopy row");
check(!coldKinds.has("SourceCopy"), "and the default publication holds none");

const casingRows = (snapshot) =>
  snapshot.patterns().filter((pattern) => pattern.channel === "Casing").length;
eq(casingRows(cold), 1, "cold.bin holds the fixture's casing pattern");
eq(casingRows(knobsSnap), 0, "the settings publication publishes none");
// The terminal section rides every publication, whatever the knobs say.
check(cold.terminals().length > 0 && knobsSnap.terminals().length === cold.terminals().length, "the terminal counts ride both publications");
check(cold.terminals().every((entry) => cold.terminal(entry.glyph, entry) === entry), "terminal() finds every entry");

// --- the typed settings are the wasm class's, field for field --------------

{
  const { SOUS_SETTINGS, SETTING_KEYS, checkOf, fromSettings, toSettings } = await import(resolve(here, "../sous-settings.ts"));
  const { SOUS_CODES } = await import(resolve(here, "../sous-reader.ts"));
  for (const code of SOUS_CODES) check(checkOf(code) === null || SETTING_KEYS.some((key) => SOUS_SETTINGS[key].check === checkOf(code)), `${code}'s check has settings`);
  eq(checkOf("hygiene.C0Control"), null, "hygiene has no check");
  eq(SOUS_SETTINGS.doubled_bare.check, "Doubled", "a setting names its check");
  const accessors = Object.getOwnPropertyNames(doors.SousSettings.prototype).filter(
    (name) => typeof Object.getOwnPropertyDescriptor(doors.SousSettings.prototype, name).get === "function",
  );
  eq([...accessors].sort().join(" "), [...SETTING_KEYS].sort().join(" "), "sous-settings.ts names every SousSettings field");
  const fresh = new Galley();
  const values = fromSettings(fresh);
  for (const key of SETTING_KEYS) eq(values[key], SOUS_SETTINGS[key].default, `${key}'s default`);
  toSettings(fresh, { ...values, doubled_separated: !values.doubled_separated, support_floor: 7 });
  const back = fromSettings(fresh);
  eq(back.doubled_separated, !values.doubled_separated, "toSettings writes a switch");
  eq(back.support_floor, 7, "and a count");
  eq(back.z_long, values.z_long, "and leaves the rest as they were");
  fresh.free();
}

// --- every finding has a message the catalog can render --------------------

/** A literal has a needle; a regex compiles with its own flags. */
const wellFormed = (query) => {
  if (query.kind === "literal") return query.needle !== "";
  if (query.kind !== "regex" || query.flags !== "u") return false;
  try {
    new RegExp(query.source, query.flags);
    return true;
  } catch {
    return false;
  }
};

/** Verse text with markers and notes removed, and each character's offset in
 * the USFM, so a regex match maps back onto a finding's span. */
const verseText = (usfm) => {
  let text = "";
  const at = [];
  const keep = (from, to) => {
    for (let index = from; index < to; index++) {
      text += usfm[index];
      at.push(index);
    }
  };
  let last = 0;
  for (const match of usfm.matchAll(/\\(?:f|x) .*?\\(?:f|x)\*|\\(?:c|v) \d+ ?|\\\+?[a-z]+\d*\*? ?|\n/gs)) {
    keep(last, match.index);
    if (!/^\\(?:c|v|f|x)/.test(match[0])) {
      text += " ";
      at.push(match.index);
    }
    last = match.index + match[0].length;
  }
  keep(last, usfm.length);
  return { text, at };
};

{
  const { describe } = await import(resolve(here, "../sous-messages.ts"));
  const catalog = JSON.parse(readFileSync(resolve(here, "../sous-messages.en.json"), "utf8"));
  const texts = (edited) => (id) => fixture(edited && id === "books/GEN.usfm" ? "GEN-edited.usfm" : id.replace("books/", ""));
  const ids = new Set();
  for (const [snapshot, text] of [[cold, texts(false)], [edit, texts(true)], [knobsSnap, texts(false)]]) {
    for (let index = 0; index < snapshot.length; index++) {
      const book = snapshot.book(index);
      const source = text(book.id);
      for (let row = 0; row < book.count; row++) {
        const finding = book.at(row);
        const pattern = finding.kind === "Convention" ? snapshot.pattern(finding.convention.pattern) : undefined;
        const siteText = source.slice(finding.from, finding.to);
        const { id, params, queries } = describe(finding, pattern, { siteText, bookCount: snapshot.length });
        ids.add(id);
        check(typeof catalog[id]?.headline === "string" && typeof catalog[id]?.details === "string", `${id} has a headline and details`);
        check(queries.every((q) => ["this", "alternative", "others"].includes(q.purpose) && wellFormed(q)), `${id}'s queries are well formed`);
        check(Object.values(params).every((v) => ["string", "number", "boolean"].includes(typeof v)), `${id}'s params are plain`);
      }
    }
  }
  console.log(`messages (${ids.size} ids): ${[...ids].sort().join(" ")}`);
}

// --- the find buffer, header first ----------------------------------------

// `FIND` little-endian, then the layout version; a stale reader has to fail
// on these two words rather than on a field it misread.
const FIND_MAGIC = 0x444e4946;
const FIND_VERSION = 1;

/** The buffer's head: the two header words, the hits, and the id table. */
const decodeFind = (bytes) => {
  const words = new Uint32Array(bytes.buffer, bytes.byteOffset, bytes.byteLength >> 2);
  eq(words[0], FIND_MAGIC, "the find buffer leads with FIND");
  eq(words[1], FIND_VERSION, "the find buffer names its version");
  const hits = words[2];
  const books = words[3];
  let at = 4;
  const spans = [];
  for (let hit = 0; hit < hits; hit++) {
    spans.push({ book: words[at], from: words[at + 1], to: words[at + 2] });
    at += 4 + 2 * words[at + 3];
  }
  const idLens = Array.from(words.subarray(at, at + books));
  let cursor = (at + books + hits) * 4;
  const decoder = new TextDecoder();
  const ids = idLens.map((len) => {
    const id = decoder.decode(bytes.subarray(cursor, cursor + len));
    cursor += len;
    return id;
  });
  return { hits, ids, spans };
};

const targets = decodeFind(galley.findAll("the", { caseSensitive: true }));
check(targets.hits > 0, "findAll hits the fixtures' verse text");
eq(targets.ids.join(" "), "books/GEN.usfm books/RUT.usfm books/JON.usfm", "the id table");
check(
  targets.spans.every((span) => span.book < targets.ids.length && span.from < span.to),
  "every hit names a listed book and a forward span",
);

// A lengths-only reference cannot be searched, and says which argument fixes it.
let unsearchable = "";
try {
  galley.find("ref/JON.usfm", "the", { caseSensitive: true });
} catch (error) {
  unsearchable = String(error.message ?? error);
}
check(unsearchable.includes("keepText"), `a lengths-only reference: ${unsearchable}`);

// Re-sent with the text, it joins the "references" and "all" scopes.
galley.updateReference("ref/JON.usfm", fixture("ref/JON.usfm"), { keepText: true });
eq(decodeFind(galley.find("ref/JON.usfm", "the", { caseSensitive: true })).ids.length, 1, "one book");
const references = decodeFind(galley.findAll("the", { caseSensitive: true, scope: "references" }));
eq(references.ids.join(" "), "ref/JON.usfm", "only the reference that kept its text");
const all = decodeFind(galley.findAll("the", { caseSensitive: true, scope: "all" }));
eq(all.ids.length, 4, "three targets and the one kept reference");
eq(all.hits, targets.hits + references.hits, "the scopes partition the hits");

let badScope = "";
try {
  galley.findAll("the", { caseSensitive: true, scope: "elsewhere" });
} catch (error) {
  badScope = String(error.message ?? error);
}
check(badScope.includes("unknown find scope"), `an unknown scope errors: ${badScope}`);

// A wrong-typed option errors by NAME, not by silently coercing.
let badType = "";
try {
  galley.findAll("the", { caseSensitive: "yes" });
} catch (error) {
  badType = String(error.message ?? error);
}
check(badType.includes("caseSensitive"), `a wrong-typed option names itself: ${badType}`);

// `scope` names more than one book, so `find` refuses it rather than reading
// and discarding it.
let scopeOnFind = "";
try {
  galley.find("ref/JON.usfm", "the", { scope: "all" });
} catch (error) {
  scopeOnFind = String(error.message ?? error);
}
check(scopeOnFind.includes("scope"), `scope on find is refused: ${scopeOnFind}`);

// The SHIPPED reader over the same bytes. `decodeFind` above is hand-written
// against the documented layout, which makes it the independent oracle for the
// generated one: if the reader and the writer agreed with each other but not
// with the format, this is what notices.
const findBuffer = galley.findAll("the", { caseSensitive: true, scope: "all" });
const shipped = Hits.open(findBuffer);
const byHand = decodeFind(findBuffer);
eq(shipped.hitCount, byHand.hits, "the reader counts the hits the decoder does");
eq(shipped.bookCount, byHand.ids.length, "and the books");
eq(shipped.ids().join(" "), byHand.ids.join(" "), "and names them in the same order");
for (let n = 0; n < shipped.hitCount; n++) {
  const hit = shipped.hit(n);
  const span = byHand.spans[n];
  check(
    hit.bookIndex === span.book && hit.projectedFrom === span.from && hit.projectedTo === span.to,
    `hit ${n} reads the same through both`,
  );
  check(hit.pieces().length === hit.pieceCount, `hit ${n}'s pieces match its count`);
  check(typeof shipped.preview(n) === "string", `hit ${n} has a preview`);
}

// A tailed cursor has no arithmetic to fall back on: a row past the end would
// read offset 0 silently, so it throws. `HitRow` is exported, so this is not
// covered by `Hits.hit`'s own range check.
let pastTheEnd = "";
try {
  new HitRow(new DataView(new ArrayBuffer(0))).seek(0);
} catch (error) {
  pastTheEnd = String(error.message ?? error);
}
check(pastTheEnd.includes("row 0 of 0"), `seeking past the end throws: ${pastTheEnd}`);

// The same promise the census reader keeps: a buffer this reader does not know
// fails at `open`, naming both versions.
const shiftedFind = new Uint8Array(findBuffer);
new DataView(shiftedFind.buffer).setUint32(4, FIND_VERSION + 1, true);
let staleFind = "";
try {
  Hits.open(shiftedFind);
} catch (error) {
  staleFind = String(error.message ?? error);
}
check(
  staleFind.includes(`v${FIND_VERSION + 1}`) && staleFind.includes("update usfm-galley"),
  `a newer find buffer is refused, not misread: ${staleFind}`,
);

// --- the mask map: where the projection came from -------------------------

// The text behind each id at this point in the script — GEN was re-sent with
// the edit, and ref/JON.usfm was re-sent with its text.
const TEXT_OF = {
  "books/GEN.usfm": "GEN-edited.usfm",
  "books/RUT.usfm": "RUT.usfm",
  "books/JON.usfm": "JON.usfm",
  "ref/JON.usfm": "ref/JON.usfm",
};

/** Laws 1, 2, 3 and 5, by hand, over one opened map. */
const maskLaws = (map, what) => {
  let at = 0;
  let previous = -1;
  let ok = true;
  for (let n = 0; n < map.rangeCount; n++) {
    const r = map.range(n);
    if (!(r.sourceFrom < r.sourceTo)) ok = false;
    if (!(previous < r.sourceFrom)) ok = false;
    if (map.starts[n] !== at) ok = false;
    if (r.sourceTo > map.sourceLen) ok = false;
    previous = r.sourceTo;
    at += r.sourceTo - r.sourceFrom;
  }
  check(ok, `${what}: the ranges are sorted, disjoint, non-empty and prefix-summed`);
  eq(at, map.projectedLen, `${what}: the prefix sum is the projection`);
};

/** The ranges joined out of `source`, which law 4 says IS the projection. */
const joinMask = (map, source) => {
  let out = "";
  for (let n = 0; n < map.rangeCount; n++) {
    const r = map.range(n);
    out += source.slice(r.sourceFrom, r.sourceTo);
  }
  return out;
};

const genText = fixture(TEXT_OF["books/GEN.usfm"]);
const genVerseText = galley.verseText("books/GEN.usfm");

const byteMap = MaskMap.open(galley.mask("books/GEN.usfm"));
maskLaws(byteMap, "mask(id)");
check(!byteMap.utf16, "mask(id) answers in bytes unless asked otherwise");
eq(byteMap.recipe, "verseText", "and in the default recipe");
check(byteMap.rangeCount > 1, `the projection is made of ${byteMap.rangeCount} spans`);

// The UTF-16 buffer is the one a JavaScript host can slice with, because a JS
// string is counted in exactly those units.
const wideMap = MaskMap.open(galley.mask("books/GEN.usfm", { utf16: true }));
maskLaws(wideMap, "mask(id, { utf16: true })");
check(wideMap.utf16, "the UTF-16 buffer says so in its flags");
eq(wideMap.rangeCount, byteMap.rangeCount, "one map, two units");
eq(wideMap.sourceLen, genText.length, "sourceLen is the text the map was cut from");
eq(wideMap.projectedLen, genVerseText.length, "projectedLen is the reading's length");
eq(joinMask(wideMap, genText), genVerseText, "the joined slices ARE verseText(id)");

// A structure map is a different map of the same text, and says which it is.
const structureMap = MaskMap.open(
  galley.mask("books/GEN.usfm", { recipe: "structure", utf16: true }),
);
maskLaws(structureMap, 'mask(id, { recipe: "structure" })');
eq(structureMap.recipe, "structure", "the buffer names its recipe");
eq(
  joinMask(structureMap, genText),
  galley.structureTextOf(genText),
  "and joins to the structure text",
);

// The loose door over the same bytes writes the same buffer.
const looseBytes = galley.maskOf(genText);
check(
  sameBytes(looseBytes, galley.mask("books/GEN.usfm")),
  "maskOf(text) equals mask(id) byte for byte",
);
check(
  sameBytes(
    galley.maskOf(genText, { utf16: true }),
    galley.mask("books/GEN.usfm", { utf16: true }),
  ),
  "and in UTF-16",
);
maskLaws(MaskMap.open(looseBytes), "maskOf(text)");

// THE cross-check: the map answers what a find hit already carries. Both are
// UTF-16, both name source spans, and they are computed by different code.
const maps = new Map();
let compared = 0;
for (let n = 0; n < shipped.hitCount; n++) {
  const hit = shipped.hit(n);
  const id = shipped.id(hit.bookIndex);
  if (!maps.has(id)) maps.set(id, MaskMap.open(galley.mask(id, { utf16: true })));
  const map = maps.get(id);
  const mine = map.pieces(hit.projectedFrom, hit.projectedTo);
  const theirs = hit.pieces();
  let same = mine.length === theirs.length;
  for (let p = 0; same && p < mine.length; p++) {
    const piece = theirs.seek(p);
    same = mine[p][0] === piece.sourceFrom && mine[p][1] === piece.sourceTo;
  }
  check(same, `hit ${n} in ${id}: the map's pieces are the hit's`);
  compared++;
}
check(compared > 0, `${compared} hits cross-checked against their book's map`);

// And every id the map was built for joins back to its own verse text.
for (const [id, map] of maps) {
  eq(joinMask(map, fixture(TEXT_OF[id])), galley.verseText(id), `${id}: the map rebuilds it`);
}

// A lengths-only reference has no projection to map, and says which argument
// fixes it — the same sentence find uses.
let unmappable = "";
try {
  galley.mask("ref/RUT.usfm");
} catch (error) {
  unmappable = String(error.message ?? error);
}
check(unmappable.includes("keepText"), `a lengths-only reference: ${unmappable}`);

let unknownMaskBook = "";
try {
  galley.mask("books/NOPE.usfm");
} catch (error) {
  unknownMaskBook = String(error.message ?? error);
}
check(unknownMaskBook.includes("no book is registered"), `an unknown id: ${unknownMaskBook}`);

let badRecipe = "";
try {
  galley.mask("books/GEN.usfm", { recipe: "prose" });
} catch (error) {
  badRecipe = String(error.message ?? error);
}
check(
  badRecipe.includes("prose") && badRecipe.includes("verseText") && badRecipe.includes("structure"),
  `an unknown recipe names the two that exist: ${badRecipe}`,
);

let badMaskType = "";
try {
  galley.mask("books/GEN.usfm", { utf16: "yes" });
} catch (error) {
  badMaskType = String(error.message ?? error);
}
check(badMaskType.includes("utf16"), `a wrong-typed option names itself: ${badMaskType}`);

// The same promise every generated reader keeps.
const shiftedMask = new Uint8Array(galley.mask("books/GEN.usfm"));
new DataView(shiftedMask.buffer).setUint32(MASK_VERSION_AT, MASK_VERSION + 1, true);
let staleMask = "";
try {
  MaskMap.open(shiftedMask);
} catch (error) {
  staleMask = String(error.message ?? error);
}
check(
  staleMask.includes(`v${MASK_VERSION + 1}`) && staleMask.includes("update usfm-galley"),
  `a newer mask buffer is refused, not misread: ${staleMask}`,
);

// --- the census: what the project holds, read through its own reader -------

// The oracle is the fixture TEXT, counted in JavaScript: if the buffer and the
// reader agreed with each other but not with the file, this is what notices.
const marks = (text, pattern) => (text.match(pattern) ?? []).length;
// The text each id currently holds — GEN was re-sent with the edit above.
const REGISTERED = {
  "books/GEN.usfm": "GEN-edited.usfm",
  "books/RUT.usfm": "RUT.usfm",
  "books/JON.usfm": "JON.usfm",
};

const targetCensus = Census.open(galley.tocAll());
eq(targetCensus.bookCount, 3, "every target is in the census");
check(!targetCensus.utf16, "offsets are bytes unless asked otherwise");
for (const book of targetCensus) {
  const text = fixture(REGISTERED[book.id]);
  eq(book.chapters, marks(text, /^\\c /gm), `${book.id}: \\c markers`);
  eq(book.verseCount, marks(text, /\\v /g), `${book.id}: \\v markers`);
  eq(book.chapterCount, book.chapters + 1, `${book.id}: the front-matter row`);
  // The rows a sidebar actually draws, off the cursor rather than a count.
  const rows = book.chapterRows;
  eq(rows.length, book.chapterCount, `${book.id}: the cursor sees every row`);
  eq(rows.seek(0).number, 0, `${book.id}: row 0 is the front matter`);
  let anchors = 0;
  for (let row = 0; row < rows.length; row++) anchors += rows.seek(row).anchors;
  eq(anchors, book.verseCount, `${book.id}: the rows account for every anchor`);
}

// One book by id says exactly what the project-wide call said about it.
const alone = Census.open(galley.toc("books/GEN.usfm"));
eq(alone.bookCount, 1, "one book, asked for by id");
eq(alone.book(0).code, targetCensus.find("books/GEN.usfm").code, "the same book");
eq(
  alone.book(0).chapterRows.seek(1).lastVerse,
  targetCensus.find("books/GEN.usfm").chapterRows.seek(1).lastVerse,
  "and the same rows",
);

// A reference keeps its Toc whatever else it drops, so the census reaches
// further than find: ref/RUT.usfm kept no text and is still listed.
eq(Census.open(galley.tocAll({ scope: "all" })).bookCount, 5, "three targets and both references");
eq(Census.open(galley.tocAll({ scope: "references" })).bookCount, 2, "both references");
check(Census.open(galley.tocAll({ scope: "targets", utf16: true })).utf16, "the targets answer in UTF-16");

let noTable = "";
try {
  galley.tocAll({ scope: "all", utf16: true });
} catch (error) {
  noTable = String(error.message ?? error);
}
check(
  noTable.includes("ref/RUT.usfm") && noTable.includes("keepText"),
  `a textless reference cannot answer utf16: ${noTable}`,
);

let unknownBook = "";
try {
  galley.toc("books/NOPE.usfm");
} catch (error) {
  unknownBook = String(error.message ?? error);
}
check(unknownBook.includes("no book is registered"), `an unknown id: ${unknownBook}`);

let badCensusScope = "";
try {
  galley.tocAll({ scope: "elsewhere" });
} catch (error) {
  badCensusScope = String(error.message ?? error);
}
check(
  badCensusScope.includes("unknown census scope"),
  `an unknown scope errors: ${badCensusScope}`,
);

// The promise the generated reader exists to keep: a buffer this reader does
// not know fails at `open`, naming both versions — never one field misread.
const shifted = new Uint8Array(galley.tocAll());
new DataView(shifted.buffer).setUint32(HEADER_VERSION_OFFSET, FORMAT_VERSION + 1, true);
let stale = "";
try {
  Census.open(shifted);
} catch (error) {
  stale = String(error.message ?? error);
}
check(
  stale.includes(`v${FORMAT_VERSION + 1}`) && stale.includes("update usfm-galley"),
  `a newer buffer is refused, not misread: ${stale}`,
);

// A row's label and a verse's members are spans into the text, so a JS slice
// of the string the host sent reads them back as written — under UTF-16, with
// non-ASCII before and inside them.
{
  const text = "\\id GEN\n\\c 1\n\\p Ἐν ἀρχῇ \\v 1,3 α \\v 2α β \\v 2β γ\n\\c 12b\n";
  const lists = new Galley();
  lists.update("books/LST.usfm", text);
  const book = Census.open(lists.toc("books/LST.usfm", { utf16: true })).book(0);
  const slice = (from, to) => text.slice(from, to);
  const verses = book.verseRows;
  const labels = [];
  for (let n = 0; n < verses.length; n++) {
    const row = verses.seek(n);
    labels.push(slice(row.labelStart, row.labelEnd));
  }
  eq(labels.join(" | "), "1,3 | 2α | 2β", "verse labels, as written");
  const covered = book.membersOf(0).map((m) => `${m.from}-${m.to}`);
  eq(covered.join(" "), "1-1 3-3", "a list covers its members, not its hole");
  const segment = book.membersOf(1)[0].fromSegment;
  eq(slice(segment.from, segment.to), "α", "a segment is a span too");
  const chapter = book.chapterRows.seek(2);
  eq(slice(chapter.labelStart, chapter.labelEnd), "12b", "a chapter label the number cannot carry");
  eq(chapter.number, 0, "and the number stays malformed");
  lists.free();
}

// An options object is checked at the wall: a key the door does not know is
// refused by name, never read as false.
for (const [door, call] of [
  ["parseText", () => galley.parseText("\\id GEN\n", { tco: true })],
  ["toc", () => galley.toc("books/GEN.usfm", { utf6: true })],
  ["updateReference", () => galley.updateReference("ref/RUT.usfm", fixture("ref/RUT.usfm"), { keeptext: true })],
  ["find", () => galley.find("books/GEN.usfm", "the", { casesensitive: true })],
  ["Galley", () => new Galley({ budget: 1 })],
  ["diff", () => doors.diff("\\id GEN\n", "\\id GEN\n", { text: "none", unchnaged: true })],
]) {
  let refused = "";
  try {
    call();
  } catch (error) {
    refused = String(error.message ?? error);
  }
  check(refused.includes("unknown option"), `${door} refuses a misspelled key: ${refused}`);
}

// --- resolve: an address to its place in one text ----------------------------

// The cases onion's own test runs, through the wall: bytes as recorded, and
// UTF-16 as the same offsets counted in JavaScript's own string units. A
// registered book needs an `\id`, so the one case without (an empty intro) is
// onion's alone.
{
  const all = JSON.parse(readFileSync(resolve(here, "../../testData/resolve/cases.json"), "utf8"));
  const cases = all.filter(({ usfm }) => usfm.startsWith("\\id "));
  eq(all.length - cases.length, 1, "every resolve case but the empty intro runs through the wall");
  const canonical = (value) =>
    JSON.stringify(value, (_, v) =>
      v && typeof v === "object" && !Array.isArray(v)
        ? Object.fromEntries(Object.keys(v).sort().map((k) => [k, v[k]]))
        : v,
    );
  const rebase = (value, usfm) => {
    const bytes = Buffer.from(usfm, "utf8");
    const unit = (n) => bytes.subarray(0, n).toString("utf8").length;
    const span = (s) => ({
      ...s,
      from: unit(s.from),
      to: unit(s.to),
      ...("opening" in s ? { opening: unit(s.opening) } : {}),
      ...("para" in s ? { para: span(s.para) } : {}),
    });
    if (value.found) return { found: span(value.found) };
    if (value.ambiguous) return { ambiguous: value.ambiguous.map(span) };
    return value.within ? { ...value, within: span(value.within) } : value;
  };
  const resolver = new Galley();
  let wide = 0;
  cases.forEach(({ name, usfm, address, expect }, n) => {
    const id = `resolve/${n}.usfm`;
    resolver.update(id, usfm);
    const bytes = resolver.resolve(id, { ...address, book: "GEN" });
    eq(canonical(bytes), canonical(expect), `resolve bytes: ${name}`);
    const units = resolver.resolve(id, address, { utf16: true });
    eq(canonical(units), canonical(rebase(expect, usfm)), `resolve utf16: ${name}`);
    if (canonical(units) !== canonical(bytes)) wide++;
  });
  check(wide > 0, "a non-ASCII case answers differently in UTF-16 than in bytes");
  console.log(`resolve: ${cases.length} cases, ${wide} differ in UTF-16`);

  // resolveOf needs no registration, so it runs every case, the empty intro
  // too, and answers what resolve(id) does over the same text.
  for (const { name, usfm, address, expect } of all) {
    eq(canonical(resolver.resolveOf(usfm, address)), canonical(expect), `resolveOf bytes: ${name}`);
    eq(canonical(resolver.resolveOf(usfm, address, { utf16: true })), canonical(rebase(expect, usfm)), `resolveOf utf16: ${name}`);
  }
  cases.forEach(({ name, usfm, address }, n) => {
    eq(JSON.stringify(resolver.resolveOf(usfm, address)), JSON.stringify(resolver.resolve(`resolve/${n}.usfm`, address)), `resolveOf equals resolve(id): ${name}`);
  });
  console.log(`resolveOf: ${all.length} cases`);

  for (const [what, call, says] of [
    ["a misspelled option", () => resolver.resolve("resolve/0.usfm", { kind: "book" }, { utf61: true }), "unknown option"],
    ["an unknown kind", () => resolver.resolve("resolve/0.usfm", { kind: "verse" }), "kind"],
    ["chapter 0", () => resolver.resolve("resolve/0.usfm", { kind: "chapters", from: 0, to: 1 }), "from"],
    ["an empty segment", () => resolver.resolve("resolve/0.usfm", { kind: "verses", from: { chapter: 1, verse: 1, segment: "" }, to: { chapter: 1, verse: 1 } }), "segment"],
    ["an unknown id", () => resolver.resolve("resolve/none.usfm", { kind: "book" }), "no book is registered"],
    ["resolveOf with a misspelled option", () => resolver.resolveOf("\\id GEN\n", { kind: "book" }, { utf61: true }), "unknown option"],
    ["resolveOf with an unknown kind", () => resolver.resolveOf("\\id GEN\n", { kind: "verse" }), "kind"],
    ["a verse in a reference without text", () => {
      resolver.updateReference("ref/RUT.usfm", fixture("ref/RUT.usfm"));
      return resolver.resolve("ref/RUT.usfm", { kind: "verses", from: { chapter: 1, verse: 1 }, to: { chapter: 1, verse: 1 } });
    }, "keepText"],
    ["UTF-16 from a reference without text", () => resolver.resolve("ref/RUT.usfm", { kind: "book" }, { utf16: true }), "UTF-16"],
  ]) {
    let refused = "";
    try {
      call();
    } catch (error) {
      refused = String(error.message ?? error);
    }
    check(refused.includes(says), `resolve refuses ${what}: ${refused}`);
  }
  // Its rows still tile its source, so the places they name answer in bytes.
  const rut = fixture("ref/RUT.usfm");
  const rutBytes = Buffer.byteLength(rut, "utf8");
  eq(canonical(resolver.resolve("ref/RUT.usfm", { kind: "book" })),
     canonical({ found: { from: 0, to: rutBytes, opening: 0, covers: { kind: "book" }, coarser: false } }),
     "a reference without text answers its book from its Toc");
  const chapter2 = Buffer.from(rut, "utf8").indexOf("\\c 2");
  eq(resolver.resolve("ref/RUT.usfm", { kind: "chapters", from: 2, to: 2 }).found?.from, chapter2,
     "a reference without text answers a chapter from its Toc");
  resolver.free();
}

// --- diff: what changed, in document order ---------------------------------

// `text` is required and named; the default wire is changed units only.
{
  const baseline = "\\id GEN\n\\c 1\n\\v 1 one\n\\v 2 two\n\\v 3 three\n";
  const current = "\\id GEN\n\\c 1\n\\v 1 one\n\\v 3 three\n\\v 2 two\n";
  let refused = "";
  try {
    doors.diff(baseline, current, {});
  } catch (error) {
    refused = String(error.message ?? error);
  }
  check(refused.includes("text is required"), `diff asks for text: ${refused}`);

  const changed = doors.diff(baseline, current, { text: "words" });
  eq(changed.slots, undefined, "no slots on the wire");
  eq(
    changed.units.map((unit) => `${unit.unitId} ${unit.status}`).join(" | "),
    "GEN 1:3@1 added | GEN 1:3 deleted",
    "a verse out of order is an addition where it is and a deletion where it was",
  );
  const full = doors.diff(baseline, current, { text: "words", unchanged: true });
  eq(full.units.length, changed.units.length + changed.unchangedCount, "full = changed + unchanged");
  eq(
    JSON.stringify(full.units.filter((unit) => unit.status !== "unchanged")),
    JSON.stringify(changed.units),
    "a changed unit is the same in both modes",
  );
  // The deleted verse's current side is the point where it goes back.
  const deleted = changed.units.find((unit) => unit.status === "deleted");
  eq(deleted.current[0], deleted.current[1], "an absent side is a point");
  eq(current.slice(deleted.current[0]), "", "the deleted v3 goes back at the end");
}

// --- the overlay: six doors, and the JSON they answer with -----------------

// The six read as methods on the handle, like find: they need the resident
// Pantry, so they are not free functions.
const OVERLAY_DOORS = [
  "overlay",
  "overlayReport",
  "overlayText",
  "skeleton",
  "sourceNodeFor",
  "targetNodeFor",
];
for (const door of OVERLAY_DOORS) {
  check(typeof galley[door] === "function", `galley.${door} is on the handle`);
}

const overlayFixture = (name) =>
  readFileSync(resolve(here, "fixtures/overlay", name), "utf8");
galley.update("books/OVL.usfm", overlayFixture("gen-target.usfm"));
galley.updateReference("ref/OVL.usfm", overlayFixture("gen-source.usfm"), { keepText: true });

// A skeleton crosses as an object, like every structured answer.
const skeleton = galley.skeleton("ref/OVL.usfm");
eq(skeleton.verses.length, 4, "the source names four verses");
eq(
  skeleton.blocks.map((b) => `${b.sid} ${b.where} ${b.ordinal} ${b.marker}`).join(" | "),
  "GEN 2:21 leading 1 p | GEN 2:23 inside 1 q1 | GEN 2:23 inside 2 q2 | " +
    "GEN 2:23 inside 3 q1 | GEN 2:23 inside 4 q2 | GEN 2:24 leading 1 p",
  "every block, addressed",
);

const edits = galley.overlay("books/OVL.usfm", "ref/OVL.usfm");
// The two leading blocks, one edit each. The four poetry lines split v23's
// text, which is the translator's call, so the overlay opens none of them.
eq(edits.lens.length, 2, "one edit per position");
eq(edits.spans.length, 4, "one from/to pair each");
eq(edits.text, "\\p\n\\p\n", "the two leading blocks, in source order");
check(
  edits.spans.every((span, at) => at % 2 === 1 || span <= edits.spans[at + 1]),
  "every span is forward",
);

const report = galley.overlayReport("books/OVL.usfm", "ref/OVL.usfm");
eq(report.removed.length, 0, "the target has nothing the source lacks");
eq(report.unpaired.length, 0, "every verse pairs");
eq(
  report.inserted.map((row) => `${row.address.sid} ${row.address.where}`).join(" | "),
  "GEN 2:21 leading | GEN 2:24 leading",
  "only leading blocks are inserted",
);

const applied = galley.overlayText("books/OVL.usfm", "ref/OVL.usfm");
check(applied.includes("mwanamume.”\n\\p\n\\v 24"), "the paragraph lands before v24");
check(!applied.includes("\\q"), "no empty poetry line is opened");
check(!applied.includes("\\f "), "the source's footnotes stay home");

const where = { sid: "GEN 2:23", where: "inside", ordinal: 1, marker: "q1" };
const inSource = galley.sourceNodeFor("books/OVL.usfm", "ref/OVL.usfm", where);
eq(inSource.found.marker, "q1", "the source block the address names");
const inTarget = galley.targetNodeFor("books/OVL.usfm", "ref/OVL.usfm", where);
check(inTarget.absent === true, "the target has no such block yet");
eq(inTarget.where, "inside", "and the translator would place it after the verse text");

// The marker is a check, not a key: the same position, misnamed, throws.
let staleAddress = "";
try {
  galley.targetNodeFor("books/OVL.usfm", "ref/OVL.usfm", { ...where, marker: "q2" });
} catch (error) {
  staleAddress = String(error.message ?? error);
}
check(staleAddress.includes("the address is stale"), `a stale address: ${staleAddress}`);

// UTF-16 is the same opt-in every other door takes.
const units = galley.overlay("books/OVL.usfm", "ref/OVL.usfm", { utf16: true });
check(
  units.spans.every((span, at) => span <= edits.spans[at]),
  "UTF-16 offsets never exceed their byte offsets",
);
check(units.spans.some((span, at) => span < edits.spans[at]), "the fixture is not ASCII");

galley.remove("books/OVL.usfm");
galley.remove("ref/OVL.usfm");

// --- the onion doors read the retained copy -------------------------------

// GEN is the edited fixture by now: the id door plates what the handle holds.
const byId = galley.parse("books/GEN.usfm", { diagnostics: true, toc: true, utf16: true });
const byText = galley.parseText(fixture("GEN-edited.usfm"), { diagnostics: true, toc: true, utf16: true });
check(sameBytes(byId, byText), "parse(id) equals parse(text) byte for byte");
eq(
  galley.verseText("books/GEN.usfm"),
  galley.verseTextOf(fixture("GEN-edited.usfm")),
  "verseText(id) equals verseTextOf(text)",
);

// A reference keeps no text, so the text-needing doors refuse by name.
let refused = "";
try {
  galley.lint("ref/RUT.usfm");
} catch (error) {
  refused = String(error.message ?? error);
}
check(refused.includes("retains no text"), `a reference refuses lint: ${refused}`);

// Dirty is positional, rework is set membership.
const baseline = galley.fingerprint(fixture("GEN.usfm"));
const current = galley.fingerprint(fixture("GEN-edited.usfm"));
check(baseline.differsFrom(current), "one edited word makes the file dirty");
eq(baseline.changedChunks(current).length, 2, "one chunk to re-derive, as a from/to pair");
eq(galley.changedSinceUpdate("books/JON.usfm", fixture("JON.usfm")).length, 0, "JON is current");
eq(galley.changedSinceUpdate("books/NUM.usfm", fixture("JON.usfm")), undefined, "unregistered");
baseline.free();
current.free();

// --- an onion diagnostic's identities, pinned on real lint output -----------
//
//   UPDATE_IDENTITIES=1 node tests/sous_conformance.mjs pkg-node   rewrites
//   fixtures/onion/identities.txt; a change to it is a change to a persisted
//   contract and needs a migration (sous-messages.md, Stable identity).

{
  const { deserialize } = await import(resolve(here, "../../onion-wasm/reader.ts"));
  const { diagnosticIdentityOf, diagnosticSubjectIdentity, ordinalOf } = await import(resolve(here, "../sous-identity.ts"));
  const held = resolve(here, "fixtures/onion/identities.txt");
  const text = readFileSync(resolve(here, "fixtures/onion/lint.usfm"), "utf8");
  const linted = new Galley();
  linted.update("books/GEN.usfm", text);
  const dish = deserialize(linted.parse("books/GEN.usfm", { diagnostics: true, utf16: true }));
  const verseOf = (at) => {
    let [chapter, verse, start] = [0, 0, 0];
    for (const match of text.matchAll(/\\(c|v) (\d+)/g)) {
      if (match.index > at) break;
      if (match[1] === "c") [chapter, verse] = [Number(match[2]), 0];
      else verse = Number(match[2]);
      start = match.index;
    }
    return { verseRef: `GEN ${chapter}:${verse}`, start };
  };
  const lines = [];
  for (const diagnostic of dish.diagnostics) {
    const { from, to } = diagnostic.span();
    const second = diagnostic.second();
    const name = diagnostic.code().name;
    const siteText = text.slice(from, to);
    const { verseRef, start } = verseOf(from);
    const ordinal = ordinalOf(text.slice(start, to), siteText, from - start);
    lines.push(diagnosticIdentityOf(name, { verseRef, siteText, ordinal }));
    lines.push(`  ${diagnosticSubjectIdentity(name, siteText, second && text.slice(second.from, second.to)) ?? "no subject"}`);
  }
  linted.free();
  const fresh = `${lines.join("\n")}\n`;
  if (process.env.UPDATE_IDENTITIES === "1") writeFileSync(held, fresh);
  const names = new Set([...dish.diagnostics].map((d) => d.code().name));
  for (const name of ["unknown-marker", "deprecated-marker", "attr-unknown-name", "verse-gap"]) {
    check(names.has(name), `the lint fixture raises ${name}`);
  }
  check(lines.some((line) => line.endsWith(":1")), "the lint fixture repeats a flagged text in one verse");
  check(
    fresh === readFileSync(held, "utf8"),
    "the onion identity format changed: identities are saved by consumers, so this needs a migration (sous-messages.md, Stable identity)",
  );
}

// --- the keystroke lifecycle, if a corpus is here -------------------------

if (corpusDir && existsSync(corpusDir)) {
  const median = (samples) => samples.slice().sort((a, b) => a - b)[samples.length >> 1];
  const us = (start) => Number(process.hrtime.bigint() - start) / 1000;
  const now = () => process.hrtime.bigint();

  const books = readdirSync(corpusDir)
    .filter((name) => /\.usfm$/i.test(name))
    .sort()
    .map((name) => [name, readFileSync(join(corpusDir, name), "utf8").replace(/\r\n/g, "\n")]);

  const host = new Galley();
  const coldStart = now();
  for (const [name, text] of books) host.update(name, text);
  const coldBuffer = host.publish();
  const coldMs = us(coldStart) / 1000;
  console.log(`corpus: ${books.length} books, cold publish ${coldMs.toFixed(1)} ms`);
  console.log(`  publication ${coldBuffer.length} bytes, residentBytes ${host.residentBytes()}`);

  // One book, one chapter, one character — twenty times, warm.
  const [editedId, original] = books.find(([name]) => /MRK/i.test(name)) ?? books[0];
  const seam = original.indexOf("\\c ", original.length >> 1);
  const at = original.indexOf("\n", seam) + 1;
  const steps = { marshal: [], update: [], publish: [], read: [] };
  const idle = { publish: [], read: [] };

  for (let n = 0; n < 20; n++) {
    const edited = `${original.slice(0, at)}\\p ${"aeiou"[n % 5]}${n}\n${original.slice(at)}`;

    let start = now();
    host.parseText(edited, { diagnostics: true, toc: true, utf16: true });
    steps.marshal.push(us(start));

    start = now();
    host.update(editedId, edited);
    steps.update.push(us(start));

    start = now();
    const bytes = host.publish();
    steps.publish.push(us(start));

    start = now();
    FindingsSnapshot.open(bytes).findingsFor(editedId);
    steps.read.push(us(start));

    start = now();
    const same = host.publish();
    idle.publish.push(us(start));

    start = now();
    FindingsSnapshot.open(same).findingsFor(editedId);
    idle.read.push(us(start));
  }

  const line = (label, value) => console.log(`  ${label.padEnd(22)} ${value.toFixed(1)} µs`);
  console.log(`keystroke lifecycle (median of 20, ${editedId}):`);
  line("1 text marshal", median(steps.marshal));
  line("2 update", median(steps.update));
  line("3 publish", median(steps.publish));
  line("4 open + findingsFor", median(steps.read));
  line(
    "sum",
    median(steps.marshal) + median(steps.update) + median(steps.publish) + median(steps.read),
  );
  console.log("unchanged publish (median of 20):");
  line("3 publish", median(idle.publish));
  line("4 open + findingsFor", median(idle.read));
  line("sum", median(idle.publish) + median(idle.read));

  // Every regex query over the corpus compiles, and the ones the guide shows
  // (EXO 38:26's em dash before a digit, JOB 41:15's `his` after `?`) find
  // their own site in the book's verse text. JOB 41:15's is its own case
  // only: the corpus's other lowercase words after `?` (JER 49:4's `you`,
  // ACT 7:49's `says`) are other words.
  const { describe } = await import(resolve(here, "../sous-messages.ts"));
  const snapshot = FindingsSnapshot.open(coldBuffer);
  const texts = new Map(books);
  let regexes = 0;
  const shown = new Set();
  for (let index = 0; index < snapshot.length; index++) {
    const book = snapshot.book(index);
    const usfm = texts.get(book.id);
    for (let row = 0; row < book.count; row++) {
      const finding = book.at(row);
      if (finding.kind !== "Convention") continue;
      const pattern = snapshot.pattern(finding.convention.pattern);
      const siteText = usfm.slice(finding.from, finding.to);
      const { id, queries } = describe(finding, pattern, { siteText, bookCount: snapshot.length });
      for (const query of queries.filter((q) => q.kind === "regex")) {
        check(wellFormed(query), `${book.key} ${id}: ${query.source} compiles`);
        regexes++;
      }
      const shows = (book.key === "EXO" && id === "convention.placement.precedes") || (book.key === "JOB" && id === "convention.sentenceStart");
      if (!shows) continue;
      const { text, at } = verseText(usfm);
      for (const query of queries.filter((q) => q.kind === "regex" && q.purpose === "this")) {
        const own = [...text.matchAll(new RegExp(query.source, `${query.flags}g`))].some(
          (match) => at[match.index] < finding.to && at[match.index + match[0].length - 1] + 1 > finding.from,
        );
        check(own, `${book.key} ${id}: ${query.source} finds its own site`);
        shown.add(id);
        if (book.key === "JOB" && id === "convention.sentenceStart") {
          const rx = new RegExp(query.source, `${query.flags}g`);
          const sites = books.reduce((sum, [, usfm]) => sum + [...verseText(usfm).text.matchAll(rx)].length, 0);
          check(sites === 1, `JOB 41:15's ${query.source} finds 1 site in en_ulb, found ${sites}`);
        }
      }
    }
  }
  check(shown.size === 2, "en_ulb shows both of the guide's regex examples");
  console.log(`regex queries: ${regexes} over the corpus`);
} else if (corpusDir) {
  console.log(`corpus: ${corpusDir} is absent — timing skipped`);
}

// --- versification: declare, define, sniff, map, pairs --------------------
//
// A declaration rides on update/updateReference; the two findings it buys
// cross in the ordinary diagnostics section; the rest answer as JSON.

{
  const { deserialize } = await import(resolve(here, "../../onion-wasm/reader.ts"));
  const verses = (book, counts) => {
    let text = `\\id ${book}\n`;
    counts.forEach((last, at) => {
      text += `\\c ${at + 1}\n\\p\n`;
      for (let v = 1; v <= last; v++) text += `\\v ${v} word\n`;
    });
    return text;
  };
  const named = (handle, id) =>
    new Set(
      [...deserialize(handle.lint(id)).diagnostics]
        .map((d) => d.code().name)
        .filter((name) => name === "chapter-ends-early" || name === "verse-beyond-scheme"),
    );

  const v = new Galley();
  // Ruth: chapter 1 one short of ulb's 22, chapter 2 one past its 23.
  v.update("books/RUT.usfm", verses("RUT", [21, 24, 18, 22]));
  eq(v.schemeOf("books/RUT.usfm"), undefined, "nothing declared");
  eq(named(v, "books/RUT.usfm").size, 0, "no scheme, no versification findings");

  v.update("books/RUT.usfm", verses("RUT", [21, 24, 18, 22]), { versification: "ulb" });
  eq(v.schemeOf("books/RUT.usfm"), "ulb", "update declares");
  const both = named(v, "books/RUT.usfm");
  check(both.has("chapter-ends-early") && both.has("verse-beyond-scheme"), "both findings cross in diagnostics");

  let threw = "";
  try {
    v.update("books/RUT.usfm", verses("RUT", [21]), { versification: "nope" });
  } catch (error) {
    threw = String(error);
  }
  check(threw.includes("defineScheme"), `an unknown scheme throws, naming the way out: ${threw}`);
  check(
    named(v, "books/RUT.usfm").has("verse-beyond-scheme"),
    "a refused update registers nothing: the old four chapters are still there",
  );

  v.defineScheme("short-ruth", { maxVerses: { RUT: ["21", "24", "18", "22"] } });
  v.update("books/RUT.usfm", verses("RUT", [21, 24, 18, 22]), { versification: "short-ruth" });
  eq(named(v, "books/RUT.usfm").size, 0, "a defined scheme with exactly its counts");
  threw = "";
  try {
    v.defineScheme("ulb", { maxVerses: { RUT: [1] } });
  } catch (error) {
    threw = String(error);
  }
  check(threw.includes("built-in"), `a built-in name can't be redefined: ${threw}`);

  // followSource: the same-code reference's declaration.
  v.update("books/RUT.usfm", verses("RUT", [22, 23, 18, 22]), { versification: "followSource" });
  eq(v.schemeOf("books/RUT.usfm"), undefined, "no source yet");
  v.updateReference("ref/RUT.usfm", verses("RUT", [22, 23, 18, 22]), { versification: "rso" });
  eq(v.schemeOf("books/RUT.usfm"), "rso", "the source's scheme");

  eq(v.mapVerse("eng", "org", "GEN 31:55").moved, "GEN 32:1", "mapVerse moves");
  eq(v.mapVerse("eng", "vul", "MAT 1:1").same, true, "mapVerse same");
  eq(v.mapVerse("org", "eng", "PSA 13:6").split.join(" "), "PSA 13:5 PSA 13:6", "mapVerse splits");
  eq(v.mapVerse("eng", "org", "ACT 19:41").merged, "ACT 19:40", "mapVerse merges");
  eq(v.mapVerse("eng", "org", "GEN 51:1").absent, true, "mapVerse absent");

  const units = v.pairs("ulb", "org", "PSA");
  check(
    units.some((u) => u.here.join() === "PSA 3:0" && u.there.join() === "PSA 3:1"),
    "pairs puts ulb's title slot beside org's verse 1",
  );

  const sniffed = v.sniff();
  check(["decided", "leaning", "undetermined"].includes(sniffed.confidence), "sniff answers a confidence");
  eq(sniffed.ranked.length, 7, "every built-in scheme ranked");
  v.free();
}

console.log(failures === 0 ? "sous conformance: OK" : `sous conformance: ${failures} FAILURES`);
process.exit(failures === 0 ? 0 : 1);
