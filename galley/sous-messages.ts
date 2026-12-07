/**
 * Why a finding fired, as data: one message id, its parameters, and find
 * queries, for the consumer to render through its own catalog
 * (`sous-messages.en.json` is the English reference, a headline and details
 * per id) and its own `Intl`.
 *
 * ```text
 * describe(finding, snapshot.pattern(finding.convention.pattern), {
 *   siteText: "Moses, Moses", bookCount: 66, bookName,
 * })
 *   → { id: "convention.doubled.separated",
 *       params: { word: "Moses", text: "Moses, Moses", count: 1, total: 895,
 *                 books: 1, bookTotal: 66, namedBooks: 1, book1: "GEN", … },
 *       queries: [{ kind: "literal", purpose: "this", needle: "Moses, Moses",
 *                   caseSensitive: false, wholeWord: true }] }
 * en headline  “Moses” is written twice with only punctuation between here (“Moses, Moses”).
 *    details   The project does this nowhere else; “Moses” appears 895 times.
 * ```
 *
 * A finding names its headline pattern only, so one squiggle gets one message.
 * Word channels read the word from `siteText`; without it their word params
 * are empty strings. Guide: `sous-messages.md`.
 */

// The reader's types only, so this module loads beside it without importing it.
import type {
  CasingForm,
  Cluster,
  ConventionFinding,
  Facing,
  Finding,
  FindingsSnapshot,
  HygieneClass,
  HygieneFinding,
  HygienePlacement,
  OuterClass,
  Pattern,
  Pool,
  PresenceKind,
  ProjectFinding,
  TerminalContext,
} from "./sous-reader.ts";
import { CLOSERS, kindOf, type MarkKind } from "./sous-unicode.ts";
import { codePointOf, nameOf } from "./sous-unicode-names.ts";

/** `PATTERN_DIGIT_GLYPH` and `LETTER_RUN_MAX` in the reader. */
const DIGIT_GLYPH = 0xffffffff;
const LETTER_RUN_MAX = 8;
/** Books a spread names instead of counting. */
const NAMED_BOOKS = 2;

export type MessageId =
  | "hygiene.control"
  | "hygiene.delete"
  | "hygiene.replacement"
  | "hygiene.carriageReturn"
  | "hygiene.backslash"
  | "hygiene.conflict"
  | "hygiene.combiningMark"
  | "hygiene.format"
  | "hygiene.noBreakSpace"
  | "hygiene.noncharacter"
  | "hygiene.doubleSpace"
  | "hygiene.doubleSpaceAfterSentence"
  | "hygiene.digitInWord"
  | "hygiene.digitBeforeCapital"
  | "hygiene.spaceInNumber"
  | "hygiene.heldShift"
  | "hygiene.unclosedBracket"
  | "hygiene.unopenedBracket"
  | "hygiene.unidentified"
  | "presence.missing"
  | "presence.extra"
  | "presence.empty"
  | "sourceCopy"
  | "length.long"
  | "length.short"
  | "convention.exactNeighbor"
  | "convention.exactNeighbor.alsoReversed"
  | "convention.exactNeighbor.swapped"
  | "convention.pooledNeighbor"
  | "convention.runShape"
  | "convention.runShape.reordered"
  | "convention.runShape.common"
  | "convention.runShape.swapped"
  | "convention.placement.follows"
  | "convention.placement.follows.digit"
  | "convention.placement.precedes"
  | "convention.placement.precedes.digit"
  | "convention.placement.inside"
  | "convention.rarity"
  | "convention.rarity.lookalike"
  | "convention.casing"
  | "convention.casing.afterMark"
  | "convention.wordLength"
  | "convention.doubled.bare"
  | "convention.doubled.separated"
  | "convention.letterRun"
  | "convention.sentenceStart"
  | "convention.bookRate.follows"
  | "convention.bookRate.precedes"
  | "project.mixedQuotes"
  | "project.numberShapes";

export type MessageParams = Record<string, string | number | boolean>;

/** How often, against what, and where: `namedBooks` of the `books` holding
 * the count are named in `book1` and `book2` when the spread is small enough
 * to name, else 0. */
type Spread = { count: number; total: number; books: number; bookTotal: number; namedBooks: number; book1: string; book2: string };

/** One mark, beside `…Kind`, `…Name` and `…Code` parameters: what it is, its
 * lowercased Unicode name (empty for a letter or a digit), and its code point
 * (`U+2013`). The catalog shows every mark inside a `<g>` tag and never in
 * quotation marks, since the mark may be one. */
export type Glyph = string;

/** A pair or a group of marks, shown inside `<g>` like a `Glyph`; the kinds of
 * its marks are its `Glyph` parameters' kinds. */
export type Glyphs = string;

export type { MarkKind };

/** A hygiene id's parameters: what the character is when the site shows
 * it, where it sits, and what removing it does. */
type Hygiene = { class: HygieneName; run: number; atLeast: boolean; where: HygieneWhere; charName: string; charCode: string; fix: HygieneFix };
type ExactNeighbor = { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; neighbor: Glyph; neighborKind: MarkKind; neighborName: string; neighborCode: string; pair: Glyphs; reversedPair: Glyphs; usual: Glyph; usualKind: MarkKind; usualName: string; usualCode: string; usualCount: number; reversed: number; facing: QuoteFacing };
type RunShape = { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; cluster: Glyphs; clusterCount: number; usualCluster: Glyphs; usualClusterCount: number; usualSize: number; usualShapeCount: number; facing: QuoteFacing };
type Placement = { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; neighbor: TouchClass; usual: TouchClass; usualCount: number };
type Rarity = { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; hasUsual: boolean; usual: Glyph; usualKind: MarkKind; usualName: string; usualCode: string; usualCount: number; named: boolean };
type Casing = { word: string; form: FormName; usualForm: FormName; usualWord: string; usualCount: number; before: Glyph; beforeKind: MarkKind; beforeName: string; beforeCode: string; beforeContext: BeforeContext; beforeLower: number; beforeCased: number };
type BookRate = { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; digit: boolean; neighbor: TouchClass; count: number; total: number; rate: number; book: string; baseline: number; otherBooks: number };

/** Every parameter each id carries, one id per line; both tiers of a catalog
 * entry may use only these (`tests/sous_messages.rs` reads this block). */
export interface ParamsById {
  "hygiene.control": Hygiene;
  "hygiene.delete": Hygiene;
  "hygiene.replacement": Hygiene;
  "hygiene.carriageReturn": Hygiene;
  "hygiene.backslash": Hygiene;
  "hygiene.conflict": Hygiene;
  "hygiene.combiningMark": Hygiene;
  "hygiene.format": Hygiene;
  "hygiene.noBreakSpace": Hygiene;
  "hygiene.noncharacter": Hygiene;
  "hygiene.doubleSpace": Hygiene;
  "hygiene.doubleSpaceAfterSentence": Hygiene;
  "hygiene.digitInWord": Hygiene;
  "hygiene.digitBeforeCapital": Hygiene;
  "hygiene.spaceInNumber": Hygiene;
  "hygiene.heldShift": Hygiene;
  "hygiene.unclosedBracket": Hygiene;
  "hygiene.unopenedBracket": Hygiene;
  "hygiene.unidentified": Hygiene;
  "presence.missing": { keys: number; atLeast: boolean };
  "presence.extra": { keys: number; atLeast: boolean };
  "presence.empty": { keys: number; atLeast: boolean };
  "sourceCopy": { run: number; eligible: number };
  "length.long": { deviation: number; inBook: boolean };
  "length.short": { deviation: number; inBook: boolean };
  "convention.exactNeighbor": ExactNeighbor & Spread;
  "convention.exactNeighbor.alsoReversed": ExactNeighbor & Spread;
  "convention.exactNeighbor.swapped": ExactNeighbor & Spread;
  "convention.pooledNeighbor": { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; pool: PoolName } & Spread;
  "convention.runShape": RunShape & Spread;
  "convention.runShape.reordered": RunShape & Spread;
  "convention.runShape.common": RunShape & Spread;
  "convention.runShape.swapped": RunShape & Spread;
  "convention.placement.follows": Placement & Spread;
  "convention.placement.follows.digit": Placement & Spread;
  "convention.placement.precedes": Placement & Spread;
  "convention.placement.precedes.digit": Placement & Spread;
  "convention.placement.inside": { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; digit: boolean } & Spread;
  "convention.rarity": Rarity & Spread;
  "convention.rarity.lookalike": Rarity & Spread;
  "convention.casing": Casing & Spread;
  "convention.casing.afterMark": Casing & Spread;
  "convention.wordLength": { word: string; count: number };
  "convention.doubled.bare": { word: string; text: string } & Spread;
  "convention.doubled.separated": { word: string; text: string } & Spread;
  "convention.letterRun": { letter: Glyph; letterKind: MarkKind; letterName: string; letterCode: string; length: number; atLeast: boolean; run: Glyphs; word: string; count: number; total: number };
  "convention.sentenceStart": { glyph: Glyph; glyphKind: MarkKind; glyphName: string; glyphCode: string; word: string; usualWord: string; upper: number } & Spread;
  "convention.bookRate.follows": BookRate;
  "convention.bookRate.precedes": BookRate;
  "project.numberShapes": { digits: number; usual: Glyphs; usualCount: number; other: Glyphs; otherCount: number; otherBooks: number; bookTotal: number; namedBooks: number; book1: string; book2: string; rest: number };
  "project.mixedQuotes": { inWord: boolean; usual: Glyphs; usualKind: MarkKind; usualName: string; usualCode: string; usualCount: number; other: Glyphs; otherKind: MarkKind; otherName: string; otherCode: string; otherCount: number; otherBooks: number; bookTotal: number; namedBooks: number; book1: string; book2: string; rest: number };
}

// `MessageId` and `ParamsById` name the same ids.
const sameIds: [MessageId] extends [keyof ParamsById] ? ([keyof ParamsById] extends [MessageId] ? true : never) : never = true;
void sameIds;

/**
 * One search a consumer may run on demand to show every occurrence behind a
 * message.
 *
 * - `this`: the finding's own form, wherever else the project writes it.
 * - `alternative`: what the reader might write instead: the same marks in
 *   another order, a lookalike, or the same word in another case.
 * - `others`: the usual comparison the details name (the mark that usually
 *   follows, the most common group, the pool's most common mark, the usual
 *   class beside the glyph, any word of the other case after the mark).
 */
export type Query = LiteralQuery | RegexQuery;

export type QueryPurpose = "this" | "alternative" | "others";

/** A literal needle for galley's `findAll(needle, { caseSensitive, wholeWord,
 * scope })`. */
export interface LiteralQuery {
  readonly kind: "literal";
  readonly purpose: QueryPurpose;
  readonly needle: string;
  readonly caseSensitive: boolean;
  readonly wholeWord: boolean;
}

/** What a literal cannot say: a class beside a mark, or a word after one.
 * `new RegExp(source, flags)` over verse text with markers removed; add `g`
 * to iterate. Built only from escaped marks, the site's own word escaped, and
 * fixed Unicode classes, so a source is trusted kitchen output. */
export interface RegexQuery {
  readonly kind: "regex";
  readonly purpose: QueryPurpose;
  readonly source: string;
  readonly flags: "u";
  /** What the regex finds, for people: `—` then a digit is
   * `[{ text: "—" }, { class: "digit" }]`. Riders between a mark and a word
   * (spaces, quotes, brackets) are not shown. */
  readonly shape: readonly QueryPart[];
}

/** One piece of a regex's shape: exact text, or any character of a class. */
export type QueryPart = { readonly text: string } | { readonly class: QueryClass };

/** A class a regex matches, as a `TouchClass` or a case: `capital` is any
 * capital or titlecase letter, `lowercase` any lowercase one. */
export type QueryClass = TouchClass | "capital" | "lowercase";

/** One id with exactly its parameters, and its queries; every one is a plain
 * `{ id: MessageId; params: MessageParams; queries: Query[] }`. */
export type Message = {
  [K in MessageId]: { readonly id: K; readonly params: ParamsById[K]; readonly queries: readonly Query[] };
}[MessageId];

/** A catalog entry: the headline says one fact and at most one alternative;
 * the details hold the supporting numbers. */
export interface CatalogEntry {
  readonly headline: string;
  readonly details: string;
}

export interface MessageContext {
  /** The finding's own text, sliced by the consumer from its span. */
  readonly siteText?: string;
  /** Books in the publication (`FindingsSnapshot.length`). */
  readonly bookCount: number;
  /** A book's display name by its position in the publication. */
  readonly bookName?: (index: number) => string;
  /** The books whose findings name a pattern, by pattern index:
   * `booksByPattern(snapshot)`. Without it only a one-book spread is named. */
  readonly patternBooks?: (pattern: number) => readonly number[];
  /** The mark before the site and what stands between them, from the
   * consumer's own verse text: `markBefore(text, finding.from)`. */
  readonly before?: MarkBefore;
  /** Where `before` is looked up: the snapshot the finding came from. */
  readonly snapshot?: Pick<FindingsSnapshot, "terminal">;
}

/** The mark a word is handed off from, as the engine reads it. */
export interface MarkBefore extends TerminalContext {
  readonly glyph: number;
}

/** What stands between the mark and the word, as a `select` key. */
export type BeforeContext = "bare" | "quoted" | "bracketed" | "both";

/**
 * The mark before `at` in verse text, by the engine's ride rule
 * (`substrate::ride_of`): walking back, white space is skipped, a quotation
 * mark rides and sets `quoted`, a closing bracket rides and sets `bracketed`,
 * an opening bracket rides and marks nothing, and the first other mark is the
 * glyph. A letter, a digit or the start of the text first means no mark.
 *
 * ```text
 * markBefore('them; He', 6)        → { glyph: ';', quoted: false, bracketed: false }
 * markBefore('said, "Name', 7)     → { glyph: ',', quoted: true,  bracketed: false }
 * markBefore('forever.) to', 10)   → { glyph: '.', quoted: false, bracketed: true }
 * markBefore('said "Go', 6)        → undefined
 * ```
 *
 * `text` is the verse text the engine read, with markers removed; `at` is a
 * UTF-16 offset into it. Quotes, brackets and closers are `sous-unicode.ts`'s,
 * the engine's own pools.
 */
export function markBefore(text: string, at: number): MarkBefore | undefined {
  let quoted = false;
  let bracketed = false;
  let index = at;
  while (index > 0) {
    const low = text.charCodeAt(index - 1);
    const width = low >= 0xdc00 && low <= 0xdfff && index > 1 ? 2 : 1;
    const glyph = text.codePointAt(index - width) ?? low;
    const char = String.fromCodePoint(glyph);
    index -= width;
    const kind = kindOf(glyph);
    if (kind === "space") continue;
    if (kind === "quote") {
      quoted = true;
      continue;
    }
    if (kind === "bracket") {
      bracketed ||= CLOSERS.includes(glyph);
      continue;
    }
    if (kind === "letter" || kind === "digit" || /\p{M}/u.test(char)) return undefined;
    return { glyph, quoted, bracketed };
  }
  return undefined;
}

/**
 * The books whose findings name each pattern, from one pass over the
 * snapshot, for `MessageContext.patternBooks`.
 *
 * ```text
 * booksByPattern(snapshot)(7)   → [22, 23]     // ISA and JER hold its sites
 * ```
 */
export function booksByPattern(snapshot: Pick<FindingsSnapshot, "length" | "book">): (pattern: number) => readonly number[] {
  const books = new Map<number, number[]>();
  for (let index = 0; index < snapshot.length; index += 1) {
    const book = snapshot.book(index);
    if (book === undefined) continue;
    for (let row = 0; row < book.count; row += 1) {
      const finding = book.at(row);
      if (finding.kind !== "Convention") continue;
      const held = books.get(finding.convention.pattern) ?? [];
      if (held.at(-1) !== index) held.push(index);
      books.set(finding.convention.pattern, held);
    }
  }
  return (pattern) => books.get(pattern) ?? [];
}

function beforeContext(before: TerminalContext): BeforeContext {
  if (before.quoted) return before.bracketed ? "both" : "quoted";
  return before.bracketed ? "bracketed" : "bare";
}

/** What touches a glyph, as a `select` key. `Edge` never fires. */
export type TouchClass = "letter" | "space" | "digit" | "punctuation";

/** Which way a straight quote in a pair or group faces, as a `select` key:
 * `none` when it holds no straight quote. */
export type QuoteFacing = "opening" | "closing" | "inside" | "unknown" | "none";

/** A case form, as a `select` key. `Uncased` is never on the wire. */
export type FormName = "lowercase" | "capitalized" | "allCaps" | "mixed";

export type HygieneName =
  | "control"
  | "delete"
  | "replacement"
  | "carriageReturn"
  | "backslash"
  | "conflict"
  | "combiningMark"
  | "format"
  | "noBreakSpace"
  | "noncharacter"
  | "doubleSpace"
  | "doubleSpaceAfterSentence"
  | "digitInWord"
  | "digitBeforeCapital"
  | "spaceInNumber"
  | "heldShift"
  | "unclosedBracket"
  | "unopenedBracket";

/** Where a hygiene run sits, from the scalars just outside it. */
export type HygieneWhere = "space" | "edge" | "letters" | "punctuation" | "alone" | "other";

/** What the fix table does with the row's class and placement. */
export type HygieneFix = "remove" | "keepOne" | "none";

/** A pool, named as a `MarkKind`: a run neighbour is never a letter or a space. */
export type PoolName = Exclude<MarkKind, "letter" | "space">;

const TOUCH: Record<Exclude<OuterClass, "Edge">, TouchClass> = {
  Letter: "letter",
  Space: "space",
  Digit: "digit",
  Nonletter: "punctuation",
};

const FACING: Record<Facing, QuoteFacing> = {
  Opening: "opening",
  Closing: "closing",
  Inside: "inside",
  Unknown: "unknown",
};

/** A facing that says whether a straight quote opens or closes, the only
 * kind under which its pair reversed is a swap. */
function known(facing: Facing | null | undefined): boolean {
  return facing === "Opening" || facing === "Closing";
}

const FORM: Record<Exclude<CasingForm, "Uncased">, FormName> = {
  Lower: "lowercase",
  Title: "capitalized",
  Upper: "allCaps",
  Mixed: "mixed",
};

const HYGIENE: Record<HygieneClass, HygieneName> = {
  C0Control: "control",
  Delete: "delete",
  C1Control: "control",
  ReplacementChar: "replacement",
  StrayCarriageReturn: "carriageReturn",
  StrandedBackslash: "backslash",
  ConflictMarker: "conflict",
  FreeCombiningMark: "combiningMark",
  MisplacedFormat: "format",
  NoBreakSpace: "noBreakSpace",
  Noncharacter: "noncharacter",
  DoubleSpace: "doubleSpace",
  DoubleSpaceAfterSentence: "doubleSpaceAfterSentence",
  DigitInWord: "digitInWord",
  DigitBeforeCapital: "digitBeforeCapital",
  SpaceInNumber: "spaceInNumber",
  HeldShift: "heldShift",
  UnclosedBracket: "unclosedBracket",
  UnopenedBracket: "unopenedBracket",
};

const WHERE: Record<HygienePlacement, HygieneWhere> = {
  BesideSpace: "space",
  AtEdge: "edge",
  BetweenLetters: "letters",
  BesidePunctuation: "punctuation",
  Alone: "alone",
  Other: "other",
};

/** A scalar of each class, for a run whose span is wider on both sides. */
const MEMBER: Record<HygieneClass, (scalar: number) => boolean> = {
  C0Control: (c) => c < 0x20,
  Delete: (c) => c === 0x7f,
  C1Control: (c) => c >= 0x80 && c <= 0x9f,
  ReplacementChar: (c) => c === 0xfffd,
  StrayCarriageReturn: (c) => c === 0x0d,
  StrandedBackslash: (c) => c === 0x5c,
  ConflictMarker: () => false,
  FreeCombiningMark: (c) => /\p{M}/u.test(String.fromCodePoint(c)),
  MisplacedFormat: (c) => /\p{Cf}/u.test(String.fromCodePoint(c)),
  NoBreakSpace: (c) => c === 0xa0,
  Noncharacter: (c) => (c >= 0xfdd0 && c <= 0xfdef) || (c & 0xfffe) === 0xfffe,
  DoubleSpace: (c) => c === 0x20,
  DoubleSpaceAfterSentence: (c) => c === 0x20,
  DigitInWord: (c) => /\p{Nd}/u.test(String.fromCodePoint(c)),
  DigitBeforeCapital: (c) => /\p{Nd}/u.test(String.fromCodePoint(c)),
  SpaceInNumber: (c) => /\p{Zs}/u.test(String.fromCodePoint(c)),
  HeldShift: (c) => /[\p{Lu}\p{Lt}]/u.test(String.fromCodePoint(c)),
  UnclosedBracket: (c) => /\p{Ps}/u.test(String.fromCodePoint(c)),
  UnopenedBracket: (c) => /\p{Pe}/u.test(String.fromCodePoint(c)),
};

/** The run's first scalar in the site's text. The anchor says which end of
 * the span the run is at; a span wider on both sides is searched. A marker
 * line names no one scalar. */
function hygieneScalar(finding: HygieneFinding, site: string): number | undefined {
  const scalars = Array.from(site, (c) => c.codePointAt(0) as number);
  const { anchor, run, class: hygieneClass } = finding.hygiene;
  if (hygieneClass === "ConflictMarker") return undefined;
  if (anchor === "AtEnd") return scalars[Math.max(0, scalars.length - run)];
  if (anchor === "Neither") return scalars.find(MEMBER[hygieneClass]);
  return scalars[0];
}

/** The classes whose message names the character: by its Unicode name and
 * code point, or by its code point alone. One the site does not show is
 * `hygiene.unidentified`. */
const SHOWN: Partial<Record<HygieneName, "name" | "code">> = {
  control: "name",
  delete: "name",
  format: "name",
  combiningMark: "code",
  noncharacter: "code",
  noBreakSpace: "code",
};

function hygiene(finding: HygieneFinding, site: string): Message {
  const scalar = hygieneScalar(finding, site);
  const name = scalar === undefined ? undefined : nameOf(scalar);
  const hygieneClass = HYGIENE[finding.hygiene.class];
  const shown = SHOWN[hygieneClass];
  const known = shown === undefined || (shown === "name" ? name !== undefined : scalar !== undefined);
  return {
    id: known ? (`hygiene.${hygieneClass}` as const) : "hygiene.unidentified",
    params: {
      class: hygieneClass,
      run: finding.hygiene.run,
      atLeast: finding.hygiene.saturated,
      where: WHERE[finding.hygiene.placement],
      charName: name ?? "",
      charCode: scalar === undefined ? "" : codePointOf(scalar),
      fix: finding.hygiene.action ?? "none",
    },
    queries: [],
  };
}

const PRESENCE: Record<PresenceKind, "presence.missing" | "presence.extra" | "presence.empty"> = {
  Missing: "presence.missing",
  Extra: "presence.extra",
  Empty: "presence.empty",
};

/** A placement row's id by the side its neighbour is on, and whether its
 * glyph is the pooled digit lane. */
const PLACED = {
  prev: { glyph: "convention.placement.follows", digit: "convention.placement.follows.digit" },
  next: { glyph: "convention.placement.precedes", digit: "convention.placement.precedes.digit" },
} as const;

const POOL: Record<Pool, PoolName> = {
  Quote: "quote",
  Bracket: "bracket",
  Dash: "dash",
  Terminal: "sentenceEnd",
  Separator: "separator",
  Digit: "digit",
  Symbol: "symbol",
  Other: "other",
};

function touch(outer: OuterClass): TouchClass {
  // The reader refuses `Edge` on every row that names a class it touches.
  return outer === "Edge" ? "punctuation" : TOUCH[outer];
}

function form(casing: CasingForm): FormName {
  return casing === "Uncased" ? "mixed" : FORM[casing];
}

function glyphText(glyph: number): string {
  return glyph === DIGIT_GLYPH ? "0–9" : String.fromCodePoint(glyph);
}

type About<P extends string> = { [K in `${P}Kind`]: MarkKind } & { [K in `${P}Name` | `${P}Code`]: string };

/** A `Glyph` parameter's kind, name and code point, from its first scalar;
 * `other` and empty strings for no mark. */
function about<P extends string>(prefix: P, text: string): About<P> {
  const scalar = text.codePointAt(0);
  const [kind, name, code] =
    scalar === undefined ? ["other", "", ""] : [kindOf(scalar), nameOf(scalar) ?? "", codePointOf(scalar)];
  return { [`${prefix}Kind`]: kind, [`${prefix}Name`]: name, [`${prefix}Code`]: code } as About<P>;
}

/** The first word of a site: letters and marks, through inner apostrophes. */
function firstWord(text: string): string {
  return /^[\p{L}\p{M}\p{N}]+(?:['’][\p{L}\p{M}\p{N}]+)*/u.exec(text)?.[0] ?? "";
}

function spelled(word: string, casing: CasingForm): string {
  const lower = word.toLocaleLowerCase();
  if (casing === "Lower") return lower;
  if (casing === "Upper") return word.toLocaleUpperCase();
  if (casing === "Title") {
    const [first = "", ...rest] = lower;
    return first.toLocaleUpperCase() + rest.join("");
  }
  return "";
}

/** The recurring cluster to compare a site with: the same marks in another
 * order when the row lists one (`';` beside `;'`), else the most common other
 * group, and whether it is a reordering. */
function usualCluster(clusters: readonly Cluster[] | undefined, site: string): [Cluster | undefined, boolean] {
  const recurring = clusters?.filter((cluster) => cluster.recurring && cluster.text !== site) ?? [];
  const marks = (text: string) => [...text].sort().join("");
  const reordered = recurring.find((cluster) => marks(cluster.text) === marks(site));
  return reordered === undefined ? [recurring[0], false] : [reordered, true];
}

function query(purpose: QueryPurpose, needle: string, caseSensitive = true, wholeWord = false): Query[] {
  return needle === "" ? [] : [{ kind: "literal", purpose, needle, caseSensitive, wholeWord }];
}

function regex(purpose: QueryPurpose, source: string, shape: readonly QueryPart[]): RegexQuery {
  return { kind: "regex", purpose, source, flags: "u", shape };
}

/** Text as regex source: every syntax character escaped, an invisible one
 * as `\u{…}`, so it matches only itself. */
function escaped(text: string): string {
  return [...text]
    .map((char) => {
      if (/[\^$\\.*+?()[\]{}|\/]/u.test(char)) return `\\${char}`;
      if (/[\p{L}\p{M}\p{N}\p{P}\p{S}]/u.test(char)) return char;
      return `\\u{${char.codePointAt(0)!.toString(16)}}`;
    })
    .join("");
}

/** The riders between a mark and the word it hands off to, as Unicode classes
 * close to the engine's ride rule: white space and an opening bracket mark
 * nothing, a quote marks the handoff quoted, a closing bracket marks it
 * bracketed. The engine's pools differ at the edges (`「` is `Ps` but pools as
 * a quote). */
const OPEN = "\\p{Ps}";
const QUOTE = "\\p{Pi}\\p{Pf}\"'＂＇";
const CLOSE = "\\p{Pe}";

/** What stands between a mark and the next word in each handoff context. */
function ride(context: BeforeContext): string {
  const [q, o, c] = [QUOTE, OPEN, CLOSE];
  const bare = `[\\s${o}]*`;
  switch (context) {
    case "bare":
      return bare;
    case "quoted":
      return `${bare}[${q}][\\s${o}${q}]*`;
    case "bracketed":
      return `${bare}[${c}][\\s${o}${c}]*`;
    case "both":
      return `${bare}(?:[${q}][\\s${o}${q}]*[${c}]|[${c}][\\s${o}${c}]*[${q}])[\\s${o}${q}${c}]*`;
  }
}

const LOWER = "\\p{Lowercase}";
const CAPITAL = "[\\p{Uppercase}\\p{Lt}]";
const WORD_CHAR = "[\\p{L}\\p{M}\\p{N}]";

/** A word as regex source, whole and in exactly this spelling: `\b` is
 * ASCII-only, so the end is a Unicode lookahead. */
function wordSource(word: string): string {
  return `${escaped(word)}(?!${WORD_CHAR})`;
}

/** White space that does not end a line: the engine counts a line break
 * (`is_line_break`) as an edge, not a space. */
const SPACE = "[^\\S\\n\\v\\f\\r\\u{85}\\u{2028}\\u{2029}]";

/** An outer class as regex source; `Edge` has none. */
function classSource(outer: OuterClass): string | undefined {
  switch (outer) {
    case "Letter":
      return "\\p{Alphabetic}";
    case "Digit":
      return "\\p{Nd}";
    case "Space":
      return SPACE;
    case "Nonletter":
      return "[^\\p{Alphabetic}\\p{Nd}\\s]";
    case "Edge":
      return undefined;
  }
}

/** The glyph beside a class, as the row names it and as usual: `—\p{Nd}`,
 * then `—\p{Alphabetic}`. */
function beside(glyph: string, mark: QueryPart, side: "prev" | "next", outer: OuterClass, usual: OuterClass | undefined): Query[] {
  const touching = (purpose: QueryPurpose, touched: OuterClass | undefined): Query[] => {
    const other = touched === undefined ? undefined : classSource(touched);
    if (touched === undefined || other === undefined) return [];
    const part = { class: touch(touched) };
    return [
      side === "prev"
        ? regex(purpose, `${other}${glyph}`, [part, mark])
        : regex(purpose, `${glyph}${other}`, [mark, part]),
    ];
  };
  return [...touching("this", outer), ...(usual === outer ? [] : touching("others", usual))];
}

/** A class is no literal, so a placement row searches only a site that holds
 * its neighbour too (`),`); one that holds the glyph alone finds nothing
 * narrower than the glyph. */
function placed(site: string): Query[] {
  return [...site].length > 1 ? query("this", site) : [];
}

export function describe(finding: Finding, pattern: Pattern | undefined, context: MessageContext): Message {
  const site = context.siteText ?? "";
  switch (finding.kind) {
    case "Hygiene":
      return hygiene(finding, site);
    case "Presence":
      return {
        id: PRESENCE[finding.presence.kind],
        params: { keys: finding.presence.keys, atLeast: finding.presence.saturated },
        queries: [],
      };
    case "SourceCopy":
      return {
        id: "sourceCopy",
        params: { run: finding.sourceCopy.run, eligible: finding.sourceCopy.eligible },
        queries: [],
      };
    case "LengthProportionality": {
      // The scope that stands out further is the one the row fired on.
      const { bookScope: book, projectScope: project } = finding.digest;
      const inBook = book !== null && (project === null || Math.abs(book) > Math.abs(project));
      const deviation = (inBook ? book : project) ?? 0;
      return {
        id: deviation < 0 ? "length.short" : "length.long",
        params: { deviation: Math.abs(deviation), inBook },
        queries: [],
      };
    }
    case "Convention":
      if (pattern === undefined) {
        throw new Error("a Convention finding needs its pattern to be described");
      }
      return convention(finding, pattern, site, context);
  }
}

/** The spread of a pattern's count, naming its books when there are few:
 * one book is the finding's own, two come from `patternBooks`. */
function spreadOf(finding: ConventionFinding, pattern: Pattern, context: MessageContext): Spread {
  const name = context.bookName;
  let named: readonly number[] = [];
  if (name !== undefined && pattern.books <= NAMED_BOOKS) {
    const listed = context.patternBooks?.(finding.convention.pattern) ?? [];
    if (pattern.books === 1) named = [finding.bookIdx];
    else if (listed.length === pattern.books) named = listed;
  }
  return {
    count: pattern.numerator,
    total: pattern.denominator,
    books: pattern.books,
    bookTotal: context.bookCount,
    namedBooks: named.length,
    book1: named[0] === undefined || name === undefined ? "" : name(named[0]),
    book2: named[1] === undefined || name === undefined ? "" : name(named[1]),
  };
}

function convention(finding: ConventionFinding, pattern: Pattern, site: string, context: MessageContext): Message {
  // The pooled digit lane is every digit at once; its site is one of them.
  const digit = pattern.glyph === DIGIT_GLYPH;
  const glyph = digit && site !== "" ? site : glyphText(pattern.glyph);
  const spread = spreadOf(finding, pattern, context);
  // The pooled digit lane searches every digit.
  const glyphSource = digit ? "\\p{Nd}" : escaped(glyph);
  const glyphPart: QueryPart = digit ? { class: "digit" } : { text: glyph };
  const { key, usual } = pattern;
  switch (key.kind) {
    case "Placement":
      if (key.side === "both") {
        return {
          id: "convention.placement.inside",
          params: {
            glyph,
            ...about("glyph", digit && site === "" ? "" : glyph),
            ...(digit ? { glyphKind: "digit" as const } : {}),
            digit,
            ...spread,
          },
          queries: [regex("this", `\\p{L}${glyphSource}\\p{L}`, [{ class: "letter" }, glyphPart, { class: "letter" }])],
        };
      }
      return {
        id: PLACED[key.side][digit ? "digit" : "glyph"],
        params: {
          glyph,
          // The pooled lane's glyph is every digit when no site names one.
          ...about("glyph", digit && site === "" ? "" : glyph),
          ...(digit ? { glyphKind: "digit" as const } : {}),
          neighbor: touch(key.class),
          ...spread,
          usual: usual.kind === "Placement" ? touch(usual.class) : touch(key.class),
          usualCount: usual.kind === "Placement" ? usual.count : 0,
        },
        queries: [...placed(site), ...beside(glyphSource, glyphPart, key.side, key.class, usual.kind === "Placement" ? usual.class : undefined)],
      };
    case "BookRate": {
      const baselineBp = usual.kind === "BookRate" ? usual.baselineBp : 0;
      return {
        id: key.side === "prev" ? "convention.bookRate.follows" : "convention.bookRate.precedes",
        params: {
          glyph,
          // The pooled lane's glyph is every digit when no site names one.
          ...about("glyph", digit && site === "" ? "" : glyph),
          ...(digit ? { glyphKind: "digit" as const } : {}),
          digit,
          neighbor: touch(key.class),
          count: pattern.numerator,
          total: pattern.denominator,
          rate: pattern.shareBp / 10000,
          book: context.bookName?.(key.book) ?? String(key.book + 1),
          baseline: baselineBp / 10000,
          otherBooks: usual.kind === "BookRate" ? usual.otherBooks : 0,
        },
        queries: [...placed(site), ...beside(glyphSource, glyphPart, key.side, key.class, undefined)],
      };
    }
    case "ExactNeighbor": {
      const neighbor = String.fromCodePoint(key.neighbor);
      // A pair of one mark twice (`..`) is its own reversal.
      const reversed = usual.kind === "ExactNeighbor" && key.neighbor !== pattern.glyph ? usual.reversed : 0;
      const follower = usual.kind === "ExactNeighbor" ? String.fromCodePoint(usual.neighbor) : "";
      // A straight quote swaps only under a known facing: `reversed` then
      // counts runs facing the same way (`'.` Closing against `.'` Closing).
      const facing = usual.kind === "ExactNeighbor" ? usual.facing : null;
      const swapped =
        (!key.directionless || known(facing)) && reversed >= pattern.numerator && reversed >= 5;
      const pair = glyph + neighbor;
      const reversedPair = neighbor + glyph;
      return {
        id: swapped
          ? "convention.exactNeighbor.swapped"
          : reversed > 0
            ? "convention.exactNeighbor.alsoReversed"
            : "convention.exactNeighbor",
        params: {
          glyph,
          ...about("glyph", glyph),
          neighbor,
          ...about("neighbor", neighbor),
          pair,
          reversedPair,
          ...spread,
          usual: follower,
          ...about("usual", follower),
          usualCount: usual.kind === "ExactNeighbor" ? usual.count : 0,
          reversed,
          facing: facing === null ? "none" : FACING[facing],
        },
        queries: [
          ...query("this", pair),
          ...(reversed > 0 ? query("alternative", reversedPair) : []),
          ...query("others", follower === "" ? "" : glyph + follower),
        ],
      };
    }
    case "PooledNeighbor":
      return { id: "convention.pooledNeighbor", params: { glyph, ...about("glyph", glyph), pool: POOL[key.pool], ...spread }, queries: query("this", site) };
    case "RunShape": {
      const exact = pattern.clusters?.find((cluster) => cluster.text === site);
      const [common, reordered] = usualCluster(pattern.clusters, site);
      const shape = usual.kind === "RunShape" ? usual : undefined;
      // A reordering is a headline alternative unless a straight quote faces
      // no known way the two groups share; then it is a plain fact in the
      // details.
      const swap =
        reordered &&
        common !== undefined &&
        (!common.directionless || (known(common.facing) && exact?.facing === common.facing));
      return {
        id: swap
          ? "convention.runShape.swapped"
          : common === undefined
            ? "convention.runShape"
            : reordered
              ? "convention.runShape.reordered"
              : "convention.runShape.common",
        params: {
          glyph,
          ...about("glyph", glyph),
          cluster: site,
          clusterCount: exact?.count ?? 0,
          ...spread,
          usualCluster: common?.text ?? "",
          usualClusterCount: common?.count ?? 0,
          usualSize: shape?.bucket ?? 1,
          usualShapeCount: shape?.count ?? 0,
          facing: common?.facing == null ? "none" : FACING[common.facing],
        },
        queries: [
          ...query("this", site),
          ...query(reordered ? "alternative" : "others", common?.text ?? ""),
        ],
      };
    }
    case "Rarity": {
      const other = usual.kind === "Rarity" ? usual.glyph : null;
      const lookalike = usual.kind === "Rarity" && usual.lookalike;
      const usualText = other === null ? "" : glyphText(other);
      return {
        id: lookalike ? "convention.rarity.lookalike" : "convention.rarity",
        params: {
          glyph,
          ...about("glyph", glyph),
          ...spread,
          hasUsual: other !== null,
          usual: usualText,
          ...about("usual", usualText),
          usualCount: usual.kind === "Rarity" ? usual.count : 0,
          named: nameOf(pattern.glyph) !== undefined && other !== null && nameOf(other) !== undefined,
        },
        queries: [...query("this", glyph), ...query(lookalike ? "alternative" : "others", usualText)],
      };
    }
    case "Casing": {
      const usualForm = usual.kind === "Casing" ? usual.form : "Lower";
      const usualWord = site === "" ? "" : spelled(site, usualForm);
      const { before } = context;
      const after = before === undefined ? undefined : context.snapshot?.terminal(before.glyph, before);
      return {
        id: after === undefined ? "convention.casing" : "convention.casing.afterMark",
        params: {
          word: site,
          form: form(key.form),
          usualForm: form(usualForm),
          usualWord,
          usualCount: usual.kind === "Casing" ? usual.count : 0,
          before: before === undefined ? "" : String.fromCodePoint(before.glyph),
          ...about("before", before === undefined ? "" : String.fromCodePoint(before.glyph)),
          beforeContext: before === undefined ? "bare" : beforeContext(before),
          beforeLower: after === undefined ? 0 : after.cased - after.upper,
          beforeCased: after?.cased ?? 0,
          ...spread,
        },
        queries:
          before === undefined
            ? afterWord(site, usualWord)
            : afterMark({ text: String.fromCodePoint(before.glyph) }, beforeContext(before), site, usualWord, key.form === "Lower"),
      };
    }
    case "WordLength":
      return {
        id: "convention.wordLength",
        params: { word: site, count: pattern.numerator },
        queries: query("this", site, false, true),
      };
    case "Doubled":
      return {
        id: key.separated ? "convention.doubled.separated" : "convention.doubled.bare",
        params: { word: firstWord(site), text: site, ...spread },
        queries: query("this", site, false, true),
      };
    case "LetterRun": {
      const letter = glyphText(pattern.glyph);
      const run = letter.repeat(key.length);
      return {
        id: "convention.letterRun",
        params: {
          letter,
          ...about("letter", letter),
          length: key.length,
          atLeast: key.length === LETTER_RUN_MAX,
          run,
          word: site,
          count: pattern.numerator,
          total: pattern.denominator,
        },
        queries: query("this", run, false),
      };
    }
    case "SentenceStart": {
      const usualWord = site === "" ? "" : spelled(site, "Title");
      return {
        id: "convention.sentenceStart",
        params: {
          glyph,
          ...about("glyph", glyph),
          word: site,
          usualWord,
          ...spread,
          upper: pattern.denominator - pattern.numerator,
        },
        queries: afterMark(glyphPart, "bare", site, usualWord, true),
      };
    }
  }
}

/** A word after the mark in one handoff context: `this` the site's word as
 * written, `alternative` the same word in the usual form, `others` any word
 * in the other case. */
function afterMark(mark: QueryPart, context: BeforeContext, word: string, usualWord: string, lower: boolean): Query[] {
  const head = `${"text" in mark ? escaped(mark.text) : "\\p{Nd}"}${ride(context)}`;
  return [
    ...(word === "" ? [] : [regex("this", `${head}${wordSource(word)}`, [mark, { text: word }])]),
    ...(usualWord === "" ? [] : [regex("alternative", `${head}${wordSource(usualWord)}`, [mark, { text: usualWord }])]),
    regex("others", `${head}${lower ? CAPITAL : LOWER}`, [mark, { class: lower ? "capital" : "lowercase" }]),
  ];
}

/** A word with no mark before it, only a word and riders (or the start of
 * the text): the site's word as written, then in the usual form. */
function afterWord(word: string, usualWord: string): Query[] {
  const head = `(?<=(?:^|${WORD_CHAR})[\\s${OPEN}${CLOSE}${QUOTE}]*)(?<!${WORD_CHAR})`;
  return [
    ...(word === "" ? [] : [regex("this", `${head}${wordSource(word)}`, [{ text: word }])]),
    ...(usualWord === "" ? [] : [regex("alternative", `${head}${wordSource(usualWord)}`, [{ text: usualWord }])]),
  ];
}

/** A number template as a number a reader recognizes: each `9` the next of
 * 1 2 3 … 9 0 1, a leading `0` kept.
 *
 * ```text
 * 9,999 → 1,234     99 999 → 12 345     099 → 012
 * ```
 */
function numberSample(template: string): string {
  let next = 0;
  return template.replace(/9/g, () => String((next += 1) % 10));
}

/** Every number of one template: digits where it has `9`, a zero where it
 * has `0`, its separators, and no digit group joined on either side. */
function numberQuery(purpose: QueryPurpose, template: string): Query {
  const source = [...template].map((char) => (char === "9" ? "\\p{Nd}" : char === "0" ? "0" : escaped(char))).join("");
  const shape = [...template].map((char) => (char === "9" ? { class: "digit" as const } : { text: char }));
  return regex(purpose, `(?<!\\p{Nd}[,.'\u2019\\p{Zs}]?)${source}(?![,.'\u2019\\p{Zs}]?\\p{Nd})`, shape);
}

/** A project finding as one message: the commonest member against the next,
 * how many more there are, and a search for every member but the commonest.
 *
 * ```text
 * describeProject({ group: "Double", placement: "Edge", members: ['"' 7476, '“' 3, '”' 5] }, …)
 *   → { id: "project.mixedQuotes", params: { inWord: false, usual: '"', usualCount: 7476,
 *       other: "”", otherCount: 5, otherBooks: 2, rest: 1, … },
 *       queries: [this ”, this “, others "] }
 * ```
 */
export function describeProject(project: ProjectFinding, context: MessageContext): Message {
  const [usual, other, ...rest] = project.members;
  const name = context.bookName;
  const named = name !== undefined && other.books.length <= NAMED_BOOKS ? other.books.map(name) : [];
  if (project.kind === "NumberShapes") {
    return {
      id: "project.numberShapes",
      params: {
        digits: project.digits,
        usual: numberSample(usual.text),
        usualCount: usual.count,
        other: numberSample(other.text),
        otherCount: other.count,
        otherBooks: other.books.length,
        bookTotal: context.bookCount,
        namedBooks: named.length,
        book1: named[0] ?? "",
        book2: named[1] ?? "",
        rest: rest.length,
      },
      queries: [...[other, ...rest].map((member) => numberQuery("this", member.text)), numberQuery("others", usual.text)],
    };
  }
  const inside = project.placement === "Inside";
  const search = (purpose: QueryPurpose, text: string): Query[] =>
    inside
      ? [regex(purpose, `\\p{L}${escaped(text)}\\p{L}`, [{ class: "letter" }, { text }, { class: "letter" }])]
      : query(purpose, text);
  return {
    id: "project.mixedQuotes",
    params: {
      inWord: inside,
      usual: usual.text,
      ...about("usual", usual.text),
      usualCount: usual.count,
      other: other.text,
      ...about("other", other.text),
      otherCount: other.count,
      otherBooks: other.books.length,
      bookTotal: context.bookCount,
      namedBooks: named.length,
      book1: named[0] ?? "",
      book2: named[1] ?? "",
      rest: rest.length,
    },
    queries: [...[other, ...rest].flatMap((member) => search("this", member.text)), ...search("others", usual.text)],
  };
}
