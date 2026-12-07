import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  DIRECTORY_ENTRY_BYTES,
  FindingsSnapshot,
  FindingsSnapshotError,
  HEADER_BOOK_COUNT_OFFSET,
  CLUSTER_COUNT_OFFSET,
  CLUSTER_ENTRY_BYTES,
  CLUSTER_FLAGS_OFFSET,
  CLUSTER_PATTERN_OFFSET,
  HEADER_BYTES,
  HEADER_CLUSTER_OFFSET_OFFSET,
  HEADER_MAGIC_OFFSET,
  HEADER_TERMINAL_COUNT_OFFSET,
  HEADER_TERMINAL_OFFSET_OFFSET,
  HEADER_PROJECT_OFFSET_OFFSET,
  HEADER_PATTERN_OFFSET_OFFSET,
  HEADER_RECORD_LEN_OFFSET,
  HEADER_VERSION_OFFSET,
  MAGIC,
  FORMAT_VERSION,
  PATTERN_OTHER_COUNT_OFFSET,
  PATTERN_ROW_LEN,
  PATTERN_USUAL_COUNT_OFFSET,
  PATTERN_USUAL_OFFSET,
  POOLS,
  PROJECT_ENTRY_BYTES,
  PROJECT_KEY_OFFSET,
  PROJECT_MEMBER_BYTES,
  PROJECT_MEMBER_OCCURRENCES_OFFSET,
  RECORD_LEN,
  TERMINAL_CASED_OFFSET,
  TERMINAL_CONTEXT_OFFSET,
  TERMINAL_ENTRY_BYTES,
  TERMINAL_GLYPH_OFFSET,
  TERMINAL_UPPER_OFFSET,
} from "./reader.ts";

function hexFixture(name) {
  return Uint8Array.from(
    readFileSync(new URL(`./testdata/${name}`, import.meta.url), "utf8")
      .trim()
      .split(/\s+/)
      .map((value) => Number.parseInt(value, 16)),
  );
}

function fixture() {
  return hexFixture("corpus_v5.hex");
}

// One book under "books/mrk.usfm": the header, one directory row, a 16-byte
// id table, then the pattern table, then the records.
const FIRST_RECORD = HEADER_BYTES + DIRECTORY_ENTRY_BYTES + 16;
// Two four-atom clusters sit between the pattern table and the records.
const FIRST_CLUSTER = FIRST_RECORD + 12 * PATTERN_ROW_LEN;
// Then three terminal entries.
const FIRST_TERMINAL = FIRST_CLUSTER + 2 * (CLUSTER_ENTRY_BYTES + 4 * 4);
// Then two project entries, each member in one book padded to four bytes:
// three quote marks, the second two atoms long, and three number templates
// of five, four and five atoms.
const FIRST_PROJECT = FIRST_TERMINAL + 3 * TERMINAL_ENTRY_BYTES;
const SECOND_PROJECT = FIRST_PROJECT + PROJECT_ENTRY_BYTES + 3 * (PROJECT_MEMBER_BYTES + 4 + 4) + 4;
const FIRST_MIXED_RECORD = SECOND_PROJECT + PROJECT_ENTRY_BYTES + 3 * (PROJECT_MEMBER_BYTES + 4) + 4 * 14;

function expectOpenFailure(bytes) {
  assert.throws(() => FindingsSnapshot.open(bytes), FindingsSnapshotError);
}

test("opens the shared golden buffer and lazily decodes a typed row", () => {
  const bytes = fixture();
  const snapshot = FindingsSnapshot.open(bytes);
  assert.deepEqual([...snapshot.snapshotId], [...Array(16).keys()]);
  assert.equal(snapshot.coordinateSpace, "utf8");
  assert.equal(snapshot.length, 1);

  const mark = snapshot.book("MRK");
  assert.equal(mark.index, 0);
  assert.equal(mark.length, 1);
  assert.equal(mark.publishedLength, 0x200);
  assert.equal(mark.count, 1);
  assert.deepEqual(mark.at(0), {
    kind: "LengthProportionality",
    from: 0x10,
    to: 0x12,
    bookIdx: 0,
    digest: {
      bookScope: 1.5,
      projectScope: -1.5,
      saturated: true,
    },
  });
  assert.equal(snapshot.book(0).key, "MRK");
  assert.equal(snapshot.book("GEN"), undefined);
  assert.equal(mark.id, "books/mrk.usfm");
});

test("seeks by host id through the string table", () => {
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_utf16.hex"));
  assert.deepEqual(
    [snapshot.book(0).id, snapshot.book(1).id],
    ["books/mrk.usfm", "books/gen.usfm"],
  );
  assert.equal(snapshot.bookById("books/gen.usfm").index, 1);
  assert.equal(snapshot.bookById("books/nowhere.usfm"), undefined);

  const genesis = snapshot.findingsFor("books/gen.usfm");
  assert.equal(genesis.length, 1);
  assert.deepEqual(genesis[0], {
    kind: "LengthProportionality",
    from: 28,
    to: 37,
    bookIdx: 1,
    digest: { bookScope: -0.25, projectScope: null, saturated: false },
  });
  assert.equal(snapshot.findingsFor("books/mrk.usfm").length, 2);
  assert.deepEqual(snapshot.findingsFor("books/nowhere.usfm"), []);
});

test("decodes the galley-published UTF-16 golden with rebased spans", () => {
  // Produced by galley::sous::publish_onion_findings: caller order MRK before
  // GEN, a split-mask bounding span, an astral span, and a plain ASCII span.
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_utf16.hex"));
  assert.equal(snapshot.coordinateSpace, "utf16");
  assert.deepEqual([...snapshot.snapshotId], [...Array(16).keys()]);
  assert.equal(snapshot.length, 2);

  const mark = snapshot.book("MRK");
  assert.equal(mark.index, 0, "caller order wins over canonical order");
  assert.equal(mark.publishedLength, 92);
  assert.equal(mark.count, 2);
  assert.deepEqual(mark.at(0), {
    kind: "LengthProportionality",
    from: 21,
    to: 50,
    bookIdx: 0,
    digest: { bookScope: 1.5, projectScope: -1.5, saturated: true },
  });
  assert.deepEqual(mark.at(1), {
    kind: "LengthProportionality",
    from: 88,
    to: 91,
    bookIdx: 0,
    digest: { bookScope: null, projectScope: 0.5, saturated: false },
  });

  const genesis = snapshot.book("GEN");
  assert.equal(genesis.index, 1);
  assert.equal(genesis.publishedLength, 39);
  assert.deepEqual(genesis.at(0), {
    kind: "LengthProportionality",
    from: 28,
    to: 37,
    bookIdx: 1,
    digest: { bookScope: -0.25, projectScope: null, saturated: false },
  });
});

test("decodes mixed proportionality, hygiene, presence, and source-copy rows, saturation included", () => {
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_hygiene.hex"));
  const mark = snapshot.book("MRK");
  assert.equal(mark.count, 8);
  assert.deepEqual(mark.at(0), {
    kind: "Hygiene",
    from: 3,
    to: 6,
    bookIdx: 0,
    hygiene: {
      class: "C0Control",
      placement: "BetweenLetters",
      anchor: "Exact",
      oneUnit: true,
      loneIsSilent: false,
      action: "remove",
      run: 3,
      saturated: false,
    },
  });
  assert.deepEqual(mark.at(1), {
    kind: "LengthProportionality",
    from: 0x10,
    to: 0x12,
    bookIdx: 0,
    digest: { bookScope: 1.5, projectScope: null, saturated: false },
  });
  assert.deepEqual(mark.at(2), {
    kind: "Hygiene",
    from: 0x40,
    to: 0xa0,
    bookIdx: 0,
    hygiene: {
      class: "Delete",
      placement: "Alone",
      anchor: "AtEnd",
      oneUnit: false,
      loneIsSilent: true,
      action: "remove",
      run: 0x7fff,
      saturated: true,
    },
  });
  // The widened reasons lane: bit 9 rides the i16 the u8 half could not hold.
  assert.deepEqual(mark.at(3), {
    kind: "Convention",
    from: 0xb0,
    to: 0xb8,
    bookIdx: 0,
    convention: { pattern: 7, reasons: ["DoubledSeparated"] },
  });
  // Bit 10, the letter-run row: the span is the word the run sits inside.
  assert.deepEqual(mark.at(4), {
    kind: "Convention",
    from: 0xc0,
    to: 0xc5,
    bookIdx: 0,
    convention: { pattern: 8, reasons: ["LetterRun"] },
  });
  // Bit 11, the sentence-start row: the span is the word after the glyph.
  assert.deepEqual(mark.at(5), {
    kind: "Convention",
    from: 0xd0,
    to: 0xd3,
    bookIdx: 0,
    convention: { pattern: 9, reasons: ["SentenceStart"] },
  });
  // A whole absent chapter: one row of thirty keys, zero-length at the point
  // they would be inserted.
  assert.deepEqual(mark.at(6), {
    kind: "Presence",
    from: 0xe0,
    to: 0xe0,
    bookIdx: 0,
    presence: { kind: "Missing", keys: 30, saturated: false },
  });
  // Four consecutive words of a fourteen-word verse, all held by the paired
  // source verse.
  assert.deepEqual(mark.at(7), {
    kind: "SourceCopy",
    from: 0xf0,
    to: 0xfc,
    bookIdx: 0,
    sourceCopy: { run: 4, eligible: 14, saturated: false },
  });

  const COPY_RECORD = FIRST_MIXED_RECORD + 7 * RECORD_LEN;
  const zeroRunLength = hexFixture("corpus_v5_hygiene.hex");
  zeroRunLength[COPY_RECORD + 12] = 0;
  assert.throws(() => FindingsSnapshot.open(zeroRunLength).book(0).at(7), FindingsSnapshotError);
  const runPastTheUnit = hexFixture("corpus_v5_hygiene.hex");
  runPastTheUnit[COPY_RECORD + 14] = 1;
  assert.throws(() => FindingsSnapshot.open(runPastTheUnit).book(0).at(7), FindingsSnapshotError);
  const copySaturation = hexFixture("corpus_v5_hygiene.hex");
  copySaturation[COPY_RECORD + 11] = 1;
  assert.throws(() => FindingsSnapshot.open(copySaturation).book(0).at(7), FindingsSnapshotError);

  const PRESENCE_RECORD = FIRST_MIXED_RECORD + 6 * RECORD_LEN;
  const badKind = hexFixture("corpus_v5_hygiene.hex");
  badKind[PRESENCE_RECORD + 12] = 3;
  assert.throws(() => FindingsSnapshot.open(badKind).book(0).at(6), FindingsSnapshotError);
  const zeroKeys = hexFixture("corpus_v5_hygiene.hex");
  zeroKeys[PRESENCE_RECORD + 14] = 0;
  assert.throws(() => FindingsSnapshot.open(zeroKeys).book(0).at(6), FindingsSnapshotError);

  const badClass = hexFixture("corpus_v5_hygiene.hex");
  badClass[FIRST_MIXED_RECORD + 12] = 19;
  assert.throws(() => FindingsSnapshot.open(badClass).book(0).at(0), FindingsSnapshotError);
  const noPlacement = hexFixture("corpus_v5_hygiene.hex");
  noPlacement[FIRST_MIXED_RECORD + 13] = 6;
  assert.throws(() => FindingsSnapshot.open(noPlacement).book(0).at(0), /unknown hygiene site byte 0x06/);
  const topBit = hexFixture("corpus_v5_hygiene.hex");
  topBit[FIRST_MIXED_RECORD + 13] |= 0x80;
  assert.throws(() => FindingsSnapshot.open(topBit).book(0).at(0), /unknown hygiene site byte/);
  const zeroRun = hexFixture("corpus_v5_hygiene.hex");
  zeroRun[FIRST_MIXED_RECORD + 14] = 0;
  assert.throws(() => FindingsSnapshot.open(zeroRun).book(0).at(0), FindingsSnapshotError);
  const falseSaturation = hexFixture("corpus_v5_hygiene.hex");
  falseSaturation[FIRST_MIXED_RECORD + 11] = 1;
  assert.throws(() => FindingsSnapshot.open(falseSaturation).book(0).at(0), FindingsSnapshotError);
});

test("decodes the project section: each member's text, count and books", () => {
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_hygiene.hex"));
  assert.deepEqual(snapshot.projects(), [
    {
      kind: "MixedQuotes",
      group: "Double",
      placement: "Edge",
      members: [
        { atoms: [0x22], text: '"', count: 6032, books: [0] },
        { atoms: [0x27, 0x27], text: "''", count: 2527, books: [0] },
        { atoms: [0x201c], text: "\u201c", count: 1284, books: [0] },
      ],
    },
    {
      kind: "NumberShapes",
      digits: 4,
      members: [
        { atoms: [0x39, 0x2c, 0x39, 0x39, 0x39], text: "9,999", count: 63, books: [0] },
        { atoms: [0x39, 0x39, 0x39, 0x39], text: "9999", count: 4, books: [0] },
        { atoms: [0x39, 0x2e, 0x39, 0x39, 0x39], text: "9.999", count: 1, books: [0] },
      ],
    },
  ]);
  const torn = (at, byte) => {
    const bytes = hexFixture("corpus_v5_hygiene.hex");
    bytes[at] = byte;
    return () => FindingsSnapshot.open(bytes);
  };
  assert.throws(torn(FIRST_PROJECT + PROJECT_KEY_OFFSET, 0x21), /project entry 0 has an invalid key/);
  const second = FIRST_PROJECT + PROJECT_ENTRY_BYTES + PROJECT_MEMBER_BYTES + 4 + 4;
  assert.throws(torn(second + PROJECT_MEMBER_OCCURRENCES_OFFSET + 2, 1), /project entry 0 has an invalid order/);
  assert.throws(torn(second + PROJECT_MEMBER_BYTES + 8, 1), /project entry 0 has an invalid books/);
  assert.throws(torn(SECOND_PROJECT + PROJECT_KEY_OFFSET, 1), /project entry 1 has an invalid key/);
  assert.throws(torn(SECOND_PROJECT + PROJECT_KEY_OFFSET, 5), /project entry 1 has an invalid atoms/);
  const comma = SECOND_PROJECT + PROJECT_ENTRY_BYTES + PROJECT_MEMBER_BYTES + 4;
  assert.throws(torn(comma, 0x2d), /project entry 1 has an invalid atoms/);
  assert.throws(torn(comma, 0x30), /project entry 1 has an invalid atoms/);
});

test("decodes the pattern table the judge published", () => {
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_hygiene.hex"));
  assert.equal(snapshot.patternCount, 12);
  assert.deepEqual(snapshot.patterns(), [
    {
      glyph: 0x60,
      channel: "Rarity",
      key: { kind: "Rarity" },
      band: null,
      numerator: 1,
      denominator: 48213,
      shareBp: 0,
      books: 1,
      usual: { kind: "Rarity", glyph: 0x27, count: 1378, lookalike: true },
    },
    {
      glyph: 0x3f,
      channel: "ExactNeighbor",
      key: { kind: "ExactNeighbor", neighbor: 0x2e, directionless: false },
      band: 2,
      numerator: 3,
      denominator: 403,
      shareBp: 74,
      books: 1,
      usual: { kind: "ExactNeighbor", neighbor: 0x22, count: 380, reversed: 2, facing: null },
    },
    {
      glyph: 0x3f,
      channel: "PooledNeighbor",
      key: { kind: "PooledNeighbor", pool: "Quote" },
      band: 2,
      numerator: 5,
      denominator: 403,
      shareBp: 124,
      books: 1,
      usual: { kind: "None" },
    },
    {
      glyph: 0x2c,
      channel: "RunShape",
      key: { kind: "RunShape", pure: false, bucket: 4 },
      band: 2,
      numerator: 1,
      denominator: 601,
      shareBp: 16,
      books: 1,
      usual: { kind: "RunShape", pure: true, bucket: 1, count: 598 },
      clusters: [
        { text: ",'\"'", count: 7, recurring: true, truncated: false, directionless: true, facing: "Closing" },
        { text: ",..,", count: 1, recurring: false, truncated: false, directionless: false, facing: null },
      ],
    },
    {
      glyph: 0xffffffff,
      channel: "Placement",
      key: { kind: "Placement", side: "next", class: "Letter" },
      band: 3,
      numerator: 12,
      denominator: 9812,
      shareBp: 12,
      books: 1,
      usual: { kind: "Placement", class: "Space", count: 9700 },
    },
    {
      // Bytes 0..8 are the word hash, so this row names no glyph.
      glyph: 0,
      channel: "Casing",
      key: { kind: "Casing", hash: 0x0123456789abcdefn, form: "Upper" },
      band: 1,
      numerator: 2,
      denominator: 40,
      shareBp: 500,
      books: 1,
      usual: { kind: "Casing", form: "Lower", count: 38 },
    },
    {
      // The other word channel: the same hash lanes, a sigma key byte.
      glyph: 0,
      channel: "WordLength",
      key: { kind: "WordLength", hash: 0x0123456789abcdefn, sigma: 5 },
      band: 4,
      numerator: 7,
      denominator: 128000,
      shareBp: 0,
      books: 1,
      usual: { kind: "None" },
    },
    {
      // The third word channel: the same hash lanes, a key byte of 0 or 1.
      glyph: 0,
      channel: "Doubled",
      key: { kind: "Doubled", hash: 0x0123456789abcdefn, separated: true },
      band: 3,
      numerator: 1,
      denominator: 9000,
      shareBp: 1,
      books: 1,
      usual: { kind: "None" },
    },
    {
      // Not a word channel: the letter rides the glyph field, and the key
      // byte is the run length.
      glyph: 0x65,
      channel: "LetterRun",
      key: { kind: "LetterRun", length: 3 },
      band: 3,
      numerator: 1,
      denominator: 4000,
      shareBp: 2,
      books: 1,
      usual: { kind: "None" },
    },
    {
      // The glyph is the whole key, so the key byte is zero like Rarity's —
      // and unlike Rarity's the row carries a band.
      glyph: 0x2e,
      channel: "SentenceStart",
      key: { kind: "SentenceStart" },
      band: 4,
      numerator: 6,
      denominator: 33338,
      shareBp: 1,
      books: 1,
      usual: { kind: "None" },
    },
    {
      glyph: 0x2c,
      channel: "BookRate",
      key: { kind: "BookRate", side: "prev", class: "Space", book: 0 },
      band: null,
      numerator: 1183,
      denominator: 1526,
      shareBp: 7752,
      books: 1,
      usual: { kind: "BookRate", baselineBp: 30, otherBooks: 42 },
    },
    {
      glyph: 0x22,
      channel: "Placement",
      key: { kind: "Placement", side: "both", class: "Letter" },
      band: 3,
      numerator: 13,
      denominator: 6805,
      shareBp: 19,
      books: 1,
      usual: { kind: "None" },
    },
  ]);
  assert.throws(() => snapshot.pattern(12), FindingsSnapshotError);

  // Every field the reader refuses, one at a time.
  const start = FIRST_RECORD;
  for (const [offset, byte] of [
    [11, 2],   // flags: past the lookalike bit
    [23, 1],   // facing: on a Rarity row
    [8, 11],   // channel: past the table
    [10, 0],   // band: a step on a Rarity row
    [9, 1],    // key: a nonzero key on a Rarity row
    [22, 2],   // books: past the snapshot's book count
    [22, 0],   // books: none, on a row with a numerator
  ]) {
    const torn = hexFixture("corpus_v5_hygiene.hex");
    torn[start + offset] = byte;
    expectOpenFailure(torn);
  }
  // The lookalike flag belongs to a Rarity row, and to one that names a usual.
  const flaggedNeighbor = hexFixture("corpus_v5_hygiene.hex");
  flaggedNeighbor[start + PATTERN_ROW_LEN + 11] = 1;
  expectOpenFailure(flaggedNeighbor);
  const flaggedNone = hexFixture("corpus_v5_hygiene.hex");
  new DataView(flaggedNone.buffer).setUint32(start + PATTERN_USUAL_OFFSET, 0, true);
  new DataView(flaggedNone.buffer).setUint32(start + PATTERN_USUAL_COUNT_OFFSET, 0, true);
  expectOpenFailure(flaggedNone);
  // A facing belongs to a pair holding a directionless quote, and stays in
  // its table.
  for (const byte of [1, 5]) {
    const faced = hexFixture("corpus_v5_hygiene.hex");
    faced[start + PATTERN_ROW_LEN + 23] = byte;
    expectOpenFailure(faced);
  }
  // Both sides at once is a Placement key of class Letter with no usual, and
  // never a BookRate key.
  for (const [row, byte] of [[11, 0x21], [11, 0x30], [10, 0x20]]) {
    const torn = hexFixture("corpus_v5_hygiene.hex");
    torn[start + row * PATTERN_ROW_LEN + 9] = byte;
    expectOpenFailure(torn);
  }
  const usualInside = hexFixture("corpus_v5_hygiene.hex");
  new DataView(usualInside.buffer).setUint32(start + 11 * PATTERN_ROW_LEN + PATTERN_USUAL_COUNT_OFFSET, 1, true);
  expectOpenFailure(usualInside);
  // Channel 1 is a live channel; its key byte is a POOLS index.
  const badPool = hexFixture("corpus_v5_hygiene.hex");
  badPool[start + 2 * PATTERN_ROW_LEN + 9] = POOLS.length;
  expectOpenFailure(badPool);

  // The usual lanes: a lane the channel does not use, then a value outside
  // its channel's domain.
  for (const [row, offset, value] of [
    [2, PATTERN_USUAL_OFFSET, 1],         // PooledNeighbor uses no lane
    [2, PATTERN_OTHER_COUNT_OFFSET, 1],
    [4, PATTERN_OTHER_COUNT_OFFSET, 1],   // Placement's reversed lane
    [4, PATTERN_USUAL_OFFSET, 4],         // Edge is never usual
    [3, PATTERN_USUAL_OFFSET, 0x10],      // a run shape of length 0
    [0, PATTERN_USUAL_OFFSET, 0x60],      // a rarity usual as itself
    [0, PATTERN_USUAL_OFFSET, 0],         // "none", with a count
    [5, PATTERN_USUAL_OFFSET, 4],         // Uncased
    [10, PATTERN_OTHER_COUNT_OFFSET, 1],  // a BookRate book past the snapshot
    [10, PATTERN_USUAL_OFFSET, 10001],    // a baseline over 100%
    [10, PATTERN_USUAL_COUNT_OFFSET, 2],  // under three other books
  ]) {
    const torn = hexFixture("corpus_v5_hygiene.hex");
    new DataView(torn.buffer).setUint32(start + row * PATTERN_ROW_LEN + offset, value, true);
    expectOpenFailure(torn);
  }

  const moved = hexFixture("corpus_v5_hygiene.hex");
  moved[HEADER_PATTERN_OFFSET_OFFSET] = 0xff;
  expectOpenFailure(moved);
});

test("lists a RunShape row's clusters and refuses one the encoder cannot write", () => {
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_hygiene.hex"));
  assert.equal(snapshot.pattern(3).clusters.length, 2);
  assert.equal(snapshot.pattern(4).clusters, undefined, "clusters ride RunShape rows only");

  const second = FIRST_CLUSTER + CLUSTER_ENTRY_BYTES + 4 * 4;
  for (const [at, byte] of [
    [FIRST_CLUSTER + CLUSTER_PATTERN_OFFSET, 4],    // a Placement row
    [FIRST_CLUSTER + CLUSTER_PATTERN_OFFSET, 12],   // past the table
    [FIRST_CLUSTER + CLUSTER_FLAGS_OFFSET, 4],      // an unknown flag
    [FIRST_CLUSTER + CLUSTER_FLAGS_OFFSET, 3],      // truncated, with four atoms
    [FIRST_CLUSTER + CLUSTER_FLAGS_OFFSET, 0x51],   // a facing past the table
    [FIRST_CLUSTER + CLUSTER_FLAGS_OFFSET, 1],      // a quoted run with no facing
    [second + CLUSTER_FLAGS_OFFSET, 0x10],          // an unquoted run with one
    [second + CLUSTER_COUNT_OFFSET, 0xff],          // counts must descend
    [HEADER_CLUSTER_OFFSET_OFFSET, 0xff],           // the section moved
  ]) {
    const torn = hexFixture("corpus_v5_hygiene.hex");
    torn[at] = byte;
    expectOpenFailure(torn);
  }
});

test("reads the terminal counts and refuses one the encoder cannot write", () => {
  const snapshot = FindingsSnapshot.open(hexFixture("corpus_v5_hygiene.hex"));
  assert.deepEqual(snapshot.terminals(), [
    { glyph: 0x2c, quoted: true, bracketed: false, upper: 6748, cased: 7156 },
    { glyph: 0x2e, quoted: false, bracketed: true, upper: 33, cased: 54 },
    { glyph: 0x3b, quoted: false, bracketed: false, upper: 482, cased: 4677 },
  ]);
  assert.equal(snapshot.terminal(0x3b, { quoted: false, bracketed: false }).cased, 4677);
  assert.equal(snapshot.terminal(0x2e, { quoted: false, bracketed: true }).upper, 33);
  assert.equal(snapshot.terminal(0x2c, { quoted: false, bracketed: false }), undefined);
  assert.equal(snapshot.terminal(0x21, { quoted: false, bracketed: false }), undefined);

  const third = FIRST_TERMINAL + 2 * TERMINAL_ENTRY_BYTES;
  for (const [at, byte] of [
    [FIRST_TERMINAL + TERMINAL_CONTEXT_OFFSET, 4],        // an unknown context bit
    [FIRST_TERMINAL + TERMINAL_CONTEXT_OFFSET + 1, 1],    // a pad byte
    [FIRST_TERMINAL + TERMINAL_GLYPH_OFFSET + 2, 0xd8],   // no scalar
    [FIRST_TERMINAL + TERMINAL_UPPER_OFFSET + 3, 0xff],   // upper over cased
    [third + TERMINAL_GLYPH_OFFSET, 0x2c],                // out of order
    [HEADER_TERMINAL_OFFSET_OFFSET, 0xff],                // the section moved
    [HEADER_TERMINAL_COUNT_OFFSET, 4],                    // runs into the records
  ]) {
    const torn = hexFixture("corpus_v5_hygiene.hex");
    torn[at] = byte;
    expectOpenFailure(torn);
  }
  const empty = hexFixture("corpus_v5_hygiene.hex");
  new DataView(empty.buffer).setUint32(FIRST_TERMINAL + TERMINAL_CASED_OFFSET, 0, true);
  expectOpenFailure(empty);
});

test("accepts a view without copying its surrounding bytes", () => {
  const bytes = fixture();
  const padded = new Uint8Array(bytes.length + 8);
  padded.set(bytes, 4);
  assert.equal(FindingsSnapshot.open(padded.subarray(4, 4 + bytes.length)).book("MRK").at(0).to, 0x12);
});

test("supports empty corpus and caller-ordered empty books", () => {
  const empty = new Uint8Array(HEADER_BYTES);
  const emptyView = new DataView(empty.buffer);
  emptyView.setUint32(HEADER_MAGIC_OFFSET, MAGIC, true);
  emptyView.setUint32(HEADER_VERSION_OFFSET, FORMAT_VERSION, true);
  emptyView.setUint32(HEADER_RECORD_LEN_OFFSET, RECORD_LEN, true);
  emptyView.setUint32(HEADER_PATTERN_OFFSET_OFFSET, HEADER_BYTES, true);
  emptyView.setUint32(HEADER_CLUSTER_OFFSET_OFFSET, HEADER_BYTES, true);
  emptyView.setUint32(HEADER_TERMINAL_OFFSET_OFFSET, HEADER_BYTES, true);
  emptyView.setUint32(HEADER_PROJECT_OFFSET_OFFSET, HEADER_BYTES, true);
  assert.equal(FindingsSnapshot.open(empty).length, 0);

  // Two empty books: header, two directory rows, then "g" and "m" as their
  // ids (3 bytes each, padded to 8), no patterns and no records at all.
  const first = HEADER_BYTES;
  const second = HEADER_BYTES + DIRECTORY_ENTRY_BYTES;
  const idStart = HEADER_BYTES + 2 * DIRECTORY_ENTRY_BYTES;
  const books = new Uint8Array(idStart + 8);
  const view = new DataView(books.buffer);
  view.setUint32(HEADER_MAGIC_OFFSET, MAGIC, true);
  view.setUint32(HEADER_VERSION_OFFSET, FORMAT_VERSION, true);
  view.setUint32(HEADER_BOOK_COUNT_OFFSET, 2, true);
  view.setUint32(HEADER_RECORD_LEN_OFFSET, RECORD_LEN, true);
  view.setUint32(HEADER_PATTERN_OFFSET_OFFSET, books.length, true);
  view.setUint32(HEADER_CLUSTER_OFFSET_OFFSET, books.length, true);
  view.setUint32(HEADER_TERMINAL_OFFSET_OFFSET, books.length, true);
  view.setUint32(HEADER_PROJECT_OFFSET_OFFSET, books.length, true);
  books.set([71, 69, 78], first);
  books.set([77, 82, 75], second);
  view.setUint32(first + 8, books.length, true);
  view.setUint32(first + 16, idStart, true);
  view.setUint32(second + 8, books.length, true);
  view.setUint32(second + 16, idStart + 3, true);
  view.setUint16(idStart, 1, true);
  books.set([103], idStart + 2);
  view.setUint16(idStart + 3, 1, true);
  books.set([109], idStart + 5);

  assert.equal(FindingsSnapshot.open(books).book("MRK").index, 1);
  assert.equal(FindingsSnapshot.open(books).book(0).key, "GEN");
  assert.equal(FindingsSnapshot.open(books).bookById("m").key, "MRK");

  const repeatedId = books.slice();
  repeatedId[idStart + 5] = 103;
  expectOpenFailure(repeatedId);
});

test("fails closed on malformed envelope and lazily malformed rows", () => {
  const bytes = fixture();
  const badMagic = bytes.slice();
  badMagic[0] = 0;
  expectOpenFailure(badMagic);

  const badFlags = bytes.slice();
  badFlags[8] = 2;
  expectOpenFailure(badFlags);

  const truncated = bytes.slice(0, -1);
  expectOpenFailure(truncated);

  const badKey = bytes.slice();
  badKey[HEADER_BYTES] = 0xff;
  expectOpenFailure(badKey);

  const badCode = bytes.slice();
  badCode[FIRST_RECORD + 10] = 3;
  assert.throws(() => FindingsSnapshot.open(badCode).book(0).at(0), FindingsSnapshotError);

  const badFlagsRow = bytes.slice();
  badFlagsRow[FIRST_RECORD + 11] = 0x80;
  assert.throws(() => FindingsSnapshot.open(badFlagsRow).book(0).at(0), FindingsSnapshotError);

  const badBookIndex = bytes.slice();
  badBookIndex[FIRST_RECORD + 8] = 1;
  assert.throws(() => FindingsSnapshot.open(badBookIndex).book(0).at(0), FindingsSnapshotError);

  const badSpan = bytes.slice();
  badSpan[FIRST_RECORD] = 0x20;
  assert.throws(() => FindingsSnapshot.open(badSpan).book(0).at(0), FindingsSnapshotError);
});

function hygieneCase(name) {
  return Uint8Array.from(
    readFileSync(new URL(`../testData/hygiene/${name}.hex`, import.meta.url), "utf8")
      .trim()
      .split(/\s+/)
      .map((value) => Number.parseInt(value, 16)),
  );
}

test("groups and fixes every case in testData/hygiene/groups.json as the Rust test does", () => {
  const cases = JSON.parse(readFileSync(new URL("../testData/hygiene/groups.json", import.meta.url), "utf8"));
  assert.equal(cases.length, 2);
  for (const { name, groups } of cases) {
    const snapshot = FindingsSnapshot.open(hygieneCase(name));
    for (const scope of ["book", "project"]) {
      const got = snapshot.hygieneGroups({ scope }).map((group) => ({
        book: group.key.book,
        class: group.key.class,
        placement: group.key.placement,
        count: group.count,
        rows: group.rows(),
        fix: group.fix()?.map(({ bookIdx, from, to }) => [bookIdx, from, to]) ?? null,
      }));
      assert.deepEqual(got, groups[scope], `${name} ${scope}`);
    }
  }
});

test("a group member decodes as its row does", () => {
  const snapshot = FindingsSnapshot.open(hygieneCase("utf16"));
  const zwnj = snapshot
    .hygieneGroups({ scope: "book" })
    .find((group) => group.key.book === 0 && group.key.class === "MisplacedFormat" && group.key.placement === "BesideSpace");
  assert.deepEqual(zwnj.at(1), snapshot.book(0).at(10));
  assert.equal(zwnj.at(1).hygiene.anchor, "AtEnd");
  assert.throws(() => zwnj.at(3), FindingsSnapshotError);
});
