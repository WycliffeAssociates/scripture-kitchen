# recipe

The Greek and Hebrew texts every translation is cooked from, as two packs read in place:
MACULA's tokens (lemma, morphology, class, role) in verse order, and TIPNR's people and
places on the name tokens. One pack per testament, `org` versification. A full pack
(`nt.full.recipe`, `ot.full.recipe`) is the same pack plus every other MACULA TSV column per
token: surface text, what follows it, glosses, Louw–Nida, SDBH, frames and referents, and
MACULA's lowfat syntax trees: sentences, word groups and resolved references.

## API

```rust
let nt = Recipe::open(&bytes)?;          // checks every bound and code once; copies nothing
nt.meta()      → Meta { testament: New, schema: 3, versification: "org", licences: [..],
                        tokens: 137741, verses: 7939, lemmas: 5441, morphs: 1372, entities: 4248 }

nt.verse(VerseId::parse("LUK 3:36")?)    // None if the pack has no such verse
  → … Token { index: 32216, lemma: 1546, morph: 3, class: "noun", role: "",
              content: true, name: true, gentilic: false, entity: Some(2195),
              macula: MaculaId { word: 8, morpheme: 0, implied: false } } …
nt.find(VerseId::parse("LUK 3:36")?, MaculaId { word: 8, morpheme: 0, implied: false })  → Some(32216)
nt.lemma(1546)  → Lemma { strong: "3575", gloss: "Noah", lemma: "Νῶε", count: 8, group: 1546 }
nt.morph(3)     → Morph { tag: "N-PRI", dims: [("number", "singular"), ("gender", "masculine"), ("case", "genitive")] }
nt.entity(2195) → Entity { ustrong: "H5146", name: "Noah", dstrongs: ["H5146", "G3575"] }

nt.lemma_id("Νῶε")                       → Some(1546)     fold_lemma/1's Key: "Νω\u{342}ε" too; "νῶε" is None, Key keeps case
nt.lemma_ids("λέγω", Fold::Key)          → [65, 156, 681]   every id so spelled; Fold::None compares bytes
nt.lemma_id("λέγω")                      → None           Strong's numbers λέγω three ways: use lemma_ids or group
nt.lemmas_like("νωε")                    → [1546]         Fold::Loose, lowercase: a search, so maybe several
nt.occurrences_of_lemma(1546)  → [MAT 24:37, MAT 24:38, LUK 3:36, …, 2PE 2:5]  verse ids, ascending; scans the lemma column
nt.occurrences_of_group(id)    → every verse of any lemma in the group; scans the lemma column
nt.occurrences_of_entity(2195) → the same eight; scans the names
nt.verse_ids() / nt.token(i) / nt.verse_of(i)
nt.dimensions()                the sorted code table, not a Morph's `dims` order (Hebrew `type` is last there): look one up by name, word.is("mood", "indicative") or the `dims` pairs

let full = nt.full()?;                   // None on a slim pack; nt.has_full() → bool
full.verse_text(VerseId::parse("JHN 1:1")?)
  → Some("Ἐν ἀρχῇ ἦν ὁ λόγος, καὶ ὁ λόγος ἦν πρὸς τὸν θεόν, καὶ θεὸς ἦν ὁ λόγος.")
let i = nt.find(VerseId::parse("JHN 1:1")?, MaculaId { word: 5, morpheme: 0, implied: false })?;
full.text(i)      → Some("λόγος")        full.after(i)   → Some(",")
full.gloss(i)     → Some("Word")         full.english(i) → Some("word")
full.lemma(i)     → Some("λόγος")        this token's own spelling, beside its lemma id's
full.get(i, Field::Ln)      → Some("33.100")       full.get(i, Field::Domain) → Some("033006")
full.get(i, Field::Type)    → Some("common")       Hebrew: e.g. Some("cardinal number"), from the morph
full.get(i, Field::Frame)   → Some("")             MAT 1:2 ἐγέννησεν: "A0:n40001002001 A1:n40001002004"
full.get(i, Field::Sdbh)    → None                 a column this testament's TSV does not have
full.fields()               → ["text", "after", "normalized", "lemma", …]   pack order
```

The full columns, by testament (`Field::name` is the TSV's column name):

| | NT (MACULA Greek) | OT (MACULA Hebrew) |
|---|---|---|
| words | `text` `after` `normalized` | `text` `after` `transliteration` |
| lexicon | `lemma` `english` `gloss` | `lemma` `english` `gloss` `sensenumber` `greek` `greekstrong` |
| semantics | `type` `domain` `ln` | `lexdomain` `contextualdomain` `coredomain` `sdbh` `extends` (`type` is a morph dimension) |
| syntax | `frame` `subjref` `referent` | `frame` `subjref` `participantref` |

- `mandarin` is in neither pack: not needed for our uses (Will, 2026-12-13). recipe-gen
  names it in a skip list, so a column it has never seen is still refused.
- Every other column is a slim one, or a copy recipe-gen checks row by row and refuses
  when it differs: Hebrew `stronglemma` is `lemma`, and `ref`'s `!n` is the `xml:id` word.
  Strong's needs no column: the lemma table is keyed by the TSV's own `strong` /
  `strongnumberx` string.
- Values are as MACULA writes them, NFC, `""` where it leaves a cell empty: an implied
  article's `text` is `""`. NFC changes Greek `after` in 963 rows (`;` U+037E becomes `;`, and
  the ano teleia U+0387 becomes U+00B7), Greek `text` in 32 and `lemma` in 102, and in
  Hebrew `text` 148,765, `lemma` 127,894, `greek` 111,947, `transliteration` 195.
- `lemma` is per token because 307 Greek and 6,355 Hebrew tokens spell it otherwise than their
  lemma id (`Μαριάμ` under `Μαρία`, unpointed `הלך` under `הָלַךְ`).
- `verse_text` joins text and after, with a space between two MACULA words whose after ends
  in neither whitespace nor a maqaf: MACULA Greek writes `,` where the text has `, `, and 831
  Hebrew words end in `""` (`בִּֽישׁוּעָ֫תֶ֥ךָ` then `אָשִׁ֥ירָה`, PSA 13:6). `after` itself is
  never changed.
- Hebrew `contextualdomain` and `extends` are empty in every row at this pin; they are kept,
  at no bytes a token.

## Trees

```rust
let tree = nt.tree()?;                     // None on a slim pack
let hina = nt.word(nt.find(VerseId::parse("JHN 3:16")?, MaculaId { word: 14, .. })?)?;  // ἵνα, token 50589
let clause = hina.node()?;                 // Node(36869)
clause.class() / .role() / .rule()  → Some("cl"), Some("adv"), Some("sub-CL")
clause.clause_type()                → None             Some("nominalized"): 4,354 Greek nodes; Hebrew "nominalized-clause", 2,231
clause.attr("articular")            → None             any lowfat attribute; tree.attrs() lists them
clause.span()          → (50589, 50600)    first and last token, text order
clause.words()         → 12 words in tree order, exact when clause.is_discontinuous()
clause.own_words()     → [ἵνα]             the words right under it
clause.pieces()        → [50589..50601]    MAT 1:2's Ἰσαὰκ δὲ ἐγέννησεν τὸν Ἰακώβ: [12..13, 14..17], δὲ left out
clause.children()      → [Node(36870): cl CLaCL]       .parent() → Node(36865)   .descendants()
clause.contains(other) / clause.sentence() / clause.index()
hina.ancestors()       → 5 nodes, nearest first, to the sentence's top group
clause.anchor()        → [(JHN 3:16, 14), (JHN 3:16, 15), …]   store this, not 36869
tree.node_for(&anchor) → Some(Node(36869))

let gave = nt.word(50588)?;                // ἔδωκεν
gave.args()       → [(Arg::A0, θεὸς), (Arg::A1, υἱὸν)]     gave.subject() → Some(θεὸς)
nt.word(50594)?.referent() → Some(υἱὸν)    αὐτὸν; Hebrew reads participantref
gave.edges()      → [("A0", Some(θεὸς)), ("A1", Some(υἱὸν)), ("subjref", Some(θεὸς))]  None: an id naming no token
gave.lemma_is("δίδωμι") / gave.is("mood", "indicative") / gave.text() / gave.token() / gave.verse() / gave.macula()

let theos = nt.word(50580)?;               // θεὸς
theos.arg_of()     → [(Arg::A0, ἠγάπησεν), (Arg::A0, ἔδωκεν)]   inverse of args(): hover a noun, see what it does
theos.subject_of() → [ἔδωκεν]              inverse of subject(): the verbs whose subject is this word
nt.word(50594)?.mentions() → [υἱὸν, αὐτὸν]   the root of its referent() chain and every word that leads there: follow a participant
theos.incoming()   → [("A0", ἠγάπησεν), ("A0", ἔδωκεν), ("subjref", ἔδωκεν)]   every edge naming it, text order

nt.verse(VerseId::parse("MAT 1:2")?)?.sentences()  → one sentence, MAT 1:2–6
sentence.verses()  → MAT 1:2, MAT 1:3, …, MAT 1:6    sentence.tokens() → 8..90 (fixture)
sentence.words() / .nodes() / .roots() / .bracketed()

tree.node_count() / tree.sentence_count() → 101,170 / 8,010     dense ids, nodes in preorder
tree.node(i) / tree.sentence(i) / tree.node_of(token) / tree.sentence_of(token)
tree.nodes_in(sentence)  → 7..61       a sentence's nodes are a preorder range
tree.sentences_of(verse) → 1..3        and a verse's sentences a range
nt.tokens_of_lemma(id)   → token indices, ascending; a scan of the lemma column
```

- Node and sentence indices are this pack's: a newer MACULA or recipe can number them
  otherwise. Store `anchor()` and find the node with `node_for`. An anchor is
  `(VerseId, MaculaId)` pairs, not bare `MaculaId`s, because a MACULA id is per verse and
  a Greek sentence can cross verses.
- `node_for` returns the smallest node holding every word, which is the node whose words are
  exactly those when one exists. A group whose only content is one child group has the
  child's words; `node_for` gives the child. OT: 10,335 such nodes; NT: none. `None` when an id
  names no word, the words are in different sentences, or one sits right under its sentence.
- A sentence is a run of tokens. Greek: 8,010 sentences; 1,193 span several verses and 1,486
  verses are split across sentences. Hebrew: 23,213, each exactly one verse.
- `words()` is the XML's order, which in 4,404 Greek sentences is not the text's; `pieces()`
  and `span()` are in text order. NT has 9,461 discontinuous nodes (19,013 pieces), OT 1,050.
- A word can sit right under its sentence with no group (1 in the NT, none in the OT):
  `node()` is `None` for it.
- `<c>` (832 Hebrew compound names, `תּוּבַל קַיִן`) is a node too: `is_compound()`, no class,
  `bracketed()` labels it `c`.
- `head()`: Hebrew marks `head="true"` on 0 to 5 of a group's child groups (211,733 marks). It
  follows the single marked child down to a group of one word, and is `None` otherwise:
  13,215 OT nodes resolve. Greek marks no heads. `is_head()` reads the mark.
- Edges are resolved at build time: MACULA's ids become token indices. An id naming no token
  stays an edge with no target (`n00000000000`, a Hebrew morpheme the TSV lacks): NT 1,901,
  OT 3,776. `args`, `subject`, `referent` and the incoming calls leave them out; the `frame`, `subjref`,
  `referent` and `participantref` columns keep the strings as MACULA wrote them.
- The first incoming call (`incoming`, `arg_of`, `subject_of`, `mentions`) on a `Recipe` indexes
  every edge by its target and keeps the index in that handle; the pack stores none. So `Recipe`
  and `Full` are `Clone`, not `Copy`.
- A word can name several subjects or referents. `subject` and `referent` give the first;
  `subject_of` and `mentions` count them all, so a "they" naming two people is in both's mentions.
- MACULA starts a new chain at most names: MRK 5:21 Ἰησοῦ has 7 mentions, to 5:24, and 5:27,
  5:30 and 5:36 each have their own. Following Jesus through MRK 5 joins the mentions of every
  Ἰησοῦς in it (by lemma or entity).
- Every handle (`Tree`, `Sentence`, `Node`, `Word`) is a `Copy` reference and an index.
  Field reads do not allocate; `anchor`, `args`, `arg_of`, `subject_of`, `mentions` and a discontinuous node's `pieces` do.

- `VerseId` is PSRC0001's `u32`: `canonical_rank(book) << 16 | chapter << 8 | verse`, with
  `TryFrom<canon::Verse>`, `From<VerseId> for canon::Verse`, `from_u32` and `get`. Only a
  book in mise's table, chapter 1–255 and verse 1–255 make one: MACULA has no chapter or
  verse 0 (a Psalm title is verse 1 in `org`). recipe never maps
  versification at read time; callers map to `org` with canon first.
- Lemma 0 is the NULL an aligner links to. Lemma ids are given in order of first occurrence
  by Strong's number, exactly as the lab's PSRC0001 builder gives them, and token order is
  the same, so an aligner trained on PSRC0001 reads the NT pack unchanged.
- `macula` is the token's MACULA `xml:id` within its verse: the word number, and in
  Hebrew the morpheme (1–5) and whether it is an implied article, the `ה`-suffixed token a
  prefixed preposition carries (`o010010050031ה`, 6,435 in the OT). It stays the same
  across recipe and MACULA versions where `index` does not, so key links on it; `find`
  turns it back into a token. Stored, not derived: Hebrew word numbers skip (1,251 places)
  and an implied article repeats its preposition's number. Greek has no morphemes (0).
- `group` is the lowest lemma id counted as the same word. Greek: every id whose lemma
  string is the same, since Strong's numbers some inflected forms apart (εἰμί has 17 ids:
  ἦν 2258, ὤν 5607, ἐστί 2076…). Hebrew: the id itself, since one pointed lemma can cover
  homonyms with their own numbers (אֵת, object marker and "with"). Key per-word counts on it.
- Lemma and gloss strings are NFC. MACULA spells 51 Greek lemmas with Greek Extended
  accents (U+1F7x), so λέγω and δέ came in two byte forms, and 3,737 Hebrew lemmas with
  their points in non-canonical order.
- `content`: nouns, verbs, adjectives, adverbs and numbers, without negation, affirmation
  or demonstratives. OT: `pos` noun, verb, adjective or adverb (MACULA Hebrew's `class` calls
  לֹא an adverb). NT: `class` noun, verb, adj, adv or num, less Louw–Nida domain 69 (οὐ, μή).
- `name` is MACULA's `type = proper`; `entity` is the TIPNR entity that verse and Strong's
  number resolve to, when exactly one does. `gentilic` is a people or place named by an
  adjective or common noun (Israelite, Nazarene): OT `type = gentilic`, NT Louw–Nida domain
  93 when not proper. A names check reads `name || gentilic`.
- Entity ids are TIPNR record order and are the same in both packs, so Noah in Genesis and
  Noah in Luke are one id.
- Lemma lookups fold the lemma table's spellings with `mise::lemma::fold_lemma` (re-exported
  with `Fold`), once per fold level a handle uses, and keep the index in that handle; the pack
  stores none and keeps MACULA's spelling. `lemma_id` is `None` when the spelling names no id
  or several. At `Key` no two MACULA spellings meet in either pack: Key keeps case, so a name
  and a word stay apart (`Γάζα` Gaza and `γάζα` treasury, `Στέφανος` and `στέφανος`); they
  meet at `Loose` (`examples/lemma_keys.rs`). A token's own `full.lemma(i)` spelling is not indexed.
- `OpenError`: `Magic`, `Schema { found, supported }`, `Length { stated, actual }`,
  `Section { section, problem }`.

## Layout (schema 3)

All integers little-endian. Every section starts at a multiple of 4; the bytes between
sections are zero; the sections tile the file in this order. A full pack's header word at
48 is 12: its section table has 28 rows, its body starts at 288, and the token columns, the
tree, the node columns and the edges follow the slim sixteen.

```text
0      header           64 B
64     section table    16 × (offset u32, length u32)
192    strings          UTF-8, every string in the pack, interned
       licences         Str × licences
       tables           u32 × (3 + dims + 1): where each code table starts in `codes`
       codes            Str × …: classes, roles, dimension names, then each dimension's values
       lemmas           (strong Str, gloss Str, lemma Str, count u32, group u16, pad u16) × lemmas
       morphs           (tag Str, u8 code × dims, zero pad to 4) × morphs
       verses           u32 verse id × verses, ascending
       starts           u32 × (verses + 1): first token of each verse, then the token count
       lemma column     u16 × tokens
       morph column     u16 × tokens
       class/role       u8 × tokens: class code in bits 0–3, role code in bits 4–7
       flags            u8 × tokens: bit 0 content, bit 1 name, bit 2 gentilic; the rest zero
       MACULA column    u16 × tokens: word << 4 | morpheme << 1 | implied
       names            (token u32, entity u16, pad u16) × names, ascending by token
       entities         (uStrong Str, name Str, first dStrong u32, dStrong count u32) × entities
       dstrongs         Str × …
full:  fields           (name Str, group u32, offset in tuple u32, first value u32, values u32,
                         width u32, strings offset u32) × columns
       groups           (columns, tuples, stride, tuples offset, id width, sparse, present,
                         ids offset, bitmap offset, rank offset: u32 each) × groups
       tuples           per group of two or more columns, 4-aligned: tuples × stride bytes,
                         each member a value index at its column's width
       cells            per group, 4-aligned: dense, an id × tokens; sparse, a bitmap
                         (u64 × ⌈tokens/64⌉), ranks (u32 × (⌈tokens/512⌉ + 1)), an id × present
       values           u32 × …: each column's value ends, relative to its strings offset
       tree             nodes u32, sentences u32, (width u32, offset u32) × 11, then the
                         columns, each 4-aligned, each value at its width:
                           sentence token, sentence node   × (sentences + 1)
                           parent (n − parent, 0 a top group), end (subtree end − n),
                           first token, last − first, leaf start, leaf count, flags
                           (bit 0 compound, bit 1 discontinuous)    × nodes, preorder
                           node of (node + 1, 0 right under the sentence)   × tokens
                           leaves: tokens in tree order                     × tokens
       node fields      as fields, for the lowfat attributes of a node
       node groups      as groups
       node tuples      as tuples
       node cells       as cells, an id × nodes
       node values      as values
       edges            edges u32, kinds u32, (width u32, offset u32) × 3 for from, kind and
                         to + 1 (0: names no token); kind Str × kinds, ascending; the three
                         columns, 4-aligned; edges sorted by from
```

Reading `english` for token 32216 (LUK 3:36 Νῶε):

```text
field english  → group 2 (english+gloss), offset 0, width 2
group 2        → dense, 2 B ids: cells[ids + 2 × 32216] = tuple 991
tuples         → tuple 991 at stride 4: english value 520, gloss value 12,520 ("of Noah")
values         → strings[offset + end[519] .. offset + end[520]] = "Noah"
```

- A group is one or more columns stored once per distinct tuple of their values. A one-column
  group has no tuple table; its ids are value indices. Tuple 0 is the all-empty tuple, and
  value 0 of every column is `""`.
- Widths are 0–4 bytes, the fewest that hold the count. A width-0 id or member is always 0.
- A group with no tokens all-empty is dense. When the all-empty tuple covers at least 2 tokens
  in 5 (but not all), the group is sparse: a token whose bitmap bit is clear is tuple 0, and
  one whose bit is set has the id at its rank, the block's rank plus the set bits before it
  in at most 8 words. Either way a read is O(1).
- A column's values are contiguous in the strings section, sorted, with only their ends
  stored: 4 bytes a value instead of a `Str`'s 8, at the price of no interning across
  columns.
- The slim sections hold what they hold in the slim pack, and the strings section is the
  slim one with the full values appended, so every slim read is the same.

A `Str` is `(offset u32, length u32)` into `strings`.

### Header

| offset | size | field |
|---:|---:|---|
| 0 | 8 | magic `RECIPE\0\0` |
| 8 | 2 | schema (u16) = 3 |
| 10 | 1 | testament: 0 Old, 1 New |
| 11 | 1 | morph dimensions |
| 12 | 4 | versification, NUL-padded ASCII: `org` |
| 16 | 4 | tokens |
| 20 | 4 | verses |
| 24 | 4 | lemmas, NULL included |
| 28 | 4 | morphs |
| 32 | 4 | entities |
| 36 | 4 | names |
| 40 | 4 | licences |
| 44 | 4 | file bytes |
| 48 | 4 | full sections: 0, or 12 in a full pack |
| 52 | 12 | reserved, zero |

### Codes

Each table is sorted, so `""` (no value) is code 0 wherever a column can be empty.

| table | NT (MACULA Greek) | OT (MACULA Hebrew) |
|---|---|---|
| class (≤ 16) | 11 values | 14 values |
| role (≤ 16) | 10, `""` included | `""` only (no role column) |
| dimensions | person number gender case tense voice mood degree | lang stem pos person gender number state type |

A morph id is a distinct (tag, dimension values) pair in order of first occurrence; the TSV
columns are the truth and the tag is kept beside them.

### Opening

`Recipe::open` refuses a pack whose magic or schema differ (naming both schemas), whose
length is not the header's, whose reserved bytes, flag bits or morph padding are not zero,
whose sections do not tile the file, that has no NULL lemma, a lemma whose group is not a
lower or equal id heading its own group, or a lemma pad that is not zero, a MACULA id with no word (or a Greek one with a morpheme, a Hebrew one without), whose class, role or dimension
value table is not strictly ascending, whose verse ids are not ascending or name no verse,
or whose counts, strings (bounds and UTF-8), codes, lemma and morph ids, starts or names are
inconsistent. In a full pack it also refuses a column named twice or out of place in its
group, a group whose members do not fill its tuple, a width its count does not fit, a group
or column out of order in its section, values that are not `""` then strictly ascending, a
tuple member past its column's values or a tuple 0 that is not all-empty, an id past its
group's tuples (or 0 in a sparse group), a bitmap bit past the last token, and ranks the
bitmap does not give. It refuses a tree whose columns do not tile it, whose sentences do not
tile the tokens and nodes, a subtree past its sentence, a parent that is not the enclosing
node, leaves that are not each sentence's tokens once, a token whose node is outside its
sentence, a leaf range that does not nest like the subtree or holds a word of another node,
a span, word count or discontinuous flag its leaves do not give, a reserved flag, and edges
out of order, past the tokens or naming a kind that is not there. Every offset sum and length product is
checked, so a crafted pack is an `OpenError`, never a panic or an out-of-bounds read. A
reader from before full packs refuses one: its reserved bytes are not zero.

## Numbers

`recipe-gen packs target/recipe-src target/recipe` (release, 5.4 s with the read-back):

| pack | bytes | gzip -9 | tokens | verses | lemmas | morphs | entities | name tokens | with an entity | gentilic tokens |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| nt.recipe | 1,738,988 | 631,831 | 137,741 | 7,939 | 5,441 | 1,372 | 4,248 | 4,626 | 4,584 | 304 |
| ot.recipe | 4,904,536 | 1,627,852 | 475,911 | 23,213 | 9,371 | 892 | 4,248 | 33,966 | 26,581 | 1,785 |

The token columns are 8 bytes a token, 75–80 % of each slim pack. Of the OT's 7,378 name
tokens without an entity, 6,825 are the divine name (H3068, H3069), which TIPNR does not list.

Full packs, with the groups of column grouping (the alternatives tried are in the choices
note); before is the one-column-a-group dense layout with 8-byte value records:

| full pack | bytes | gzip -9 | zstd -19 | brotli 11 | cells | tuples | values | strings added |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nt.full.recipe, before | 7,435,930 | 2,938,938 | 2,578,885 | 2,392,548 | 3,305,810 | | 999,760 | 1,391,034 |
| nt.full.recipe | 5,458,328 | 2,141,007 | 1,811,993 | 1,701,027 | 1,132,180 | 259,860 | 459,276 | 1,867,317 |
| ot.full.recipe, before | 28,286,450 | 9,877,767 | 8,536,259 | 8,079,819 | 15,229,178 | | 2,830,552 | 5,321,729 |
| ot.full.recipe | 18,488,396 | 6,825,371 | 5,946,774 | 5,648,851 | 4,800,494 | 1,942,784 | 1,336,576 | 5,503,101 |

Both full packs: 23.9 MB raw, 8.97 MB gzipped, 7.35 MB brotli. "Before" had `mandarin`
(NT 10,151 values, OT 19,675); the groups are:

| | NT | OT |
|---|---|---|
| | `text+normalized` 19,362 tuples, 2 B | `text+transliteration+after` 92,348, 3 B |
| | `after` 7, 1 B | `english+gloss` 70,465, 3 B |
| | `english+gloss` 27,877, 2 B | `lemma+sensenumber+lexdomain+coredomain+sdbh+greekstrong+greek` 85,141, 3 B |
| | `lemma+type+domain+ln` 10,129, 2 B | `contextualdomain`, `extends`: 1, 0 B |
| sparse | `frame` 25,362 tokens, `subjref` 16,625, `referent` 14,542 | `frame` 69,205, `subjref` 42,847, `participantref` 51,759 |

`recipe/examples/full_reads.rs` times reads (release, M-series laptop, best of three):

| | open | `get`, every cell | `verse_text`, every verse |
|---|---:|---:|---:|
| NT before | 11.2 ms | 39.1 ms (21.8 ns a cell) | 14.3 ms |
| NT | 5.3 ms | 63.2 ms (38.3 ns) | 18.8 ms |
| OT before | 37.0 ms | 170.3 ms (19.9 ns) | 44.8 ms |
| OT | 16.6 ms | 302.8 ms (37.4 ns) | 62.1 ms |

With trees (the sizes above are without):

| full pack | bytes | gzip -9 | zstd -19 | brotli 11 | tree | node cells | node tuples + values | edges |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| nt.full.recipe | 8,431,173 | 3,539,142 | 2,794,019 | 2,390,434 | 1,987,499 | 228,996 | 70,593 | 575,813 |
| ot.full.recipe | 27,473,384 | 11,121,273 | 8,901,628 | 7,810,019 | 6,745,133 | 681,866 | 19,980 | 1,524,484 |

Both: 35.9 MB raw, 14.66 MB gzipped, 10.2 MB brotli. A node is 11 bytes (parent, end, last,
leaf count and flags fit 1 byte; first and leaf start 3), a token 6 more (node of, leaf).
Node attributes are grouped like token columns: NT `class+role+rule+type+articular+
clauseType+junction+predication` 2,335 tuples, and `Rule+nodeId` sparse on its 6,606 nodes;
OT all six in one group, 2,184 tuples.

`recipe/examples/tree_reads.rs` (release, on a loaded machine, load average near 47, so
read these as upper bounds):

| | NT | OT |
|---|---:|---:|
| open, all checks | 15 ms | 51 ms |
| class, role, rule, clause type, parent, span, flag | 135 ns a node | 129 ns |
| `words()` | 3.5 ns a word | 3.6 ns |
| `node_of` | 2.2 ns a token | 2.3 ns |
| `ancestors()` to the top | 21 ns a token | 16 ns |
| `sentences_of` | 160 ns a verse | 210 ns |
| `node_for(anchor)` | 2.5 µs a node | 2.4 µs |
| `tokens_of_lemma` | 22 µs a lemma | 74 µs |

`tokens_of_lemma` scans 2 bytes a token, well under a millisecond, so there is no postings
section.

In the NT, 103 lemma ids fall into 58 groups of two or more: εἰμί's 16 ids, ἐγώ's 10, σύ's 8,
λέγω with εἶπον and ἐρῶ. Grouping by string also joins two true homonyms, ῥέω "speak" and
"flow" (one verse), and Ἀμώς, which is both Amon and Amos. For names, the entity still tells
such people apart.

## Building

```sh
recipe/gen/fetch.sh                                  # downloads data/sources.toml's inputs, checks sha256
cargo run --release -p recipe-gen -- packs target/recipe-src target/recipe
cargo run -p recipe-gen                              # rebuilds fixtures/{nt,ot}{,.full}.recipe
cargo run --release -p recipe --example greek_clauses -- target/recipe/nt.full.recipe
cargo run --release -p recipe --example lemma_keys -- target/recipe/nt.recipe target/recipe/ot.recipe
```

Every build reads each full pack back: every cell against the TSV's NFC (NT 1,652,892 cells,
OT 8,090,487), every token, lemma, morph, entity and verse against the slim pack's, and every
sentence's bracketed tree against one built from the XML (NT 8,010, OT 23,213), with the edge
count. The XML's every `<w>` must name a TSV row and every row must be one `<w>`.

`examples/greek_clauses.rs` is two queries over the handles:

```text
ἵνα clauses by the mood and tense of their verbs
    466  aorist subjunctive   MAT 1:22, MAT 2:15, MAT 4:3, MAT 4:14
     21  no subjunctive       LUK 14:10, LUK 20:10, JHN 7:3, JHN 18:32
      2  no verb              2CO 8:13, GAL 2:9
    174  other subjunctive    MAT 7:12, MAT 9:6, MRK 2:10, MRK 3:9
participle clauses before their clause's main verb
  1124 participle clauses before the main verb of 1068 clauses: MAT 1:20, MAT 1:24, …
  MAT 1:24  ἐγερθεὶς ἀπὸ τοῦ ὕπνου … ἐποίησεν
```

Tests never fetch. They read `fixtures/`: MACULA excerpts (MAT 1:1–6, LUK 3:36, JHN 3:16; GEN 5:28–32,
GEN 32:1, NUM 26:33, 1CH 1:4, PSA 13:6), the same verses' lowfat trees
(`lowfat-greek.xml`, `lowfat-hebrew.xml`, pruned from the pinned files), and `tipnr.txt`, synthetic records in TIPNR's format written
for the tests, never STEPBible text. A test fails when the committed fixture packs, slim and
full, differ from a fresh build.

How recipe-gen builds a pack:

- Rows whose `ref` is no verse are skipped; a field past a short row's end is `""`.
- Lemma ids, glosses and token order follow PSRC0001: verses keep their row order within and
  are sorted by id (MACULA is already in order), then lemma ids go by first occurrence in
  that token order. The gloss is the most common `english`, ties to the lexicographically
  smallest.
- Names: a token is matched by (verse, Strong's number without its letter, ordinal in the
  verse) against TIPNR's references mapped from English versification to `org` through
  canon. The letter goes because MACULA and STEPBible split homographs differently (MACULA's
  Laban is `3837`, TIPNR's `H3837a`). A reference with a letter (`Gen.5.32b`) names one
  occurrence; without, any. A letter survives only a verse that maps one-to-one; across a
  merged or split verse the reference names any occurrence. A token's candidates are the
  lettered claims for its occurrence and every unlettered claim for its verse and number;
  more than one entity among them means none (OT: 7 tokens).

## Data releases

The packs ship as a GitHub release of their own, tagged `original-recipe-v<N>`, apart from
kitchen's `v*` code releases. Each pack ships gzipped (`nt.recipe.gz`); recipe reads no gzip,
so the consumer unzips once. `data/published.toml` is the release this reader opens: its tag,
the pack schema, and each file's name, size and sha256, and its gzip's.

```rust
let release = recipe::published();     // data/published.toml, compiled in
release.tag     → "original-recipe-v1"          release.schema → 3, this reader's
let file = release.file("ot.full.recipe")?;
file.url()      → "https://github.com/WycliffeAssociates/scripture-kitchen/releases/download/original-recipe-v1/ot.full.recipe.gz"
file.check_download(&gz)  → Ok(()) | Err(CheckError::Size { .. } | CheckError::Sha256 { .. })
file.check(&unzipped)     → the same, against the pack
release.file("NOTICE")?.url() → …/NOTICE           not zipped: check_download is check
recipe::sha256(b"abc")    → "ba7816bf…f20015ad"    std only, no dependency
```

| file | bytes | sha256 | `.gz` bytes | `.gz` sha256 |
|---|---:|---|---:|---|
| `nt.recipe` | 1,738,988 | `6ebfff7d…ca886` | 642,047 | `0c9964f3…5f053` |
| `ot.recipe` | 4,904,536 | `b88c4b74…ab137` | 1,643,607 | `1a3650c9…96b85` |
| `nt.full.recipe` | 8,431,173 | `26478245…5fd57` | 3,616,388 | `d35fa8c5…bb2a8` |
| `ot.full.recipe` | 27,473,384 | `51de62e3…c3f3a` | 11,307,161 | `47379744…b723e` |
| `NOTICE` | 1,440 | `0d299ea3…bffae` | | |

The release carries the `.gz` packs, `NOTICE` and `SHA256SUMS` of those. `recipe-gen gz` makes
the same gzip on every machine (miniz_oxide level 9, no name, mtime 0). Pushing the tag runs
`.github/workflows/original-recipe.yml`: fetch, build, zip, refuse any pack or gzip whose size
or sha256 is not the manifest's (printing both), then
`gh release create` with notes naming the MACULA and TIPNR commits and the schema. A manual run
builds and checks without releasing. A build is the same bytes every time: no hash-map order,
timestamp or path reaches a pack, and lowfat files are read in manifest order. To cut a new
release: build, `cargo run --release -p recipe-gen -- gz target/recipe`, put the new sizes and
sha256s and a new tag in `published.toml`, copy `NOTICE` beside the packs, check with
`cargo run --release -p recipe --example check_published -- target/recipe`, commit,
and push the tag. A pack of another schema is refused on open, naming both schemas.

## Sources and licences

Pinned in `data/sources.toml` (repo, commit, path, sha256). The lowfat trees are one file a
Greek book (27, 115 MB) and one a Hebrew chapter (929, 417 MB), at the TSVs' commits, each
file's sha256 in `data/lowfat-greek.sha256` and `data/lowfat-hebrew.sha256`. Each pack
carries its sources' licence lines in its `licences` section; a full pack adds the trees'.

- MACULA Greek (SBLGNT) and MACULA Hebrew (WLC): © Biblica, Inc., CC BY 4.0. "Contains data
  from MACULA Greek and MACULA Hebrew, © Biblica, Inc., CC BY 4.0." The Hebrew trees credit
  the Westminster Hebrew Syntax (Groves Center) and OpenScriptures, both CC BY 4.0.
- TIPNR, Translators Individualised Proper Names with all References: Tyndale House,
  Cambridge, STEPBible.org, CC BY 4.0. The packs carry entity ids, uStrong, dStrongs and
  the English unified name only, never TIPNR's text, and the licence line says so. TIPNR
  itself is never committed or shipped.

See `NOTICE`.

## The name

"recipe" is the original recipe every translation is cooked from. Not "source" (every
crate has sources) and not "macula" (one of its inputs, not the thing). Will's call.

## Next

Follow-ups (galley door, npm packages, wasm, disputed flag) are in
`planning/items/2026-12-08-recipe-next-slices.mdx`.
