# Sous messages

Why every squiggle fired, as data. `describe` in
[`sous-messages.ts`](sous-messages.ts) turns a finding into one message id,
its parameters, and the searches behind it;
[`sous-messages.en.json`](sous-messages.en.json) is the English reference
catalog in ICU MessageFormat, a headline and details per id. The consumer owns
the final strings, adds languages, and formats every number with its own
`Intl`. Kitchen ships no translation runtime.

`sous_core::messages` is the Rust twin of these three modules, for a host
that reads `Expediter::refresh` natively; `galley/tests/messages_goldens.rs`
pins the two to the same output, line for line
([`messages.md`](../sous-chef/core/src/messages.md)).

```ts
import { FindingsSnapshot } from "@wycliffeassociates/scripture-kitchen/sous-reader";
import { booksByPattern, describe, markBefore } from "@wycliffeassociates/scripture-kitchen/sous-messages";
import catalog from "@wycliffeassociates/scripture-kitchen/sous-messages.en.json";

const snapshot = FindingsSnapshot.open(galley.publish());
const patternBooks = booksByPattern(snapshot);      // once per publication
const finding = snapshot.book("DEU").at(0);
const pattern = finding.kind === "Convention" ? snapshot.pattern(finding.convention.pattern) : undefined;
const { id, params, queries } = describe(finding, pattern, {
  siteText: text.slice(finding.from, finding.to), // the reader has only offsets
  bookCount: snapshot.length,
  bookName: (index) => snapshot.book(index)!.key,
  patternBooks,
  before: markBefore(verseText, siteInVerseText),  // Casing only; see below
  snapshot,
});
const g = (chunks) => chunks.join("");
new IntlMessageFormat(catalog[id].headline, locale).format({ ...params, g });  // the squiggle
new IntlMessageFormat(catalog[id].details, locale).format({ ...params, g });   // "Why?"
```

## Two tiers

Every entry is `{ "headline": ICU, "details": ICU }` over one set of
parameters.

- **Headline**: one fact, and at most one alternative the reader might write
  instead, in about twenty words. No rule internals: never "a group of this
  size", "stands alone", "when another mark follows", a band or a threshold.
- **Details**: the supporting numbers, for a "Why?" expander: what is usual,
  how often, and where.

A comparison reaches the headline only when it is something the reader might
write instead:

| alternative | ids | when |
| --- | --- | --- |
| the same marks in another order | `convention.exactNeighbor.swapped`, `convention.runShape.swapped` | `;'` beside `';`; across a straight quote only when it faces a known way (`'.` closing beside `.'` closing) |
| a lookalike | `convention.rarity.lookalike` | `’` beside `'`, from Unicode's `confusables.txt` |
| the same word in another form | `convention.casing`, `convention.casing.afterMark` | `On` beside `on` |

A SentenceStart row counts what follows the mark, never the word, so its
headline names the mark's habit and claims nothing about the word: “his” is
lowercase after `?` here; this project almost always capitalizes the word
after `?`. Its `usualWord` stays a parameter and an `alternative` query.

Otherwise the headline says only how rare it is, and the usual follower, the
usual class, or the most common group moves to the details.

A straight `"` or `'` does not say whether it opens or closes, so the engine
reads its facing from what stands either side of the run and counts a pair
reversed only among runs facing the same way. Under `opening` or `closing`
the reordering reaches the headline, and the headline names the facing:

```text
id        convention.exactNeighbor.swapped
params    { glyph: "'", neighbor: ".", reversedPair: ".'", reversed: 974, facing: "closing", … }
en        Here [.] comes after the closing quote [']; this project writes [.'] 974 times.
```

Under `inside` or `unknown` it stays a plain fact in the details of
`convention.exactNeighbor.alsoReversed` ("This project also writes `."`,
once"). A group reorders in the headline, `convention.runShape.swapped`, only
when the site's group and the usual one share a known facing.

## For translators

Sefer renders this catalog in every language it ships, so every message is
built to be translated whole.

1. **Whole sentences only.** A tier is plain text with simple arguments
   (`{word}`, `{count, number}`, `<g>{glyph}</g>`), or exactly one `select`
   or `plural` with nothing beside it, whose every branch is again a whole
   message. Translate each branch as its own sentences, and add your
   language's plural categories (`one`, `few`, `many`) beside `=1` and
   `other`. `=1` means exactly one ("only here"), not the `one` category.
2. **Choices in code, sentences in the catalog.** Where branches would
   multiply, `describe` picks a more specific id, so the id already names the
   situation (table below) and each entry stays a few sentences.
3. **No kind's name in a grammatical slot.** A mark is named as itself,
   `<g>{glyph}</g>`, which does not inflect. A kind of mark or of neighbour
   (`a quotation mark`, `a letter`) appears only inside a branch written for
   it, so you inflect it within its own sentence.
4. **Enforced.** `galley/tests/sous_messages.rs` refuses a choice with text
   beside it, renders every branch from parameters that reach it, requires
   each to end a sentence, and caps a tier at sixteen branches.

```text
catalog   {count, plural, =1 {<g>{glyph}</g> right before <g>{neighbor}</g> appears only here in this project.}
                        other {<g>{glyph}</g> right before <g>{neighbor}</g> appears only # times in this project.}}
en        ["] right before [.] appears only 2 times in this project.
```

`#` is the number only directly inside its own plural; inside a nested
`select` `intl-messageformat` prints it as `#`, so a nested branch writes
`{count, number}`.

The ids `describe` splits by situation; every other id is one situation
("Parameters" lists them all):

| id | situation |
| --- | --- |
| `hygiene.control` `.delete` `.replacement` `.carriageReturn` `.backslash` `.conflict` `.combiningMark` `.format` `.noBreakSpace` `.noncharacter` `.doubleSpace` `.doubleSpaceAfterSentence` `.digitInWord` `.digitBeforeCapital` `.spaceInNumber` `.heldShift` | one id per class; the headline chooses by `where`, the details by `fix` and `run` |
| `hygiene.unidentified` | the site text does not show which character it is, so the headline names the class alone |
| `convention.exactNeighbor` | a rare pair the project never writes the other way round |
| `convention.exactNeighbor.alsoReversed` | a rare pair the project also writes the other way round, but not as a habit |
| `convention.exactNeighbor.swapped` | the other way round is the project's habit |
| `convention.runShape` | a rare group of marks, with no usual group to name |
| `convention.runShape.reordered` | the project also writes the same marks in another order |
| `convention.runShape.common` | the details name the most common group holding the mark |
| `convention.runShape.swapped` | the same marks in another order are the project's habit |
| `convention.placement.follows` `.precedes` | a mark beside a class of character it rarely touches |
| `convention.placement.follows.digit` `.precedes.digit` | the same for the pooled digit lane, "A digit" |
| `convention.rarity` | a rare mark; the details may name the most common mark of its kind |
| `convention.rarity.lookalike` | a rare mark that looks like the one the project writes |
| `convention.casing` | a word in a rare case form |
| `convention.casing.afterMark` | the same, with what the project does after the mark before it |

Two limits remain. A count before a noun outside a plural (`({usualCount,
number} times)`) cannot inflect the noun; a language that must can write a
label instead, `(×{usualCount, number})`. Unicode names (`{charName}`,
`{glyphName}`) are English ("Unicode names and code points").

## Glyph tags

A mark in quotation marks cannot be read when the mark is one: `“"” is
followed directly by “(”` asks the reader to find three quotes in `“"”`. So
the catalog never quotes a mark, a pair of marks or a cluster. It wraps each
one in a `<g>` rich-text tag, and `intl-messageformat` hands the tag's
contents to a function the consumer supplies:

```text
catalog   <g>{cluster}</g> appears only here.
params    { cluster: "\":" }
html      g: (chunks) => `<kbd>${chunks.join("")}</kbd>`
          <kbd>":</kbd> appears only here.
plain     g: (chunks) => chunks.join("")
          ": appears only here.
```

- `g` is required: `intl-messageformat` throws when a tag has no function.
  React callers return an element (`<kbd key=…>`) and get an array back.
- A plain-text context should keep a delimiter the mark cannot be; every
  example in this file renders `<g>` as `[…]`.
- Only marks take the tag: every parameter typed `Glyph` (one mark: `glyph`,
  `neighbor`, a mark's `usual`, `letter`, `before`) or `Glyphs` (a pair or a
  group: `pair`, `reversedPair`, `cluster`, `usualCluster`, `run`) in
  `ParamsById`, and the literal `�` of a hygiene message. A letter repeated by
  `convention.letterRun` is a glyph too.
- Words keep typographic quotes, since a word is never one: “Moses”,
  “Kohath's”. There is no word tag.

## Kinds of mark

Readers ask "what's a mark?", so every `Glyph` parameter has a `…Kind`
beside it (`glyphKind`, `neighborKind`, `usualKind`, `letterKind`,
`beforeKind`) naming what it is, for a consumer to show beside the mark. A
`Glyphs` pair or group takes its marks' kinds from those. The English catalog
names the mark itself instead ("For translators", rule 3); a kind reaches a
sentence only as the pool of `convention.pooledNeighbor`, one whole sentence
per pool:

```text
params    { glyph: ",", pool: "quote", … }
catalog   {pool, select, quote {Here <g>{glyph}</g> is followed directly by a quotation mark, which this project rarely does.} …}
en        Here [,] is followed directly by a quotation mark, which this project rarely does.
```

| kind | what it is, from UCD 17.0.0 | e.g. |
| --- | --- | --- |
| `quote` | `Quotation_Mark` | `"` `'` `“` `’` `«` `「` |
| `bracket` | general category `Ps Pe Pi Pf`, not a quote | `(` `)` `[` `⁅` |
| `dash` | `Dash` | `-` `–` `—` `−` |
| `sentenceEnd` | `Sentence_Terminal` | `.` `?` `!` `।` `。` |
| `separator` | `Terminal_Punctuation`, not a sentence end | `,` `;` `:` `،` |
| `digit` | `Nd` (checked first) | `0` `٣` |
| `symbol` | `S*` | `©` `+` `$` `^` |
| `space` | `White_Space` | |
| `letter` | `Alphabetic` | `a` `ñ` |
| `other` | anything else | `*` `/` `&` `#` `§` |

The first five are the engine's own neighbour pools, first match wins, so
`«` is a quote and `−` a dash; the engine pools a letter or a space as
`other`. The table is generated into [`sous-unicode.ts`](sous-unicode.ts)
(`kindOf(scalar)`, `rangesOf(kind)`, `CLOSERS`) by
`cargo run -p sous-core --bin gen-unicode`, and a test fails when it is stale.
Kinds are `select` keys, so a translator words every one; a catalog `select`
over a kind names every one (`sous_messages.rs` checks), `other` included.

## Unicode names and code points

Beside every `…Kind` a `Glyph` parameter also carries `…Name`, its Unicode
name lowercased for prose, and `…Code`, its code point. A lookalike rarity
names both marks, since the two are hard to tell apart on screen:

```text
params    { glyph: "–", glyphName: "en dash", glyphCode: "U+2013",
            usual: "-", usualName: "hyphen-minus", usualCode: "U+002D", named: true, … }
en        [–] en dash (U+2013) and [-] hyphen-minus (U+002D) look alike.
```

- Names come from `UnicodeData.txt` (UCD 17.0.0, pinned beside the other
  extracts) for every punctuation mark and symbol, general category `P*` or
  `S*`, which holds every pooled mark, and for every format character (`Cf`)
  and separator (`Z*`) a hygiene message names. A control (`Cc`) is
  `<control>` there, so it takes its first `NameAliases.txt` alias (`null`,
  `delete`, `next line`). A letter, a digit, a combining mark or a
  noncharacter has no name here, so its `…Name` is empty; `named` says both
  of a rarity's marks have one, and a hygiene class whose message names its
  character is `hygiene.unidentified` when the site does not show one.
- [`sous-unicode-names.ts`](sous-unicode-names.ts) is generated with the
  kinds and staleness-tested the same way: `nameOf(scalar)`,
  `codePointOf(scalar)` (`U+` and at least four uppercase hex digits).
- **Names are English only.** Unicode names are English by definition, and
  the catalog shows them untranslated. A consumer that wants localized names
  needs CLDR's character annotations (`common/annotations/*.xml`), which
  kitchen does not ship; such a catalog should leave `…Name` out and keep
  `…Code`.

## What en_ulb renders

`cargo run --release -p sous-cli -- --publish x.sous testData/exampleCorpora/en_ulb`,
headline then details, `<g>` as `[…]`:

```text
NUM 21:14  …the Wars of Yahweh, \q "... Zahab…                 (facing unknown)
           ["] right before [.] appears only 2 times in this project.
           ["] is followed directly by another mark 129 times in this project, most often [']
           (77). This project also writes [."], once. [".] appears in NUM and JER.
GEN 48:20  …like Ephraim and like Manasseh'." \m In this way…    (facing closing)
           Here [.] comes after the closing quote [']; this project writes [.'] 974 times.
           ['] is followed directly by another mark 496 times in this project, most often ["]
           (416). ['.] appears 3 times, in 3 of 66 books.
2KI 13:17  …Then Elisha said, "Shoot!", and he shot…            (facing closing)
           Here [,] comes after the closing quote ["]; this project writes [,"] 226 times.
           ["] is followed directly by another mark 129 times in this project, most often [']
           (77). [",] appears nowhere else.
PRO 30:15  …four that never say, "Enough": \q1 \v 16 Sheol…
           ["] right before [:] appears only here in this project.
           ["] is followed directly by another mark 129 times in this project, most often [']
           (77).
DEU 7:17   …how can I dispossess them?'— \v 18 do not be afraid…
           ['] right before [—] appears only 6 times in this project.
           ['] is followed directly by another mark 496 times in this project, most often ["]
           (416). This project also writes [—'], once. ['—] appears in 5 of 66 books.
ISA 30:10  …They say to the seers, "Do not see;" \q2 and to the prophets…
           [;"] appears only 2 times; with a closing quote, this project usually writes [";] (6
           times).
           [;] stands alone 4,878 of 4,904 times. Unusual groups like this appear 5 times, all
           in ISA.
EXO 38:26  …those twenty years old and older—603,550 men in all.
           [—] right before a digit appears only 2 times in this project.
           Usually [—] is followed right away by a letter (1,341 of 1,795 times). This happens
           in EXO and JDG.
JOS 21:5   The rest of Kohath’s descendants…
           [’] appears only 2 times in this project; it writes ['] elsewhere (6,292 times).
           It is used in LEV and JOS. [’] right single quotation mark (U+2019) and ['] apostrophe
           (U+0027) look alike.
JOB 3:8    Those who curse the day–may they curse it…
           [–] appears only here in this project; it writes [-] elsewhere (843 times).
           It is used nowhere else. [–] en dash (U+2013) and [-] hyphen-minus (U+002D) look alike.
JOB 12:23  …and he also destroys them; \q2 He enlarges nations…
           “He” is capitalized here; this project writes “he” (6,889 times).
           Of its 6,893 uses in the middle of a sentence, this form appears 4 times, in 3 of 66
           books. After [;], the next word is lowercase 4,367 of 4,891 times.
EXO 3:14   God said to Moses, "I AM THAT I AM."
           “THAT” is written in all capitals here; this project writes “that” (8,593 times).
           Of its 8,594 uses in the middle of a sentence, this form appears only here.
JOB 41:15  …which are a terror? \q \v 15 his back is made up of rows of shields
           “his” is lowercase after [?] here; this project almost always capitalizes the word after
           [?].
           After [?], this project capitalizes the next word 2,162 of 2,165 times. A lowercase
           word follows it 3 times, in 3 of 66 books.
DEU 27:15  'May the man be cursed who makes a a carved image…
           “a” is written twice in a row here (“a a”).
           The project does this nowhere else; “a” appears 9,280 times.
PSA 81:1   Shout joyfullly to God our strength
           [l] is written 3 times in a row here (“joyfullly”).
           Of the 24,318 places this project repeats [l], this is the only one with 3.
```

A mark with a letter on both sides is judged as one joint key, inside a word,
with no usual class; from `corpora/nya.txt`:

```text
ISA 29:16  …Sibanani bumbe ine"pa vintu…
           ["] inside a word, with letters on both sides, appears only 13 times in this project.
           Of the 6,805 times this project uses ["], 13 have a letter on both sides. This happens
           in 6 of 62 books.
```

## Hygiene fixes

A hygiene message names the character and where it is. The row's site
(`codec/README.md`, "The hygiene site") gives `where`; the site text gives
the character, the run's first scalar, found at the end of the span the
anchor names:

```text
row       MisplacedFormat · BesideSpace · AtEnd · run 1     siteText "ت‌" (the letter, then U+200C)
id        hygiene.format
params    { class: "format", where: "space", charName: "zero width non-joiner", charCode: "U+200C", fix: "remove", … }
en        An invisible formatting character is here beside a space: zero width non-joiner (U+200C).
          One character of this kind is here. It shows nothing, or something unexpected, on the
          page. It joins or breaks nothing here, so removing it changes nothing on the page, and a
          search for the word then finds it.
```

One habit is thousands of rows, so a consumer may show one row per
(book or project, class, placement) and offer one fix for all of it:

```ts
for (const group of snapshot.hygieneGroups({ scope: "book" })) {
  group.key;      // { book: 42, class: "NoBreakSpace", placement: "BesideSpace" }
  group.count;    // 8157
  group.at(0);    // the first row, decoded
  group.fix();    // [{ bookIdx: 42, from: 90311, to: 90312 }, …] last first, or null
}
```

Every fix is a deletion, applied in the order given. `hygieneFix(row,
snapshot.coordinateSpace)` is one row's. `sous_core::hygiene::groups` is
the same in Rust, and `testData/hygiene/groups.json` holds the two equal.

| class | placement | fix | `fix` |
| --- | --- | --- | --- |
| control, delete, noncharacter, a NUL run | any | remove | `remove` |
| no-break space | beside a space, at an edge, alone | remove | `remove` |
| no-break space run | between two non-spaces | keep one | `keepOne` |
| format (BOM, ZWNJ, ZWSP, …) | beside a space or punctuation, at an edge, alone | remove | `remove` |
| format run of one scalar a lone copy of which joins or breaks the letters around it (ZWSP, ZWNJ, ZWJ) | between two letters | keep one | `keepOne` |
| any other format, such as a BOM between letters | | none | `none` |
| U+FFFD | | none: a character is already lost | `none` |
| C1 control | | none: mis-decoded text | `none` |
| stray CR, backslash, conflict line, free combining mark | | none: removing or keeping is a judgment | `none` |

"Keep one" is the row's `loneIsSilent`: the run repeats one scalar, and
that scalar alone between the same neighbours is no finding. It keeps the
run's first scalar, not the span's.

`fix` is the table's answer for the class and placement. A row whose own
deletion is not certain is left out of `group.fix()`, though its message
still says what removing it does:

- `anchor` `Neither`: the span is wider than the run on both sides, as a
  ZWNJ after a conjunct is, or crosses removed markup, so the run's
  position in it is unknown.
- Not `oneUnit`, or saturated, and not an `Exact` removal: `run` is no
  UTF-16 length. An astral format alone in its span is still removed whole.
- A UTF-8 publication: only an `Exact` removal, since a scalar's byte
  width is not on the row.

So a group's `fix()` may cover fewer rows than `count`; the rows it leaves
are the ones to review by hand. Why a ZWNJ before a space is worth removing
though the page shows nothing: an exact search for `word ` misses `word‌ `,
and anything keyed on a word's exact text (word counts, pairing, a
concordance) sees two spellings of one word.

## Queries

`describe` also returns `queries`: searches a consumer may run on demand to
show every occurrence behind a message. They are rich data; consumers choose
what to show their audience, and none is run for them.

```ts
type Query =
  | { kind: "literal"; purpose; needle: string; caseSensitive: boolean; wholeWord: boolean }
  | { kind: "regex"; purpose; source: string; flags: "u"; shape: QueryPart[] };
// purpose: "this" | "alternative" | "others"
// QueryPart: { text } | { class: "letter" | "digit" | "space" | "punctuation" | "capital" | "lowercase" }
```

A regex's `source` is for the search; its `shape` is for people. Show the
shape, never the source:

```text
source  \?[\s\p{Ps}]*[\p{Uppercase}\p{Lt}]      shape  [{ text: "?" }, { class: "capital" }]
source  \p{L}’\p{L}                           shape  [{ class: "letter" }, { text: "’" }, { class: "letter" }]
```

```text
JOB 41:15  …which are a terror? \q \v 15 his back…          (SentenceStart, after `?`)
  this         \?[\s\p{Ps}]*his(?![\p{L}\p{M}\p{N}])          1 in en_ulb: this site
  alternative  \?[\s\p{Ps}]*His(?![\p{L}\p{M}\p{N}])          4
  others       \?[\s\p{Ps}]*[\p{Uppercase}\p{Lt}]             2,143
JOB 12:23  …destroys them; \q2 He enlarges nations…          (Casing, `before` is `;`, bare)
  this         ;[\s\p{Ps}]*He(?![\p{L}\p{M}\p{N}])            2
  alternative  ;[\s\p{Ps}]*he(?![\p{L}\p{M}\p{N}])            543
  others       ;[\s\p{Ps}]*\p{Lowercase}                      4,373
GEN 41:45  …priest of On, as a wife.                         (Casing, no mark before)
  this         (?<=(?:^|[\p{L}\p{M}\p{N}])[\s\p{Ps}\p{Pe}\p{Pi}\p{Pf}"'＂＇]*)(?<![\p{L}\p{M}\p{N}])On(?![\p{L}\p{M}\p{N}])
                                                               4
  alternative  the same with on                                4,016
```

JOB 41:15's `this` finds only itself: the corpus's other two lowercase words
after `?` are `you` (JER 49:4) and `says` (ACT 7:49), other words.

| purpose | means | literal | regex |
| --- | --- | --- | --- |
| `this` | the finding's own form, wherever else the project writes it | `;"`, `’`, `a a` (whole word) | `—\p{Nd}` (an em dash right before a digit), the site's word after its mark as written |
| `alternative` | what the reader might write instead | `";` (also across a straight quote), `'` for `’` | the same word after the same mark in the usual form (`His`, `he`) |
| `others` | the comparison the details name | `'"` (the usual follower), `."'"` (the most common group), `"` (the pool's most common mark) | `—\p{Alphabetic}` (the usual class), any word of the other case after the mark (the habit) |

- A literal goes to galley's find, `findAll(needle, { caseSensitive,
  wholeWord, scope })`, which searches the projection, the verse text a
  reader sees, so a needle of marks alone (`;"`) is found like any other;
  `caseSensitive: false` is the simple lowercase fold.
- A regex is for what a literal cannot say. The consumer runs it in
  JavaScript, `new RegExp(source, flags)` (add `g` to iterate), over **verse
  text with markers removed**, a book's or a chapter's at a time: a handoff
  can cross a verse boundary (JOB 41:15's `?` ends verse 14). Sources are
  trusted kitchen output: built only from escaped marks, the site's own word
  with every syntax character escaped, and fixed Unicode classes. Every regex
  is case-sensitive, and a word ends at a Unicode lookahead,
  `(?![\p{L}\p{M}\p{N}])`, since `\b` is ASCII-only even with `u`.
- Where regexes appear:
  - **Placement and book rate**: the glyph beside the class it touches, and
    beside its usual class as `others`: `—\p{Nd}`, `\s—`, `,\p{Alphabetic}`,
    `)[^\p{Alphabetic}\p{Nd}\s]`. The pooled digit lane's glyph is `\p{Nd}`.
    A site that holds its neighbour as well keeps its literal `this` (`),`).
    A mark inside a word has only `this`, the glyph between two letters:
    `\p{L}"\p{L}`.
  - **SentenceStart**: the mark, bare riders, then the site's word as
    `this`, capitalized as `alternative`, and any capital as `others`. The row
    counts bare handoffs only, so between the mark and the word stand only
    white space and opening brackets; a quote or a closing bracket there is
    another context the row never counts (`?" he said`).
  - **Casing** with `context.before`: the mark, the riders of its context
    (`bare`, `quoted`, `bracketed`, `both`), then the site's word as `this`,
    the usual form's spelling as `alternative` (none for `mixed`), and any
    word of the other case as `others`. Without a mark (`markBefore` found a
    word first) the word must follow a word through riders, or open the text,
    as `this` and `alternative`; there is no `others`. Pass `before` whenever
    the site follows a mark, or `this` will not find its own site.
  - A bare word as a literal is never a query: `his` alone finds every `his`
    in the project, not the finding's case.
- The riders are Unicode classes close to the engine's ride rule: an opening
  bracket is `\p{Ps}`, a quote `\p{Pi}\p{Pf}` or a directionless `"'＂＇`, a
  closing bracket `\p{Pe}`. A regex is a lookup aid over verse text, and may
  differ slightly from the engine's pool-based classes in `sous-unicode.ts`:
  `「` and `„` are `Ps` but pool as quotes, and `⸂` is `Pi` but pools as a
  bracket.
- A placement or book-rate site that holds only its glyph has no literal
  `this`: the class it touches is no literal, and the glyph alone would find
  every use. Its regex says it.
- Hygiene, presence, source-copy and length messages carry none.

## Stable identity

**A persisted contract.** A consumer saves suppressions ("this is fine") to
disk, so it needs a name for a finding that survives reloads, republishes,
edits elsewhere in the project, and settings changes.
[`sous-identity.ts`](sous-identity.ts) builds three, as pure functions over a
decoded row and context only the consumer holds:

```ts
import { identityOf, ordinalOf, patternIdentity, siteIdentityOf } from "@wycliffeassociates/scripture-kitchen/sous-identity";

const siteText = text.slice(finding.from, finding.to);
const ordinal = ordinalOf(verseText, siteText, siteInVerse);   // earlier identical starts in the verse
const site = { verseRef: "EXO 38:26", siteText, ordinal };
const bookKey = (index) => snapshot.book(index)!.key;          // BookRate only
patternIdentity(pattern, { bookKey })      // v1:p:Placement:2014:next:Digit
identityOf(finding, pattern, { ...site, bookKey })
                                           // v1:f:p:Placement:2014:next:Digit:EXO 38%3A26:—:0
siteIdentityOf(site)                       // v1:s:EXO 38%3A26:—:0
hygieneSubjectIdentity(finding, "IJ")      // v1:hs:HeldShift:IJ, a held Shift by its capitals
hygieneSubjectIdentity(finding, ")")       // v1:hs:Bracket:(), an unmatched bracket by its pair
projectIdentity(project)                   // v1:pq:Double:edge, mixed quote marks at a word's edge
```

| identity | means | fields after `v1` |
| --- | --- | --- |
| `v1:p:…` | this claim, anywhere | `p`, the channel, the glyph as hex (`digit` for the pooled digit lane) or a word's 16-hex hash, then the key: ExactNeighbor the neighbour's hex; PooledNeighbor the pool; RunShape `pure`/`mixed` and the size bucket; Placement the side (`prev`, `next`, or `both` inside a word) and class; LetterRun the length; Casing the form; Doubled `bare`/`separated`; BookRate the side, class and book key; Rarity, SentenceStart, WordLength nothing more |
| `v1:f:…` | this finding here | `f`, the pattern's fields from `p` on (or `hygiene` and its class, `presence` and its kind, `sourceCopy`, `length`), then the verse, the site's text and the ordinal |
| `v1:s:…` | this text here, whatever flags it | `s`, the verse, the site's text and the ordinal |
| `v1:o:…` | this onion diagnostic here | `o`, the diagnostic's name, then the verse, its span's text and the ordinal |
| `v1:hs:…` | this hygiene finding's subject, anywhere | `hs`, the class, then the site's text; `HeldShift` has its two capitals (`v1:hs:HeldShift:IJ`), and both bracket classes share their pair (`v1:hs:Bracket:()`); no other class has one |
| `v1:pq:…` | this project finding | `pq`, the group (`Single`, `Double`), then the placement (`inside`, `edge`): `v1:pq:Double:edge` |
| `v1:os:…` | this onion diagnostic's subject, anywhere | `os`, the name, then the marker (`unknown-marker`, `deprecated-marker`) or the marker and attribute (`attr-unknown-name`); no other diagnostic has one |

- **Onion diagnostics.** The same contract over a lint report, with the
  name from `code().name` and the text sliced from `span()` and `second()`:

  ```ts
  diagnosticIdentityOf("unknown-marker", { verseRef: "GEN 1:1", siteText: "\\zqq", ordinal: 0 })
                                             // v1:o:unknown-marker:GEN 1%3A1:\zqq:0
  diagnosticSubjectIdentity("attr-unknown-name", '|nope="x"', "\\w")
                                             // v1:os:attr-unknown-name:w:nope
  ```

  A subject is the marker as written without `\` or `+`. An
  `attr-unknown-name` list with a bare value, or with more than one name
  outside `x-`/`z-`, does not say which name is unknown and has no subject. Ordinals count
  starts as `ordinalOf` does, so a closer counts: `\zqq*` holds a `\zqq`.
  `galley/tests/sous_conformance.mjs` pins real lint output in
  `galley/tests/fixtures/onion/identities.txt`.
- **Never in it:** the pattern's index, its band, counts, shares, a
  WordLength's deviation, a book's position, or anything else a setting or an
  edit elsewhere moves. The pattern index and the book position change with
  every republish; the numbers change with every edit.
- **Why a site identity too:** a settings change can move which rule
  headlines a site (a Placement row fires where a RunShape row did), which
  changes `v1:f`. Save `v1:s` for "this text is fine, whatever flags it", and
  `v1:f` for "this rule is wrong here".
- **Consumer context.** `verseRef` is the verse as the consumer names it
  (`GEN 1:2`), `siteText` the finding's span sliced from the book's text (the
  same string `describe` takes), and `ordinal` how many identical `siteText`s
  start earlier in that verse, 0-based. `ordinalOf(verseText, siteText, at)`
  counts them, overlapping starts included. Whatever text the consumer counts
  in, it must count the same way every time: the ordinal is saved.
- **Escaping.** Fields are `:`-separated; `%`, `:`, and the C0 controls and
  DEL inside a field become `%XX` (`GEN 1%3A2`). The verse, site text and
  ordinal are always the last three fields.
- **Changing it requires a migration.** The `v1` prefix names the format.
  Any change to what goes in, its order, its spelling or its escaping is a new
  version, and every saved identity needs migrating. A word's hash is the
  engine's wire hash, so an engine change to that hash is a format change
  too. `sous-chef/messages.test.mjs` pins the identities of every finding of
  the committed golden publications in `galley/tests/fixtures/sous/identities.txt`
  and fails loudly when they move.

## Project findings

A project finding names no place, so `describeProject` takes the finding from
`snapshot.projects()` and no site. The commonest member is `usual`, the next
is `other`, and `rest` counts the members after it. Each query searches one
member's mark. Inside a word, the query requires a letter on each side.

```ts
for (const project of snapshot.projects()) {
  const { id, params, queries } = describeProject(project, { bookCount, bookName });
  // project.mixedQuotes: This project writes " and ” as quotation marks, two marks that look alike.
  //   " appears 7,476 times and ” 5 times, and 1 more marks like them appear too. ” is in PSA and ROM.
}
```

## Naming the books

When the count sits in one or two books, `namedBooks` is how many are named
and `book1`, `book2` name them through `context.bookName`: "all in ISA", "in
NUM and JER". A larger spread is counted: "in 5 of 66 books". One book is the
finding's own. Two need `context.patternBooks`, which `booksByPattern`
builds from one pass over the snapshot's findings; without it a two-book
spread is counted. `namedBooks` is 0 whenever the books are counted.

## Groups, scope and settings

What a squiggle's popup needs beside its message: a group to colour and filter
by, how much text it is about, and the settings an "adjust rule" opens.

```ts
import { classify, classifyDiagnostic, groupMessageId } from "@wycliffeassociates/scripture-kitchen/sous-groups";
import { settingsOf, SOUS_SETTINGS } from "@wycliffeassociates/scripture-kitchen/sous-settings";

classify(describe(finding, pattern, context))   // { group: "numbers", scope: "span" }  a digit's placement
classify(describeProject(project, context))     // { group: "punctuation", scope: "project" }
classifyDiagnostic("verse-gap")                 // { group: "verses", scope: "verse" }
catalog[groupMessageId("numbers")].headline      // "Numbers"
settingsOf(codeOf(finding, patterns))           // ["doubled", "doubled_bare", …, "support_floor"]
```

- **Group**: `verses`, `usfm`, `completeness`, `characters`, `punctuation`,
  `words`, `numbers`, `titles`. `titles` is the host's own checks (book names,
  chapter labels); kitchen puts nothing there. Decided from the message id,
  and from its params where the id alone cannot say: `digit` on a placement
  inside a word or a book rate, `class` on `hygiene.unidentified`. Onion's
  numbering diagnostics, and the repairs that bridge empty verses or drop a
  repeated verse number, are `verses`; every other one is `usfm`. An id
  neither record holds throws, naming it.
- **Scope**: `project` (`project.*`), `book` (one book differs, a book with no
  `\id` or a second one), `chapter` (a chapter missing, repeated or out of order), `verse`
  (missing, extra, empty, too long or short, copied, a verse misnumbered) or
  `span` (one mark, word or character). The consumer hides and filters by
  it; kitchen links no finding to another.
- **Group names** are catalog entries, `group.<id>`: the headline is a short
  name, the details one sentence of what it holds. Translate them as messages.
- **`settingsOf(code)`**: the finding's check's own settings in
  `SOUS_SETTINGS` order, then the general ones that check reads
  (`support_floor`, `word_support_floor`). `hygiene.DoubleSpace` has no check
  but opens the sentence-spacing vote's settings, which decide whether a
  double space after a sentence's end publishes as it. Every other hygiene
  code with no check, and every onion diagnostic, opens none.
- **Turning a kind of finding off** is the consumer's, keyed by its code
  (`hygiene.DoubleSpace`, `convention.Doubled`, onion's `verse-gap`): one "show
  this kind" toggle at the top of every "adjust rule" panel, above whatever
  `settingsOf` opens. Hiding recomputes nothing. A check's own switch in
  `SOUS_SETTINGS` is different: it stops the measuring, which can move other
  checks (Placement and RunShape count what ExactNeighbor explains). So hygiene
  classes have no switches: hiding covers them.

## The mark before a word

A Casing message can say what this project does after the mark in front of
the word, from the publication's terminal section (`codec/README.md`): "After
`;`, the next word is lowercase 4,367 of 4,891 times." The consumer supplies
the mark, since only it holds the text, and the snapshot to look it up in.

`markBefore(text, at)` walks back from `at` by the engine's ride rule
(`substrate::ride_of`): white space is skipped, a quotation mark rides and
sets `quoted`, a closing bracket rides and sets `bracketed`, an opening
bracket rides and marks nothing, and the first other mark is the glyph. A
letter or digit first means no mark, and the sentence is left out. `text` is
verse text with markers removed, as the engine read it: a raw `\q2` between
`;` and `He` would read as the digit `2`. The id is `convention.casing`,
without the sentence, when no mark was given or the corpus never handed a
cased letter off from that mark in that context, and
`convention.casing.afterMark` otherwise. The section carries raw counts only: whether a context forces a
capital, frees one, or is mixed is the judge's call
(`terminal_upper_share_bp`, `terminal_lower_share_bp`), and no message
restates it. SentenceStart needs none of this: its row is already the count
after its own mark, bare.

## The four questions

Every squiggle answers them, and a message that cannot is a kitchen gap rather
than a wording problem.

1. **What was seen.** The glyph or word, and what it touches.
2. **How often.** The count against the total it is measured against, named in
   the glyph's own terms: "of 54,723 commas", never "of sites".
3. **What is normal instead.** The usual alternative and its count.
4. **How widespread.** Books with it, named when there are few.

The headline answers 1 and 2, and 3 when the alternative is one the reader
might write; the details answer the rest.

## Rules

- **The glyph's point of view, touching.** The claim is adjacency, so the
  catalog says "right before" or "right after". The id names the glyph's
  relation: `…follows` means the neighbour is before the glyph, `…precedes`
  that it is after.
- **One headline.** A site may match several rows, and the finding names only
  its finest. `describe` reads that one pattern; never list every reason bit.
- **Counts, not percents, for a doubling.** "The project does this nowhere
  else; “Moses” appears 895 times", not "0.11%".
- **Silence is not "all clear".** The checks find a minority against a
  majority. With no majority there is nothing to measure against, so an empty
  list means no habit was found, not that the text is consistent. Never render
  it as a pass.
- **A genuine minority still needs the why.** EXO 38:26's em dash before a
  digit is correct, rare style. Its value is a message plain enough to dismiss
  in a second.
- **Never** "error", "wrong", "incorrect", or "unconventional", and none of the
  engine's words: channel, run shape, placement, nonletter, band, basis points,
  sites.

## Parameters

- Numbers are raw: counts are integers, `rate` and `baseline` are fractions of
  one for a `percent` format. Format them with the reader's locale.
- Enums are `select` keys and never engine names: a class is
  `letter | space | digit | punctuation`, a case form
  `lowercase | capitalized | allCaps | mixed`.
- Booleans are `select` keys too (`true`, `other`).
- `siteText` is required for a word, cluster, or doubling: the pattern keys a
  word by hash, so the word comes from the text. Without it those params are
  empty strings.
- `bookTotal` is `context.bookCount`; `book` is `context.bookName(index)`, or
  the book's 1-based position when no namer is given.
- Every convention id with a spread carries `count` `total` `books`
  `bookTotal` `namedBooks` `book1` `book2`.

Questions below: **1** seen, **2** how often, **3** normal instead,
**4** how widespread.

| id | means | params (question) |
| --- | --- | --- |
| `convention.placement.follows` | the glyph touches a class on its left that it rarely touches | `glyph` `neighbor` (1); `count` `total` (2); `usual` `usualCount` (3); spread (4) |
| `convention.placement.follows.digit` | the same for the pooled digit lane | as above; `glyph` is the site's own digit |
| `convention.placement.precedes` | the same on its right | as above |
| `convention.placement.precedes.digit` | the same for the pooled digit lane | as above |
| `convention.placement.inside` | the glyph has a letter on both sides, inside a word, which the project rarely writes | `glyph` `digit` (1); `count` `total` (2); spread (4); no usual: the rest of `total` is it |
| `convention.bookRate.follows` | one book puts the glyph after a class far more often than the others | `glyph` `digit` `neighbor` (1); `count` `total` `rate` `book` (2); `baseline` `otherBooks` (3, 4) |
| `convention.bookRate.precedes` | the same on its right | as above |
| `convention.exactNeighbor` | the glyph is directly followed by a mark it rarely precedes, and never the other way round | `glyph` `neighbor` `pair` `facing` (1); `count` `total` (2); `usual` `usualCount`, `reversed` `reversedPair` (3); spread (4). `facing`: which way a straight quote in the pair faces, `none` without one; `reversed` then counts only runs facing the same way |
| `convention.exactNeighbor.alsoReversed` | the same, and the project also writes the pair the other way round, but not as a swap | as above; the details name `reversedPair` `reversed` |
| `convention.exactNeighbor.swapped` | the same pair, which the project writes the other way round at least as often and at least 5 times; with a straight quote (`"`, `'`) only when it faces `opening` or `closing`, and the headline names the facing | as above; `reversedPair` `reversed` are the headline's alternative |
| `convention.pooledNeighbor` | the glyph is directly followed by a kind of mark it rarely precedes (off by default) | `glyph` `pool` (1); `count` `total` (2); spread (4) |
| `convention.runShape` | the glyph sits in a group of marks the project rarely writes, and no recurring group holds it | `cluster` `glyph` `clusterCount` (1); `count` `total` (2); `usualSize` `usualShapeCount` (3); spread (4) |
| `convention.runShape.reordered` | the same, and a recurring group holds the same marks in another order | as above, and `usualCluster` `usualClusterCount` (3) |
| `convention.runShape.common` | the same, and the details name the most common recurring group holding the glyph | as above |
| `convention.runShape.swapped` | the group reordered, with no straight quote or with both groups sharing a known facing, so the headline names it | as above, and `facing`, the usual cluster's |
| `convention.rarity` | a character the project almost never uses | `glyph` (1); `count` (2); `hasUsual` `usual` `usualCount` (3); spread (4). The details name the pool's most common mark when `hasUsual` |
| `convention.rarity.lookalike` | the same, when Unicode's `confusables.txt` draws it and the usual mark alike (`’`/`'`, `“`/`"`, `–`/`-`; not `—`/`–`), so the headline names the usual one | as above, and `named` |
| `convention.casing` | a word in a case form the project rarely gives it mid-sentence | `word` `form` (1); `count` `total` (2); `usualForm` `usualWord` `usualCount` (3); spread (4) |
| `convention.casing.afterMark` | the same, when `context.before` names a mark the terminal section has counts for | as above, and `before` `beforeContext` `beforeLower` `beforeCased` (3) |
| `convention.wordLength` | a word far longer than the project's usual word (off by default) | `word` (1); `count` (2) |
| `convention.doubled.bare` | a word written twice with only a space between | `word` `text` (1); `count` `total` (2); spread (4) |
| `convention.doubled.separated` | a word written twice with punctuation between | as above |
| `convention.letterRun` | one letter repeated more times than the project ever repeats it | `letter` `length` `atLeast` `run` `word` (1); `count` `total` (2) |
| `convention.sentenceStart` | a lowercase word after a mark the project almost always capitalizes after | `glyph` `word` (1); `count` `total` (2); `usualWord` `upper` (3); spread (4) |
| `hygiene.<class>` | a character that does not belong in text, one id per `class` | `class` `where` `charName` `charCode` (1); `run` `atLeast` (2); `fix`, what removing it does ("Hygiene fixes") |
| `hygiene.unidentified` | the same, when the site text does not show the character a class names | as above, `charName` and `charCode` empty |
| `presence.missing` | source verses this book lacks | `keys` `atLeast` (1, 2) |
| `presence.extra` | verses the source lacks | as above |
| `presence.empty` | verses empty here but not in the source | as above |
| `sourceCopy` | words copied exactly from the source verse | `run` (1); `eligible` (2) |
| `length.long` | a verse much longer than usual against its source | `deviation` (2); `inBook` (4) |
| `length.short` | a verse much shorter than usual against its source | as above |

Enum values: `beforeContext` `bare | quoted | bracketed | both`; `facing`
`opening | closing | inside | unknown | none`; `neighbor`
and `usual` on placement and book rate `letter | space | digit | punctuation`;
`form` and `usualForm` `lowercase | capitalized | allCaps | mixed`
(`usualWord` is empty for `mixed`); every `…Kind`
`quote | bracket | dash | sentenceEnd | separator | digit | symbol | letter |
space | other`; `pool` the same without `letter` and `space`;
`class` `control | delete | replacement | carriageReturn | backslash | conflict |
combiningMark | format | noBreakSpace | noncharacter | doubleSpace |
doubleSpaceAfterSentence | digitInWord | digitBeforeCapital | spaceInNumber |
heldShift`; `where`
`space | edge | letters | punctuation | alone | other`; `fix`
`remove | keepOne | none`. `digit` is true on the
pooled digit row of `convention.placement.inside` and book rate, whose `glyph`
is the site's own digit.

`galley/tests/sous_conformance.mjs` describes every finding of the golden
publications and checks each id has both tiers and well-formed queries;
`sous-chef/messages.test.mjs` reaches every id from `describe`;
`sous_messages.rs` checks the id list, that every entry is exactly a headline
and details, every argument of either tier against `describe`, that tags
balance within every branch, that `<g>` is the only tag and holds every
`Glyph` parameter and nothing else, that every tier is whole sentences and
every branch renders one ("For translators"), the forbidden words in both
tiers, and the rule internals no headline may name.
