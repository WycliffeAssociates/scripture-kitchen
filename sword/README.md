# sword

Reads an installed [CrossWire SWORD](https://www.crosswire.org/sword) Bible
module as USFM.

```rust
use sword::{Module, Side};

// root holds mods.d/lxx.conf and modules/texts/ztext/lxx/
let module = Module::open(root, "LXX")?;
let ot = module.testament(Side::Ot)?;

ot.verse(GEN, 1, 1)
// \v 1 \w ἐν|strong="G1722" x-morph="P"\w* \w ἀρχῇ|strong="G746" x-morph="N1-DSF"\w* …

for book in ot.books("Septuagint (Rahlfs)", |code, text| label(code, text)) {
    // book.code, book.text (1, or 2 for a book's second text), book.usfm
}

module.conf.get("DistributionLicense") // a module's own terms; check them
```

```sh
cargo run -p sword --example books -- <root> LXX <out-dir>   # every book as .usfm, then onion's diagnostics on them
```

Native only: no wasm build, and `publish = false` keeps it off the registry.

## Which verse a slot is

A zText index has one slot per verse and no addresses. SWORD numbers them with
verse-count tables compiled into its library. That library is GPL-2, so none of
its tables or source are here.

`testament` doesn't need them. A module built by `osis2mod` keeps each book's
and chapter's opening tag in that heading's own slot, so chapter and verse are
counted from there. Text that follows no chapter heading is an error, never a
guess.

`testament_by(side, scheme, books)` is for a module without those tags: it
numbers the slots by a canon scheme, and refuses one that counts a different
number of slots. That check is necessary but not sufficient. Measured against
the headings of CrossWire's own modules:

| module | canon scheme |
|---|---|
| KJV, OT | `eng` and `ulb`, slot for slot |
| KJV, NT | none. `eng` has two slots more (3JN 1:15, REV 12:18); `ulb`, `org` and `lxx` have the right total but misnumber from ACT 19:41 |
| LXX, OT | none. `lxx` differs from GEN 3 on, and has no NEH |

`canon::SchemeBuilder` defines a scheme when none fits.

## What becomes what

Written through onion's `UsfmWriter`, so a marker USFM doesn't allow where it
stands can't be written.

| OSIS | USFM |
|---|---|
| `<w lemma="strong:G0746 lemma.TR:αρχη" morph="packard:N1-DSF">` | `\w …\|lemma="αρχη" strong="G746" x-morph="N1-DSF"\w*` |
| two Strong's numbers on a word | `strong="H853,H1254"` |
| `<transChange type="added">`, `"amplified"` | `\add` |
| `<divineName>` | `\nd`; in a word, `\w the \+nd Lord\+nd*\|strong="H3068"\w*` |
| `<foreign>` | `\tl` |
| `<inscription>` | `\sc` |
| `<q who="Jesus">`, or the pair `<q who="Jesus" sID="1"/>` … `<q eID="1"/>` | `\wj`, closed and opened again at each verse and paragraph |
| `marker="“"` on any `q` tag | the mark, where the tag stands; `marker=""` prints nothing |
| `<note>` | `\f + \ft …\f*`; its `n` is the caller when it is three bytes or less |
| `<note type="crossReference">` | `\x + \xt …\x*` |
| in a note: `<catchWord>`, `<rdg>`, `<reference type="annotateRef">` | `\fq`, `\fqa`, `\fr` (in `\x`: `\xq`, `\xt`, `\xo`) |
| `<milestone type="x-p" marker="¶"/>` | `\p`, before the verse it opens |
| `<milestone type="x-p" marker="(46.a)"/>` in a joined verse | `\v 46a` |
| `<seg type="x-variant" subType="x-2">` | the book's second text (`Book::text` 2); a verse with no variants is in both |
| `<title type="main">` in a book's heading, or the first title there with no type | `\mt1`, instead of canon's name for the book |
| `<title type="chapter">`, or a title with no type above verse 1 that ends in the chapter's number ("Mark Chapter 10") | `\cl` |
| any other title with no type | `\s1` where it stands, and a `\p` after it; `\is1` in a book's introduction |
| a title that is the text's own (below) | `\d`; an acrostic letter `\qa` |
| `<div type="colophon">` | `\cls` |
| words in a book's heading, or before chapter 1 | `\ip` |

A title is the text's own when it is marked `canonical="true"`, as psalm titles
are, or its words are tagged with `<w>`. That comes before every title type but
`main`: the LXX module gives `type="chapter"` to Greek text, such as the
superscriptions of the Odes and the Psalms of Solomon, and it is `\d`. All other titles are the
printer's (OSIS's default for `canonical` on a title is false). A book or
chapter with no text but the printer's titles is not written, and `verse`
leaves headings out.

`strong:`, `packard:`, `robinson:` and other prefixes are dropped: they name a
scheme once per module, and the caller knows the module.

Dropped:

- the printer's titles of any other type (`sub`, `parallel`, `scope`,
  `runningHead`, `x-…`), or inside a note
- the language of a `<foreign>` (`xml:lang`)
- a `<w/>` with no text, which the KJV uses for Greek words it leaves
  untranslated
- transliterations (`xlit`) and word positions (`src`)
- alternate verse numbers (`<milestone type="x-alt-v11n">`, the LXX's Sirach 1)

Kept as plain text, their markup lost: `<hi>`, `<abbr>`, other kinds
of `transChange`, quotations by anyone else, and every element not named here.
Poetry lines (`<l>`, `<lg>`) run together.

Measured on CrossWire's own modules:

| module | books | onion's diagnostics |
|---|---|---|
| KJV 3.1 | 66 | none |
| LXX 3.2 | 60 | 166, all gaps in the module's own numbering: 141 `verse-gap`, 24 `missing-verse-one`, 1 `chapter-gap` |

The KJV has 66 `\mt1`, 1,184 `\cl`, 22 `\tl` (Psalm 119's letters) and 14
`\sc`, and no heading for `\s1`. The LXX has no book titles, `<foreign>` or
`<inscription>`, and its 33 titles are all tagged text, so its `\mt1` is canon's
name and the other four don't occur.

With `Versification=LXX`, `Esth` and `Dan` are the Greek books, ESG and DAG.

## Slots over 64 KB

The index stores a slot's size in 16 bits. In the LXX module (3.2), 3 Kingdoms
12:24 is 83,396 bytes and its size wrapped to 17,860, so a reader that trusts
it stops inside 12:24d. The text is in the block; the next slot's offset gives
the true size, and it is read whole (`12:24a` to `12:24z`).

## Not read

Drivers other than `zText`, markup other than OSIS, encodings other than
UTF-8, compression other than ZIP, and locked modules (`CipherKey`). Each is
refused by name.
