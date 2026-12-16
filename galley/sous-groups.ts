/**
 * Which group a finding belongs to and how much text it is about, from the
 * message `describe` returns or the onion diagnostic's name.
 *
 * ```text
 * classify({ id: "convention.placement.follows.digit", … })    → { group: "numbers", scope: "span" }
 * classify({ id: "convention.bookRate.follows", params: { digit: false, … } })
 *                                                              → { group: "punctuation", scope: "book" }
 * classify({ id: "hygiene.unidentified", params: { class: "format", … } })
 *                                                              → { group: "characters", scope: "span" }
 * classify({ id: "project.mixedQuotes", … })                   → { group: "punctuation", scope: "project" }
 * classify({ id: "presence.missing", … })                      → { group: "verses", scope: "verse" }
 * classifyDiagnostic("chapter-gap")                            → { group: "verses", scope: "chapter" }
 * classifyDiagnostic("unknown-marker")                         → { group: "usfm", scope: "span" }
 * groupMessageId("verses")                                     → "group.verses"
 * ```
 *
 * A group's name is a catalog entry, `group.<id>` in `sous-messages.en.json`,
 * translated like a message. `titles` is the host's own checks; kitchen puts
 * nothing there. Guide: `sous-messages.md`, "Groups and scope".
 */

// The readers' types only, so this module loads beside them without importing them.
import type { DiagnosticName } from "../onion-wasm/reader.ts";
import type { HygieneName, Message, MessageId, ParamsById } from "./sous-messages.ts";

export type Group = "verses" | "usfm" | "completeness" | "characters" | "punctuation" | "words" | "numbers" | "titles";

export const GROUPS: readonly Group[] = ["verses", "usfm", "completeness", "characters", "punctuation", "words", "numbers", "titles"];

/** How much text a finding is about, widest first. */
export type Scope = "project" | "book" | "chapter" | "verse" | "span";

export const SCOPES: readonly Scope[] = ["project", "book", "chapter", "verse", "span"];

export interface Classified {
  readonly group: Group;
  readonly scope: Scope;
}

export type GroupMessageId = `group.${Group}`;

export function groupMessageId(group: Group): GroupMessageId {
  return `group.${group}`;
}

const HYGIENE: Record<HygieneName, Group> = {
  control: "characters",
  delete: "characters",
  replacement: "characters",
  carriageReturn: "characters",
  backslash: "characters",
  conflict: "characters",
  combiningMark: "characters",
  format: "characters",
  noBreakSpace: "characters",
  noncharacter: "characters",
  doubleSpace: "punctuation",
  doubleSpaceAfterSentence: "punctuation",
  unclosedBracket: "punctuation",
  unopenedBracket: "punctuation",
  digitInWord: "numbers",
  digitBeforeCapital: "numbers",
  spaceInNumber: "numbers",
  heldShift: "words",
};

type Rule<K extends MessageId> = Classified | ((params: ParamsById[K]) => Classified);

const at = (group: Group, scope: Scope): Classified => ({ group, scope });
const hygiene = (params: { class: HygieneName }): Classified => at(HYGIENE[params.class], "span");
const glyph = (scope: Scope) => (params: { digit: boolean }): Classified => at(params.digit ? "numbers" : "punctuation", scope);

const RULES: { readonly [K in MessageId]: Rule<K> } = {
  "hygiene.control": hygiene,
  "hygiene.delete": hygiene,
  "hygiene.replacement": hygiene,
  "hygiene.carriageReturn": hygiene,
  "hygiene.backslash": hygiene,
  "hygiene.conflict": hygiene,
  "hygiene.combiningMark": hygiene,
  "hygiene.format": hygiene,
  "hygiene.noBreakSpace": hygiene,
  "hygiene.noncharacter": hygiene,
  "hygiene.doubleSpace": hygiene,
  "hygiene.doubleSpaceAfterSentence": hygiene,
  "hygiene.digitInWord": hygiene,
  "hygiene.digitBeforeCapital": hygiene,
  "hygiene.spaceInNumber": hygiene,
  "hygiene.heldShift": hygiene,
  "hygiene.unclosedBracket": hygiene,
  "hygiene.unopenedBracket": hygiene,
  "hygiene.unidentified": hygiene,
  "presence.missing": at("verses", "verse"),
  "presence.extra": at("verses", "verse"),
  "presence.empty": at("verses", "verse"),
  "sourceCopy": at("completeness", "verse"),
  "length.long": at("completeness", "verse"),
  "length.short": at("completeness", "verse"),
  "convention.exactNeighbor": at("punctuation", "span"),
  "convention.exactNeighbor.alsoReversed": at("punctuation", "span"),
  "convention.exactNeighbor.swapped": at("punctuation", "span"),
  "convention.pooledNeighbor": at("punctuation", "span"),
  "convention.runShape": at("punctuation", "span"),
  "convention.runShape.reordered": at("punctuation", "span"),
  "convention.runShape.common": at("punctuation", "span"),
  "convention.runShape.swapped": at("punctuation", "span"),
  "convention.placement.follows": at("punctuation", "span"),
  "convention.placement.follows.digit": at("numbers", "span"),
  "convention.placement.precedes": at("punctuation", "span"),
  "convention.placement.precedes.digit": at("numbers", "span"),
  "convention.placement.inside": glyph("span"),
  "convention.rarity": at("characters", "span"),
  "convention.rarity.lookalike": at("characters", "span"),
  "convention.casing": at("words", "span"),
  "convention.casing.afterMark": at("words", "span"),
  "convention.wordLength": at("words", "span"),
  "convention.doubled.bare": at("words", "span"),
  "convention.doubled.separated": at("words", "span"),
  "convention.letterRun": at("words", "span"),
  "convention.sentenceStart": at("words", "span"),
  "convention.bookRate.follows": glyph("book"),
  "convention.bookRate.precedes": glyph("book"),
  "project.mixedQuotes": at("punctuation", "project"),
  "project.numberShapes": at("numbers", "project"),
};

export function classify(message: Message): Classified {
  const rule = RULES[message.id] as Classified | ((params: Message["params"]) => Classified) | undefined;
  if (rule === undefined) throw new Error(`no group for message id "${message.id}"`);
  return typeof rule === "function" ? rule(message.params) : rule;
}

const verses = (scope: Scope): Classified => at("verses", scope);
const usfm: Classified = at("usfm", "span");

const DIAGNOSTICS: Record<DiagnosticName, Classified> = {
  "unclosed-note": usfm,
  "unclosed-char": usfm,
  "unclosed-at-eof": usfm,
  "unterminated-container": usfm,
  "unterminated-milestone": usfm,
  "orphan-closer": usfm,
  "orphan-terminator": usfm,
  "orphan-container-end": usfm,
  "content-outside-sidebar-rule": usfm,
  "unknown-marker": usfm,
  "nested-spelling-misuse": usfm,
  "missing-paragraph": usfm,
  "designator-malformed": verses("verse"),
  "chapter-duplicate": verses("chapter"),
  "chapter-out-of-order": verses("chapter"),
  "chapter-gap": verses("chapter"),
  "verse-duplicate": verses("verse"),
  "verse-out-of-order": verses("verse"),
  "verse-gap": verses("verse"),
  "missing-verse-one": verses("verse"),
  "verse-before-first-chapter": verses("verse"),
  "missing-chapter": verses("chapter"),
  "missing-id": at("usfm", "book"),
  "book-code-unknown": usfm,
  "book-code-not-uppercase": usfm,
  "chapter-without-designator": verses("chapter"),
  "verse-without-designator": verses("verse"),
  "ca-cp-placement": usfm,
  "va-vp-placement": usfm,
  "caller-shape": usfm,
  "numbering-mix": usfm,
  "marker-not-ws-preceded": usfm,
  "delimiter-shape": usfm,
  "empty-paragraph": usfm,
  "attr-trailing-form-deprecated": usfm,
  "attr-both-lists": usfm,
  "attr-terminator-mismatch": usfm,
  "attr-pipe-hint": usfm,
  "attr-unknown-name": usfm,
  "attr-malformed": usfm,
  "attr-required-if": usfm,
  "deprecated-marker": usfm,
  "deprecated-attribute": usfm,
  "marker-out-of-band": usfm,
  "duplicate-id": at("usfm", "book"),
  "paragraph-before-first-chapter": usfm,
  "delimiter-surplus": usfm,
  "duplicate-usfm": usfm,
  "chapter-ends-early": verses("chapter"),
  "verse-beyond-scheme": verses("verse"),
  "designator-glued": verses("verse"),
  "remove-marker": usfm,
  "bridge-empty-verses": verses("verse"),
  "dedupe-verse-number": verses("verse"),
  "block-marker-own-line": usfm,
  "char-marker-line-join": usfm,
  "collapse-blank-lines": usfm,
  "normalize-newlines": usfm,
  "trim-text-edges": usfm,
  "delimiter-single": usfm,
  "designator-ws-single": usfm,
  "marker-ws-at-line-start": usfm,
};

export function classifyDiagnostic(name: DiagnosticName): Classified {
  const classified = DIAGNOSTICS[name] as Classified | undefined;
  if (classified === undefined) throw new Error(`no group for onion diagnostic "${name}"`);
  return classified;
}
