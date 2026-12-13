#!/usr/bin/env node
// node galley/tests/messages_goldens.mjs
//
// Writes galley/tests/goldens/messages/*.jsonl from the TypeScript message
// layer over galley's node package (build it first:
// `cd galley && wasm-pack build --target nodejs --release --out-dir pkg-node -- --features wasm`).
// galley/tests/messages_goldens.rs reproduces every line with sous_core::messages.
// The line shapes and the verse and ordinal rule are that file's module doc.
import { readFileSync, readdirSync, writeFileSync, mkdirSync } from "node:fs";
import { join, resolve } from "node:path";

const here = import.meta.dirname;
const root = resolve(here, "../..");
const out = join(here, "goldens/messages");
mkdirSync(out, { recursive: true });

const { Galley } = (await import(join(root, "galley/pkg-node/usfm_galley.js"))).default;
const { FindingsSnapshot } = await import(join(root, "galley/sous-reader.ts"));
const { describe, describeProject, markBefore, booksByPattern } = await import(join(root, "galley/sous-messages.ts"));
const { classify, classifyDiagnostic } = await import(join(root, "galley/sous-groups.ts"));
const identity = await import(join(root, "galley/sous-identity.ts"));
const { CODES } = await import(join(root, "onion-wasm/reader.ts"));

const numbers = new Set();

/** The run after a marker's space, up to a space, a line end, a tab or a backslash. */
const runAfter = (text, at) => {
  let end = at;
  while (end < text.length && !" \n\t\\".includes(text[end])) end += 1;
  return text.slice(at, end);
};

/** `KEY c:v` of the last `\c ` and `\v ` before `at`, the verse's start, and
 * the site's ordinal from there. */
const siteOf = (key, text, at, siteText) => {
  const head = text.slice(0, at);
  const c = head.lastIndexOf("\\c ");
  const v = head.lastIndexOf("\\v ");
  const chapter = c < 0 ? "0" : runAfter(text, c + 3);
  const verse = v < 0 || v < c ? "0" : runAfter(text, v + 3);
  const start = Math.max(c, v, 0);
  const ordinal = identity.ordinalOf(text.slice(start), siteText, at - start);
  return { verseRef: `${key} ${chapter}:${verse}`, siteText, ordinal };
};

const collect = (message) => {
  for (const value of Object.values(message.params)) {
    if (typeof value === "number") numbers.add(value);
  }
};

/** One publication's lines: every finding, every project finding, every hygiene group. */
const publication = (bytes, texts) => {
  const snapshot = FindingsSnapshot.open(bytes);
  const patternBooks = booksByPattern(snapshot);
  const key = (index) => snapshot.book(index).key;
  const lines = [];
  for (let index = 0; index < snapshot.length; index++) {
    const book = snapshot.book(index);
    const text = texts.get(book.id);
    for (let row = 0; row < book.count; row++) {
      const finding = book.at(row);
      const pattern = finding.kind === "Convention" ? snapshot.pattern(finding.convention.pattern) : undefined;
      const siteText = text.slice(finding.from, finding.to);
      const full = {
        siteText,
        bookCount: snapshot.length,
        bookName: key,
        patternBooks,
        before: markBefore(text, finding.from),
        snapshot,
      };
      const message = describe(finding, pattern, full);
      const bare = describe(finding, pattern, { siteText, bookCount: snapshot.length });
      collect(message);
      collect(bare);
      const site = siteOf(book.key, text, finding.from, siteText);
      const line = {
        kind: "finding",
        book: book.id,
        row,
        from: finding.from,
        to: finding.to,
        message,
        group: classify(message),
        identity: identity.identityOf(finding, pattern, { ...site, bookKey: key }),
        site: identity.siteIdentityOf(site),
        pattern: pattern === undefined ? null : identity.patternIdentity(pattern, { bookKey: key }),
        subject: identity.hygieneSubjectIdentity(finding, siteText) ?? null,
      };
      if (JSON.stringify(bare) !== JSON.stringify(message)) line.bare = bare;
      lines.push(line);
    }
  }
  snapshot.projects().forEach((project, index) => {
    const message = describeProject(project, { bookCount: snapshot.length, bookName: key });
    const bare = describeProject(project, { bookCount: snapshot.length });
    collect(message);
    collect(bare);
    const line = { kind: "project", index, message, group: classify(message), identity: identity.projectIdentity(project) };
    if (JSON.stringify(bare) !== JSON.stringify(message)) line.bare = bare;
    lines.push(line);
  });
  for (const scope of ["book", "project"]) {
    for (const group of snapshot.hygieneGroups({ scope })) {
      lines.push({ kind: "hygieneGroup", scope, ...group.key, rows: group.rows(), fix: group.fix() });
    }
  }
  return lines;
};

const write = (name, lines) => {
  writeFileSync(join(out, `${name}.jsonl`), lines.map((line) => JSON.stringify(line)).join("\n") + "\n");
  console.log(`${name}: ${lines.length} lines`);
};

/** Registers each `[id, text]` on `galley` and remembers the text. */
const register = (galley, texts, books, reference = false) => {
  for (const [id, text] of books) {
    if (reference) galley.updateReference(id, text);
    else galley.update(id, text);
    if (!reference) texts.set(id, text);
  }
};

// The five sous fixtures, as galley/tests/sous_goldens.rs registers them.
{
  const fixture = (name) => readFileSync(join(here, "fixtures/sous", name), "utf8");
  const galley = new Galley();
  const texts = new Map();
  register(galley, texts, [
    ["books/GEN.usfm", fixture("GEN.usfm")],
    ["books/RUT.usfm", fixture("RUT.usfm")],
    ["books/JON.usfm", fixture("JON.usfm")],
  ]);
  const references = [
    ["ref/RUT.usfm", fixture("ref/RUT.usfm")],
    ["ref/JON.usfm", fixture("ref/JON.usfm")],
  ];
  register(galley, texts, references, true);
  write("fixtures-cold", publication(galley.publish(), texts));
  register(galley, texts, [["books/GEN.usfm", fixture("GEN-edited.usfm")]]);
  write("fixtures-edit", publication(galley.publish(), texts));
  const settings = galley.config();
  settings.casing = false;
  settings.sentence_start_upper_bp = 9990;
  settings.z_short = 2.0;
  settings.source_copy = true;
  galley.setConfig(settings);
  galley.publish();
  register(galley, texts, references, true);
  write("fixtures-knobs", publication(galley.publish(), texts));
}

// One hand-made book holding a hygiene oddity per verse.
{
  const galley = new Galley();
  const texts = new Map();
  register(galley, texts, [["SHP.usfm", readFileSync(join(here, "fixtures/messages/SHP.usfm"), "utf8")]]);
  write("shapes", publication(galley.publish(), texts));
}

// en_ulb, all 66 books, under their file names.
{
  const dir = join(root, "testData/exampleCorpora/en_ulb");
  const files = readdirSync(dir).filter((name) => name.endsWith(".usfm")).sort();
  if (files.length !== 66) throw new Error(`${dir} holds ${files.length} books`);
  const galley = new Galley();
  const texts = new Map();
  register(galley, texts, files.map((name) => [name, readFileSync(join(dir, name), "utf8")]));
  write("en_ulb", publication(galley.publish(), texts));
}

// corpora/amh.txt, Ethiopic script, as USFM: one book per run of its key.
{
  const books = [];
  for (const line of readFileSync(join(root, "corpora/amh.txt"), "utf8").split("\n")) {
    if (line === "") continue;
    const [ref, text] = line.split("\t");
    const [key, cv] = ref.split(" ");
    const [chapter, verse] = cv.split(":");
    let book = books.at(-1);
    if (book === undefined || book.key !== key) {
      book = { key, text: `\\id ${key}\n`, chapter: null };
      books.push(book);
    }
    if (book.chapter !== chapter) {
      book.text += `\\c ${chapter}\n\\p\n`;
      book.chapter = chapter;
    }
    book.text += `\\v ${verse} ${text}\n`;
  }
  if (books.length !== 27) throw new Error(`amh.txt holds ${books.length} books`);
  const galley = new Galley();
  const texts = new Map();
  register(galley, texts, books.map((book) => [`${book.key}.usfm`, book.text]));
  write("amh", publication(galley.publish(), texts));
}

// Fixed inputs: what no publication above reaches, and every number a
// message carried, formatted by this runtime's Intl.
{
  const lines = [];
  const call = (fn, args, value) => lines.push({ kind: "call", fn, args, value: value ?? null });
  for (const [text, at] of [
    ["them; He", 6],
    ['said, "Name', 7],
    ["forever.) to", 10],
    ["one. (Two", 6],
    ['said "Go', 6],
    ["he said, « Go", 12],
    ["\u{1F600}; x", 4],
    ["é x", 3],
    ["፣ ቃል", 2],
    ["", 0],
  ]) {
    call("markBefore", [text, at], markBefore(text, at));
  }
  for (const [verse, site, at] of [
    ["a a, a", "a", 0],
    ["a a, a", "a", 5],
    ["aaa", "aa", 1],
    ["\u{1F600}x\u{1F600}x", "\u{1F600}x", 3],
    ["abc", "", 2],
  ]) {
    call("ordinalOf", [verse, site, at], identity.ordinalOf(verse, site, at));
  }
  for (const [name, site] of [
    ["unknown-marker", { verseRef: "GEN 1:1", siteText: "\\zqq", ordinal: 1 }],
    ["attr-unknown-name", { verseRef: "GEN 1:2", siteText: '|nope="a:b"', ordinal: 0 }],
    ["verse-gap", { verseRef: "MAT 5:3%", siteText: "\\v 5\u0001", ordinal: 2 }],
  ]) {
    call("diagnosticIdentityOf", [name, site], identity.diagnosticIdentityOf(name, site));
  }
  for (const args of [
    ["unknown-marker", "\\zqq"],
    ["unknown-marker", "\\+zqq*"],
    ["unknown-marker", "\\+"],
    ["unknown-marker", "\\ x"],
    ["deprecated-marker", "\\pro "],
    ["attr-unknown-name", '|nope="x"', "\\w"],
    ["attr-unknown-name", '|lemma="x" gloss="y"', "\\w"],
    ["attr-unknown-name", "| bare", "\\add"],
    ["attr-unknown-name", '|x-a="1" b = "a:b"', "\\w"],
    ["attr-unknown-name", '|a="unclosed b=', "\\w"],
    ["attr-unknown-name", '|nope="x"'],
    ["verse-gap", "\\v 3"],
  ]) {
    call("diagnosticSubjectIdentity", args, identity.diagnosticSubjectIdentity(...args));
  }
  for (const { name } of CODES) call("classifyDiagnostic", [name], classifyDiagnostic(name));
  const styles = [
    ["number", {}],
    ["percent", { style: "percent" }],
    ["::percent .#", { style: "percent", maximumFractionDigits: 1 }],
    ["::.#", { maximumFractionDigits: 1 }],
  ];
  const extra = [0, 1, 1.005, 0.005, 0.0123, 0.9999, 999.9996, 1234567, 2.5, 0.25, 3.45703125, 1e21, 4e-7];
  const plural = new Intl.PluralRules("en");
  for (const value of [...new Set([...numbers, ...extra])].sort((a, b) => a - b)) {
    const formatted = Object.fromEntries(styles.map(([name, options]) => [name, new Intl.NumberFormat("en-US", options).format(value)]));
    lines.push({ kind: "number", value, string: String(value), plural: plural.select(value), formatted });
  }
  write("cases", lines);
}
