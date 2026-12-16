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
cargo run -p sword --example books -- <root> LXX <out-dir>   # every book as .usfm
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

| OSIS | USFM |
|---|---|
| `<w lemma="strong:G0746 lemma.TR:αρχη" morph="packard:N1-DSF">` | `\w …\|lemma="αρχη" strong="G746" x-morph="N1-DSF"\w*` |
| two Strong's numbers on a word | `strong="H853,H1254"` |
| `<milestone type="x-p" marker="(46.a)"/>` in a joined verse | `\v 46a` |
| `<seg type="x-variant" subType="x-2">` | the book's second text (`Book::text` 2); a verse with no variants is in both |
| a title in or before verse 1 | `\d`; an acrostic letter `\qa` |
| `<div type="colophon">` | `\cls` |
| words in a book's heading, or before chapter 1 | `\ip` |

`strong:`, `packard:`, `robinson:` and other prefixes are dropped: they name a
scheme once per module, and the caller knows the module.

Dropped: notes, transliterations (`xlit`), and titles that are neither
`canonical` nor tagged word by word ("CHAPTER 1."). Kept as plain text, their
markup lost: added words (`transChange`), words of Jesus (`q`), divine names.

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
