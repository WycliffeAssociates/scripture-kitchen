// galley's message modules over the committed golden publications: the
// persisted identities, the kinds and names tables, and every query.
//
//   UPDATE_IDENTITIES=1 npm test   rewrites the identity fixture; a change to
//                                  it is a change to a persisted contract and
//                                  needs a migration (galley/sous-messages.md).
import assert from "node:assert/strict";
import { readFileSync, writeFileSync } from "node:fs";
import { test } from "node:test";

import { FindingsSnapshot } from "../galley/sous-reader.ts";
import { describe, describeProject, markBefore } from "../galley/sous-messages.ts";
import {
  diagnosticIdentityOf,
  diagnosticSubjectIdentity,
  identityOf,
  ordinalOf,
  patternIdentity,
  siteIdentityOf,
  hygieneSubjectIdentity,
  projectIdentity,
} from "../galley/sous-identity.ts";
import { GROUPS, SCOPES, classify, classifyDiagnostic, groupMessageId } from "../galley/sous-groups.ts";
import { CODES } from "../onion-wasm/reader.ts";
import { kindOf } from "../galley/sous-unicode.ts";
import { codePointOf, nameOf } from "../galley/sous-unicode-names.ts";

const galley = new URL("../galley/tests/", import.meta.url);
const fixture = (name) => readFileSync(new URL(`fixtures/sous/${name}`, galley), "utf8");
const golden = (name) => new Uint8Array(readFileSync(new URL(`goldens/sous/${name}`, galley)));
const IDENTITIES = new URL("fixtures/sous/identities.txt", galley);

/** The three goldens and the text each book was published from. */
function publications() {
  const text = (edited) => (id) => fixture(edited && id === "books/GEN.usfm" ? "GEN-edited.usfm" : id.replace("books/", ""));
  return [
    ["cold.bin", FindingsSnapshot.open(golden("cold.bin")), text(false)],
    ["edit.bin", FindingsSnapshot.open(golden("edit.bin")), text(true)],
    ["knobs.bin", FindingsSnapshot.open(golden("knobs.bin")), text(false)],
  ];
}

/** The verse around `at` as a consumer might name it: the last `\c` and `\v`
 * before it, and where that verse starts. */
function verseOf(key, text, at) {
  let chapter = 0;
  let verse = 0;
  let start = 0;
  for (const match of text.matchAll(/\\(c|v) (\d+)/g)) {
    if (match.index >= at) break;
    if (match[1] === "c") [chapter, verse] = [Number(match[2]), 0];
    else verse = Number(match[2]);
    start = match.index;
  }
  return { verseRef: `${key} ${chapter}:${verse}`, start };
}

/** Every finding of every golden, with the consumer-held context. */
function* sites() {
  for (const [name, snapshot, textOf] of publications()) {
    for (let index = 0; index < snapshot.length; index++) {
      const book = snapshot.book(index);
      const text = textOf(book.id);
      for (let row = 0; row < book.count; row++) {
        const finding = book.at(row);
        const pattern = finding.kind === "Convention" ? snapshot.pattern(finding.convention.pattern) : undefined;
        const siteText = text.slice(finding.from, finding.to);
        const { verseRef, start } = verseOf(book.key, text, finding.from);
        const ordinal = ordinalOf(text.slice(start, finding.to), siteText, finding.from - start);
        yield { name, snapshot, book, finding, pattern, siteText, verseRef, ordinal };
      }
    }
  }
}

test("every golden finding's identities match the committed fixture", () => {
  const lines = [];
  for (const { name, snapshot, finding, pattern, siteText, verseRef, ordinal } of sites()) {
    const bookKey = (index) => snapshot.book(index).key;
    const site = { verseRef, siteText, ordinal };
    lines.push(`${name} ${identityOf(finding, pattern, { ...site, bookKey })}`);
    lines.push(`${name} ${siteIdentityOf(site)}`);
  }
  for (const [name, snapshot] of publications()) {
    for (const project of snapshot.projects()) lines.push(`${name} ${projectIdentity(project)}`);
  }
  const fresh = `${lines.join("\n")}\n`;
  if (process.env.UPDATE_IDENTITIES === "1") writeFileSync(IDENTITIES, fresh);
  const held = readFileSync(IDENTITIES, "utf8");
  assert.ok(lines.length > 20, "the goldens hold findings");
  assert.equal(
    fresh,
    held,
    "the identity format changed: identities are saved by consumers, so this needs a migration (galley/sous-messages.md, Stable identity)",
  );
});

test("a pattern identity names the claim and none of its strength", () => {
  for (const { pattern } of sites()) {
    if (pattern === undefined) continue;
    const id = patternIdentity(pattern, { bookKey: () => "BOOK" });
    assert.match(id, /^v1:p:[A-Za-z]+:/);
    for (const moved of [pattern.numerator, pattern.denominator, pattern.shareBp]) {
      assert.ok(!id.split(":").includes(String(moved)) || moved < 10, `${id} holds a count`);
    }
  }
  const pattern = { glyph: 0x2014, key: { kind: "Placement", side: "next", class: "Digit" } };
  assert.equal(patternIdentity(pattern), "v1:p:Placement:2014:next:Digit");
  assert.throws(() => patternIdentity({ glyph: 0x2c, key: { kind: "BookRate", side: "prev", class: "Letter", book: 3 } }));
});

test("fields escape their separator and ordinals count earlier starts", () => {
  const site = { verseRef: "GEN 1:2", siteText: "a:b%\n", ordinal: 1 };
  assert.equal(siteIdentityOf(site), "v1:s:GEN 1%3A2:a%3Ab%25%0A:1");
  assert.equal(ordinalOf("a a, a", "a", 0), 0);
  assert.equal(ordinalOf("a a, a", "a", 5), 2);
  assert.equal(ordinalOf("aaa", "aa", 1), 1);
  assert.throws(() => siteIdentityOf({ ...site, ordinal: -1 }));
});

test("an onion diagnostic is named by its code and place, and by its subject where it has one", () => {
  const site = { verseRef: "GEN 1:2", siteText: '|nope="a:b%"', ordinal: 1 };
  assert.equal(diagnosticIdentityOf("attr-unknown-name", site), 'v1:o:attr-unknown-name:GEN 1%3A2:|nope="a%3Ab%25":1');
  assert.throws(() => diagnosticIdentityOf("verse-gap", { ...site, ordinal: 0.5 }));
  const subjects = [
    ["unknown-marker", "\\zqq", null, "v1:os:unknown-marker:zqq"],
    ["unknown-marker", "\\+zqq", null, "v1:os:unknown-marker:zqq"],
    ["deprecated-marker", "\\pro", null, "v1:os:deprecated-marker:pro"],
    ["attr-unknown-name", '|nope="x"', "\\w", "v1:os:attr-unknown-name:w:nope"],
    ["attr-unknown-name", '|x-occurrence="1" nope = "x:y"', "\\w", "v1:os:attr-unknown-name:w:nope"],
    ["attr-unknown-name", '|lemma="x" gloss="y"', "\\w", undefined],
    ["attr-unknown-name", "| bare", "\\add", undefined],
    ["attr-unknown-name", '|nope="x"', null, undefined],
    ["unknown-marker", "zqq", null, undefined],
    ["verse-gap", "5", "3", undefined],
    ["missing-paragraph", "\\v", null, undefined],
  ];
  for (const [name, siteText, secondText, subject] of subjects) {
    assert.equal(diagnosticSubjectIdentity(name, siteText, secondText), subject, `${name} on ${siteText}`);
  }
});

test("a held Shift is suppressible by its two capitals, an unmatched bracket by its pair, and no other class has a subject", () => {
  const row = (hygieneClass) => ({ kind: "Hygiene", from: 0, to: 0, bookIdx: 0, hygiene: { class: hygieneClass } });
  assert.equal(hygieneSubjectIdentity(row("HeldShift"), "IJ"), "v1:hs:HeldShift:IJ");
  assert.equal(hygieneSubjectIdentity(row("HeldShift"), "YA"), "v1:hs:HeldShift:YA");
  assert.equal(hygieneSubjectIdentity(row("DigitInWord"), "3"), undefined);
  assert.equal(hygieneSubjectIdentity(row("UnclosedBracket"), "["), "v1:hs:Bracket:[]");
  assert.equal(hygieneSubjectIdentity(row("UnopenedBracket"), "]"), "v1:hs:Bracket:[]");
  assert.equal(hygieneSubjectIdentity(row("UnopenedBracket"), ")"), "v1:hs:Bracket:()");
  assert.equal(hygieneSubjectIdentity(row("UnclosedBracket"), "\u{2045}"), "v1:hs:Bracket:\u{2045}\u{2046}");
});

test("the kinds and names tables answer from UCD 17.0.0", () => {
  const kinds = { "'": "quote", "“": "quote", "(": "bracket", ")": "bracket", "—": "dash", "−": "dash", "?": "sentenceEnd",
    "।": "sentenceEnd", ",": "separator", ";": "separator", "5": "digit", "©": "symbol", "§": "other", a: "letter", " ": "space", "*": "other" };
  for (const [char, kind] of Object.entries(kinds)) assert.equal(kindOf(char.codePointAt(0)), kind, char);
  assert.equal(nameOf(0x2013), "en dash");
  assert.equal(nameOf(0x2d), "hyphen-minus");
  assert.equal(nameOf(0x61), undefined);
  assert.equal(codePointOf(0x2d), "U+002D");
  assert.equal(codePointOf(0x1f600), "U+1F600");
});

test("every golden finding describes with plain params", () => {
  for (const { snapshot, finding, pattern, siteText } of sites()) {
    const { params } = describe(finding, pattern, { siteText, bookCount: snapshot.length });
    for (const value of Object.values(params)) assert.ok(["string", "number", "boolean"].includes(typeof value));
  }
});

/** Verse text as a consumer reads it, markers and notes removed, with each
 * character's offset in the USFM. */
function verseText(usfm) {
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
}

/** Whether `query` matches somewhere overlapping the finding's own span. */
function matchesSite(query, usfm, finding) {
  const { text, at } = verseText(usfm);
  for (const match of text.matchAll(new RegExp(query.source, `${query.flags}g`))) {
    const from = at[match.index];
    const to = at[match.index + match[0].length - 1] + 1;
    if (from < finding.to && to > finding.from) return true;
  }
  return false;
}

test("every query is well formed, every regex compiles, and each regex finds its own site", () => {
  let regexes = 0;
  const purposes = new Set(["this", "alternative", "others"]);
  for (const { name, snapshot, book, finding, pattern, siteText } of sites()) {
    const usfm = fixture(name === "edit.bin" && book.id === "books/GEN.usfm" ? "GEN-edited.usfm" : book.id.replace("books/", ""));
    // As a consumer does: the mark before the site in verse text.
    const { text, at } = verseText(usfm);
    const before = markBefore(text, at.findIndex((offset) => offset >= finding.from));
    const { queries } = describe(finding, pattern, { siteText, bookCount: snapshot.length, before });
    for (const query of queries) {
      assert.ok(purposes.has(query.purpose));
      if (query.kind === "literal") {
        assert.ok(query.needle !== "" && typeof query.caseSensitive === "boolean" && typeof query.wholeWord === "boolean");
        continue;
      }
      assert.equal(query.kind, "regex");
      assert.equal(query.flags, "u");
      assert.doesNotThrow(() => new RegExp(query.source, query.flags), query.source);
      regexes += 1;
      if (query.purpose === "this") assert.ok(matchesSite(query, usfm, finding), `${pattern.channel} ${query.source}`);
    }
  }
  assert.ok(regexes > 0, "the goldens hold a finding with a regex query");
});

const casing = {
  kind: "Convention", from: 0, to: 0, bookIdx: 0, convention: { pattern: 0 },
};
const casingPattern = {
  glyph: 0, channel: "Casing", key: { kind: "Casing", hash: 1n, form: "Title" }, usual: { kind: "Casing", form: "Lower", count: 9 },
  numerator: 1, denominator: 10, books: 1, shareBp: 1000,
};
/** A Casing finding's regexes by purpose, the mark read before the site. */
function casingQueries(text, siteText) {
  const before = markBefore(text, text.lastIndexOf(siteText));
  const { queries } = describe(casing, casingPattern, { siteText, bookCount: 1, before });
  const regexes = queries.filter((query) => query.kind === "regex");
  assert.equal(regexes.length, queries.length, "a word's queries are all regexes");
  return Object.fromEntries(regexes.map((query) => [query.purpose, new RegExp(query.source, query.flags)]));
}

test("a regex after a mark rides quotes and brackets as the engine does", () => {
  const cases = [
    ['them; He', "bare"],
    ['said, "He', "quoted"],
    ['forever.) He', "bracketed"],
    ['it?") He', "both"],
    ['them; (He', "bare"],
  ];
  for (const [text, context] of cases) {
    const { this: own, alternative, others } = casingQueries(text, "He");
    assert.match(text, own, `${context}: ${own.source}`);
    assert.doesNotMatch(text.replace("He", "Hear"), own, `${context}: the whole word`);
    assert.doesNotMatch(text.replace("He", "She"), own, `${context}: this word only`);
    assert.doesNotMatch(text, alternative, context);
    assert.match(text.replace("He", "he"), alternative, context);
    assert.doesNotMatch(text.replace("He", "he"), own, context);
    assert.match(text.replace("He", "we"), others, `${context}: any word of the other case`);
    assert.doesNotMatch(text, others, context);
  }
  // A quoted handoff is no bare one, so a bare query never reaches across it.
  assert.doesNotMatch('them;" He', casingQueries("them; He", "He").this);
});

test("a word's regex is the word escaped, whole by Unicode, with or without a mark", () => {
  // Every syntax character in the word matches only itself.
  const word = "a.b*(c)?[d]{2}|e+$^\\/";
  const after = casingQueries(`them; ${word}`, word);
  assert.match(`them; ${word}`, after.this);
  assert.doesNotMatch("them; aXb", after.this);
  // No mark: the word after a word, never glued to one; `\b` would split `é`.
  const { this: own, alternative } = casingQueries("priest of On, as", "On");
  assert.match("priest of On, as", own);
  assert.match("priest of on, as", alternative);
  assert.doesNotMatch("priest of Oné", own);
  assert.doesNotMatch("priest of éOn", own);
  assert.doesNotMatch("them. On", own);
});

test("a SentenceStart regex is the mark, bare riders, and this word", () => {
  const finding = { kind: "Convention", from: 0, to: 0, bookIdx: 0, convention: { pattern: 0 } };
  const pattern = {
    glyph: 0x3f, channel: "SentenceStart", key: { kind: "SentenceStart" }, usual: { kind: "None" },
    numerator: 3, denominator: 2165, books: 3, shareBp: 13,
  };
  const { queries } = describe(finding, pattern, { siteText: "his", bookCount: 66 });
  assert.deepEqual(
    queries.map((query) => [query.purpose, query.source]),
    [
      ["this", String.raw`\?[\s\p{Ps}]*his(?![\p{L}\p{M}\p{N}])`],
      ["alternative", String.raw`\?[\s\p{Ps}]*His(?![\p{L}\p{M}\p{N}])`],
      ["others", String.raw`\?[\s\p{Ps}]*[\p{Uppercase}\p{Lt}]`],
    ],
  );
});

/** A convention finding over one hand-built pattern. */
const one = { kind: "Convention", from: 0, to: 0, bookIdx: 0, convention: { pattern: 0 } };

/** GEN 48:20's `'.`: the reversed `.'` counts only runs facing the same way. */
function pair(facing, reversed) {
  return {
    glyph: 0x27, channel: "ExactNeighbor", key: { kind: "ExactNeighbor", neighbor: 0x2e, directionless: true },
    usual: { kind: "ExactNeighbor", neighbor: 0x22, count: 416, reversed, facing },
    numerator: 3, denominator: 496, books: 3, shareBp: 60,
  };
}

test("a straight quote's pair reversed is a swap only under a known facing", () => {
  const closing = describe(one, pair("Closing", 974), { siteText: "'.", bookCount: 66 });
  assert.equal(closing.id, "convention.exactNeighbor.swapped");
  assert.equal(closing.params.facing, "closing");
  assert.equal(closing.params.reversedPair, ".'");
  assert.equal(closing.params.reversed, 974);
  assert.deepEqual(closing.queries.map((query) => [query.purpose, query.needle]), [["this", "'."], ["alternative", ".'"], ["others", "'\""]]);
  for (const facing of ["Unknown", "Inside"]) {
    const { id, params } = describe(one, pair(facing, 974), { siteText: "'.", bookCount: 66 });
    assert.equal(id, "convention.exactNeighbor.alsoReversed", facing);
    assert.equal(params.facing, facing.toLowerCase());
  }
  // No straight quote: the facing is `none` and the old rule stands.
  const plain = { ...pair(null, 9), glyph: 0x3b, key: { kind: "ExactNeighbor", neighbor: 0x2019, directionless: false } };
  assert.equal(describe(one, plain, { siteText: ";’", bookCount: 66 }).params.facing, "none");
  assert.equal(describe(one, plain, { siteText: ";’", bookCount: 66 }).id, "convention.exactNeighbor.swapped");
});

test("a group reordered across a straight quote is a swap when both groups face the same known way", () => {
  const cluster = (text, count, recurring, facing) => ({ text, count, recurring, truncated: false, directionless: true, facing });
  const shape = (site, usual) => ({
    glyph: 0x3b, channel: "RunShape", key: { kind: "RunShape", pure: false, bucket: 2 },
    usual: { kind: "RunShape", pure: true, bucket: 1, count: 4878 },
    numerator: 5, denominator: 4904, books: 1, shareBp: 10, clusters: [site, usual],
  });
  const closing = describe(one, shape(cluster(';"', 2, false, "Closing"), cluster('";', 6, true, "Closing")), { siteText: ';"', bookCount: 66 });
  assert.equal(closing.id, "convention.runShape.swapped");
  assert.equal(closing.params.facing, "closing");
  const unknown = describe(one, shape(cluster(';"', 2, false, "Unknown"), cluster('";', 6, true, "Unknown")), { siteText: ';"', bookCount: 66 });
  assert.equal(unknown.id, "convention.runShape.reordered");
  const crossed = describe(one, shape(cluster(';"', 2, false, "Opening"), cluster('";', 6, true, "Closing")), { siteText: ';"', bookCount: 66 });
  assert.equal(crossed.id, "convention.runShape.reordered");
});

test("a mark inside a word describes, searches letters on both sides, and keeps its identity", () => {
  const pattern = {
    glyph: 0x22, channel: "Placement", key: { kind: "Placement", side: "both", class: "Letter" }, usual: { kind: "None" },
    numerator: 13, denominator: 6805, books: 6, shareBp: 19,
  };
  const { id, params, queries } = describe(one, pattern, { siteText: '"', bookCount: 62 });
  assert.equal(id, "convention.placement.inside");
  assert.deepEqual(
    [params.glyph, params.glyphKind, params.digit, params.count, params.total, params.books],
    ['"', "quote", false, 13, 6805, 6],
  );
  assert.deepEqual(queries.map((query) => [query.kind, query.purpose]), [["regex", "this"]]);
  const inside = new RegExp(queries[0].source, queries[0].flags);
  assert.equal(queries[0].source, String.raw`\p{L}"\p{L}`);
  assert.match('akuti m"neneri', inside);
  assert.match('ñ"é', inside);
  assert.doesNotMatch('anati "neneri', inside);
  assert.doesNotMatch('neneri" anati', inside);
  assert.equal(patternIdentity(pattern), "v1:p:Placement:22:both:Letter");
});

test("a hygiene message names the run's first scalar and where it sits", () => {
  const row = (hygiene) => ({
    kind: "Hygiene",
    from: 0,
    to: 0,
    bookIdx: 0,
    hygiene: { oneUnit: true, loneIsSilent: false, saturated: false, ...hygiene },
  });
  const zwnj = describe(
    row({ class: "MisplacedFormat", placement: "BesideSpace", anchor: "AtEnd", run: 1, action: "remove" }),
    undefined,
    { siteText: "ت‌" },
  );
  assert.equal(zwnj.id, "hygiene.format");
  assert.deepEqual(zwnj.params, {
    class: "format",
    run: 1,
    atLeast: false,
    where: "space",
    charName: "zero width non-joiner",
    charCode: "U+200C",
    fix: "remove",
  });
  const conjunct = describe(
    row({ class: "MisplacedFormat", placement: "BesideSpace", anchor: "Neither", run: 1, action: "remove" }),
    undefined,
    { siteText: "क्‌ " },
  );
  assert.equal(conjunct.params.charCode, "U+200C");
  const pair = describe(
    row({ class: "NoBreakSpace", placement: "BetweenLetters", anchor: "Exact", run: 2, loneIsSilent: true, action: "keepOne" }),
    undefined,
    { siteText: "  " },
  );
  assert.deepEqual([pair.params.charName, pair.params.where, pair.params.fix], ["no-break space", "letters", "keepOne"]);
  const lost = describe(
    row({ class: "ReplacementChar", placement: "Other", anchor: "Exact", run: 1, action: null }),
    undefined,
    {},
  );
  assert.deepEqual([lost.id, lost.params.charCode, lost.params.fix], ["hygiene.replacement", "", "none"]);
});

test("describe reaches every catalog id, each from the situation it names", () => {
  const catalog = JSON.parse(readFileSync(new URL("../galley/sous-messages.en.json", import.meta.url), "utf8"));
  const reached = new Set();
  const expect = (id, finding, pattern, context) => {
    const message = describe(finding, pattern, { bookCount: 66, ...context });
    assert.equal(message.id, id);
    const { group, scope } = classify(message);
    assert.ok(GROUPS.includes(group) && group !== "titles" && SCOPES.includes(scope), `${id} → ${group} ${scope}`);
    reached.add(id);
  };
  const row = (hygieneClass, siteText, action = null) => [
    { kind: "Hygiene", from: 0, to: 0, bookIdx: 0, hygiene: { class: hygieneClass, placement: "BesideSpace", anchor: "Exact", run: 1, oneUnit: true, loneIsSilent: false, saturated: false, action } },
    undefined,
    { siteText },
  ];
  expect("hygiene.control", ...row("C0Control", "\u0000", "remove"));
  expect("hygiene.control", ...row("C1Control", "\u0085"));
  expect("hygiene.delete", ...row("Delete", "\u007f", "remove"));
  expect("hygiene.replacement", ...row("ReplacementChar", "�"));
  expect("hygiene.carriageReturn", ...row("StrayCarriageReturn", "\r"));
  expect("hygiene.backslash", ...row("StrandedBackslash", "\\"));
  expect("hygiene.conflict", ...row("ConflictMarker", "<<<<<<< HEAD"));
  expect("hygiene.combiningMark", ...row("FreeCombiningMark", "́"));
  expect("hygiene.format", ...row("MisplacedFormat", "‌", "remove"));
  expect("hygiene.noBreakSpace", ...row("NoBreakSpace", " ", "remove"));
  expect("hygiene.noncharacter", ...row("Noncharacter", "﷐", "remove"));
  expect("hygiene.doubleSpace", ...row("DoubleSpace", "  ", "keepOne"));
  expect("hygiene.doubleSpaceAfterSentence", ...row("DoubleSpaceAfterSentence", "  ", "keepOne"));
  expect("hygiene.digitInWord", ...row("DigitInWord", "3"));
  expect("hygiene.digitBeforeCapital", ...row("DigitBeforeCapital", "7"));
  expect("hygiene.spaceInNumber", ...row("SpaceInNumber", " "));
  expect("hygiene.heldShift", ...row("HeldShift", "YA"));
  expect("hygiene.unclosedBracket", ...row("UnclosedBracket", "("));
  expect("hygiene.unopenedBracket", ...row("UnopenedBracket", ")"));
  expect("hygiene.unidentified", ...row("MisplacedFormat", "", "remove"));
  expect("hygiene.unidentified", ...row("Noncharacter", "", "remove"));

  for (const [kind, id] of [["Missing", "presence.missing"], ["Extra", "presence.extra"], ["Empty", "presence.empty"]]) {
    expect(id, { kind: "Presence", from: 0, to: 0, bookIdx: 0, presence: { kind, keys: 2, saturated: false } });
  }
  expect("sourceCopy", { kind: "SourceCopy", from: 0, to: 0, bookIdx: 0, sourceCopy: { run: 9, eligible: 20, saturated: false } });
  const length = (bookScope) => ({ kind: "LengthProportionality", from: 0, to: 0, bookIdx: 0, digest: { bookScope, projectScope: null } });
  expect("length.long", length(4.2));
  expect("length.short", length(-4.2));

  const conv = (glyph, key, usual, extra = {}) => ({ glyph, channel: key.kind, key, usual, numerator: 3, denominator: 900, books: 2, shareBp: 30, ...extra });
  expect("convention.exactNeighbor", one, pair("Unknown", 0), { siteText: "'." });
  expect("convention.exactNeighbor.alsoReversed", one, pair("Unknown", 974), { siteText: "'." });
  expect("convention.exactNeighbor.swapped", one, pair("Closing", 974), { siteText: "'." });
  expect("convention.pooledNeighbor", one, conv(0x2c, { kind: "PooledNeighbor", pool: "Quote" }, { kind: "None" }), { siteText: ',"' });

  const cluster = (text, count, recurring, facing = null) => ({ text, count, recurring, truncated: false, directionless: facing !== null, facing });
  const shape = (...clusters) => conv(0x3b, { kind: "RunShape", pure: false, bucket: 2 }, { kind: "RunShape", pure: true, bucket: 1, count: 4878 }, { clusters });
  expect("convention.runShape", one, shape(cluster(";:", 2, false)), { siteText: ";:" });
  expect("convention.runShape.reordered", one, shape(cluster(';"', 2, false, "Unknown"), cluster('";', 6, true, "Unknown")), { siteText: ';"' });
  expect("convention.runShape.common", one, shape(cluster(";:", 2, false), cluster(";)", 40, true)), { siteText: ";:" });
  expect("convention.runShape.swapped", one, shape(cluster(";:", 2, false), cluster(":;", 40, true)), { siteText: ";:" });

  const placed = (glyph, side) => conv(glyph, { kind: "Placement", side, class: "Digit" }, { kind: "Placement", class: "Letter", count: 800 });
  expect("convention.placement.follows", one, placed(0x2014, "prev"), { siteText: "—" });
  expect("convention.placement.follows.digit", one, placed(0xffffffff, "prev"), { siteText: "3" });
  expect("convention.placement.precedes", one, placed(0x2014, "next"), { siteText: "—" });
  expect("convention.placement.precedes.digit", one, placed(0xffffffff, "next"), { siteText: "3" });
  expect("convention.placement.inside", one, conv(0x22, { kind: "Placement", side: "both", class: "Letter" }, { kind: "None" }), { siteText: '"' });

  const rare = (lookalike) => conv(0x2019, { kind: "Rarity" }, { kind: "Rarity", glyph: 0x27, count: 6292, lookalike });
  expect("convention.rarity", one, rare(false), { siteText: "’" });
  expect("convention.rarity.lookalike", one, rare(true), { siteText: "’" });

  const casing = conv(0, { kind: "Casing", hash: 1n, form: "Title" }, { kind: "Casing", form: "Lower", count: 6889 });
  expect("convention.casing", one, casing, { siteText: "He" });
  expect("convention.casing.afterMark", one, casing, {
    siteText: "He",
    before: markBefore("them; He", 6),
    snapshot: { terminal: () => ({ cased: 4891, upper: 524 }) },
  });
  expect("convention.wordLength", one, conv(0, { kind: "WordLength", hash: 1n, sigma: 9 }, { kind: "None" }), { siteText: "Mahershalalhashbaz" });
  expect("convention.doubled.bare", one, conv(0, { kind: "Doubled", hash: 1n, separated: false }, { kind: "None" }), { siteText: "a a" });
  expect("convention.doubled.separated", one, conv(0, { kind: "Doubled", hash: 1n, separated: true }, { kind: "None" }), { siteText: "Moses, Moses" });
  expect("convention.letterRun", one, conv(0x6c, { kind: "LetterRun", length: 3 }, { kind: "None" }), { siteText: "joyfullly" });
  expect("convention.sentenceStart", one, conv(0x3f, { kind: "SentenceStart" }, { kind: "None" }), { siteText: "his" });
  for (const [side, id] of [["prev", "convention.bookRate.follows"], ["next", "convention.bookRate.precedes"]]) {
    expect(id, one, conv(0x2014, { kind: "BookRate", side, class: "Digit", book: 1 }, { kind: "BookRate", baselineBp: 0, otherBooks: 30 }));
  }

  const mixed = (placement) => ({
    kind: "MixedQuotes",
    group: "Double",
    placement,
    members: [
      { atoms: [0x22], text: '"', count: 7476, books: [0, 1] },
      { atoms: [0x201d], text: "\u201d", count: 5, books: [1] },
    ],
  });
  assert.equal(describeProject(mixed("Edge"), { bookCount: 66 }).id, "project.mixedQuotes");
  reached.add("project.mixedQuotes");
  const numbers = { kind: "NumberShapes", digits: 4, members: mixed("Edge").members };
  assert.equal(describeProject(numbers, { bookCount: 66 }).id, "project.numberShapes");
  reached.add("project.numberShapes");

  assert.deepEqual([...reached].sort(), Object.keys(catalog).filter((id) => !id.startsWith("group.")).sort());
});

test("every golden finding classifies by its message", () => {
  for (const { snapshot, finding, pattern, siteText } of sites()) {
    const { group, scope } = classify(describe(finding, pattern, { siteText, bookCount: snapshot.length }));
    assert.ok(GROUPS.includes(group) && SCOPES.includes(scope));
  }
  for (const [, snapshot] of publications()) {
    for (const project of snapshot.projects()) assert.equal(classify(describeProject(project, { bookCount: snapshot.length })).scope, "project");
  }
});

test("a finding's group and scope come from its message id, and from its params where the id says no more", () => {
  const message = (id, params = {}) => ({ id, params, queries: [] });
  const of = (id, params) => classify(message(id, params));
  assert.deepEqual(of("convention.placement.follows.digit"), { group: "numbers", scope: "span" });
  assert.deepEqual(of("convention.placement.follows"), { group: "punctuation", scope: "span" });
  assert.deepEqual(of("convention.placement.inside", { digit: true }), { group: "numbers", scope: "span" });
  assert.deepEqual(of("convention.placement.inside", { digit: false }), { group: "punctuation", scope: "span" });
  assert.deepEqual(of("convention.bookRate.follows", { digit: true }), { group: "numbers", scope: "book" });
  assert.deepEqual(of("convention.bookRate.precedes", { digit: false }), { group: "punctuation", scope: "book" });
  assert.deepEqual(of("project.mixedQuotes"), { group: "punctuation", scope: "project" });
  assert.deepEqual(of("project.numberShapes"), { group: "numbers", scope: "project" });
  assert.deepEqual(of("presence.missing"), { group: "verses", scope: "verse" });
  assert.deepEqual(of("length.short"), { group: "completeness", scope: "verse" });
  assert.deepEqual(of("sourceCopy"), { group: "completeness", scope: "verse" });
  assert.deepEqual(of("convention.doubled.separated"), { group: "words", scope: "span" });
  assert.deepEqual(of("hygiene.conflict", { class: "conflict" }), { group: "characters", scope: "span" });
  assert.deepEqual(of("hygiene.spaceInNumber", { class: "spaceInNumber" }), { group: "numbers", scope: "span" });
  assert.deepEqual(of("hygiene.unclosedBracket", { class: "unclosedBracket" }), { group: "punctuation", scope: "span" });
  assert.deepEqual(of("hygiene.heldShift", { class: "heldShift" }), { group: "words", scope: "span" });
  assert.deepEqual(of("hygiene.unidentified", { class: "format" }), { group: "characters", scope: "span" });
});

test("onion's numbering diagnostics and repairs are verses, by chapter or verse, and every other one is usfm", () => {
  const verses = {
    "designator-malformed": "verse",
    "chapter-duplicate": "chapter",
    "chapter-out-of-order": "chapter",
    "chapter-gap": "chapter",
    "verse-duplicate": "verse",
    "verse-out-of-order": "verse",
    "verse-gap": "verse",
    "missing-verse-one": "verse",
    "verse-before-first-chapter": "verse",
    "missing-chapter": "chapter",
    "chapter-without-designator": "chapter",
    "verse-without-designator": "verse",
    "chapter-ends-early": "chapter",
    "verse-beyond-scheme": "verse",
    "designator-glued": "verse",
    "bridge-empty-verses": "verse",
    "dedupe-verse-number": "verse",
  };
  for (const { name } of CODES) {
    const scope = verses[name] ?? (name === "missing-id" || name === "duplicate-id" ? "book" : "span");
    assert.deepEqual(classifyDiagnostic(name), { group: name in verses ? "verses" : "usfm", scope }, name);
  }
  assert.deepEqual(classifyDiagnostic("unknown-marker"), { group: "usfm", scope: "span" });
});

test("an id no record holds throws, naming it", () => {
  assert.throws(() => classify({ id: "convention.unheardOf", params: {}, queries: [] }), /convention\.unheardOf/);
  assert.throws(() => classifyDiagnostic("unheard-of"), /unheard-of/);
});

test("every group's name is a catalog entry", () => {
  const catalog = JSON.parse(readFileSync(new URL("../galley/sous-messages.en.json", import.meta.url), "utf8"));
  assert.deepEqual(GROUPS, ["verses", "usfm", "completeness", "characters", "punctuation", "words", "numbers", "titles"]);
  for (const group of GROUPS) {
    assert.equal(groupMessageId(group), `group.${group}`);
    assert.equal(typeof catalog[groupMessageId(group)]?.headline, "string");
  }
});

test("mixed quotes name the commonest mark against the next, search every other member, and are suppressible by group and placement", () => {
  const project = (placement) => ({
    kind: "MixedQuotes",
    group: "Double",
    placement,
    members: [
      { atoms: [0x22], text: '"', count: 7476, books: [0, 1] },
      { atoms: [0x201d], text: "\u201d", count: 5, books: [3, 40] },
      { atoms: [0x201c], text: "\u201c", count: 3, books: [3] },
    ],
  });
  const books = ["GEN", "EXO", "LEV", "PSA"];
  const edge = describeProject(project("Edge"), { bookCount: 66, bookName: (index) => books[index] ?? `#${index}` });
  assert.deepEqual(edge.params, {
    inWord: false,
    usual: '"', usualKind: "quote", usualName: "quotation mark", usualCode: "U+0022", usualCount: 7476,
    other: "\u201d", otherKind: "quote", otherName: "right double quotation mark", otherCode: "U+201D", otherCount: 5,
    otherBooks: 2, bookTotal: 66, namedBooks: 2, book1: "PSA", book2: "#40", rest: 1,
  });
  assert.deepEqual(edge.queries.map((query) => [query.purpose, query.needle]), [["this", "\u201d"], ["this", "\u201c"], ["others", '"']]);
  const inside = describeProject(project("Inside"), { bookCount: 66 });
  assert.equal(inside.params.inWord, true);
  assert.ok(new RegExp(inside.queries[0].source, "u").test("can\u201dt"));
  assert.ok(!new RegExp(inside.queries[0].source, "u").test("\u201dGo"));
  assert.equal(projectIdentity(project("Edge")), "v1:pq:Double:edge");
  assert.equal(projectIdentity({ ...project("Inside"), group: "Single" }), "v1:pq:Single:inside");
});

test("number shapes show each template as a number, search every other shape whole, and are suppressible by digit count", () => {
  const project = {
    kind: "NumberShapes",
    digits: 4,
    members: [
      { atoms: [], text: "9,999", count: 63, books: [0, 1] },
      { atoms: [], text: "9999", count: 4, books: [3, 40] },
      { atoms: [], text: "9.999", count: 1, books: [3] },
    ],
  };
  const books = ["GEN", "EXO", "LEV", "NUM"];
  const message = describeProject(project, { bookCount: 66, bookName: (index) => books[index] ?? `#${index}` });
  assert.equal(message.id, "project.numberShapes");
  assert.deepEqual(message.params, {
    digits: 4, usual: "1,234", usualCount: 63, other: "1234", otherCount: 4,
    otherBooks: 2, bookTotal: 66, namedBooks: 2, book1: "NUM", book2: "#40", rest: 1,
  });
  const [bare, dotted, grouped] = message.queries.map((query) => new RegExp(query.source, "gu"));
  const text = "5000 men, 12,000 more, 4.500 sheep, 3:16, 1-2000 and 10000";
  assert.deepEqual(text.match(bare), ["5000", "2000"]);
  assert.deepEqual(text.match(dotted), ["4.500"]);
  assert.deepEqual(text.match(grouped), null);
  assert.deepEqual(message.queries.map((query) => query.purpose), ["this", "this", "others"]);
  const padded = describeProject({ kind: "NumberShapes", digits: 3, members: [
    { atoms: [], text: "999", count: 190, books: [0] }, { atoms: [], text: "099", count: 4, books: [0] },
  ] }, { bookCount: 1 });
  assert.equal(padded.params.other, "012");
  assert.deepEqual("070 and 1070, 100".match(new RegExp(padded.queries[0].source, "gu")), ["070"]);
  assert.equal(projectIdentity(project), "v1:pn:4");
});
