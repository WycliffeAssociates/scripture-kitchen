# Writer

USFM from words and their attributes. The writer knows no source format: a
caller reading MACULA, OSIS or anything else hands over plain strings, and the
writer escapes them.

```text
let mut book = UsfmWriter::new(BookKey::new(*b"GEN"), &Names {
    h: "Genesis", toc1: "Genesis", toc2: "Genesis", toc3: "Gen", mt1: "Genesis",
});
book.chapter(1);
book.paragraph();
book.verse("1");
book.word("בְּ", &[("lemma", "בְּ"), ("strong", "H9003"), ("srcloc", "o010010010011")])?;
book.text(" ");
book.word("רֵאשִׁית", &[])?;
book.verse("2a");
book.text("a|b");
book.finish()

→   \id GEN
    \usfm 3.1
    \h Genesis
    \toc1 Genesis
    \toc2 Genesis
    \toc3 Gen
    \mt1 Genesis
    \c 1
    \p
    \v 1 \w בְּ|lemma="בְּ" strong="H9003" srcloc="o010010010011"\w* \w רֵאשִׁית\w*
    \v 2a a\|b
```

## Attribute names

`lemma`, `strong` and `srcloc` (the marker table's list for `\w`) and any `x-`
name. Anything else is an `UnknownAttribute` error, and the word is not
written. Attributes keep the order given.

## Escapes

| In | Written |
|---|---|
| text and words | `\` → `\\`, `\|` → `\\|`, `~` → `\~`, the second `/` of `//` → `\/`, a line break → a space |
| attribute values | `\` → `\\`, `\|` → `\\|`, `"` → `\u0022`, a line break → `\u000A` or `\u000D` |

USFM 3.1 also allows `\"` in a value, but onion's lexer reads it as a marker.
`\u0022` is the explicit-Unicode escape (tcdocs proposal U25004), which onion
reads as content.

Onion's readers hand spans back as written, so `unescape` is the way back to
the string the caller gave.

## What it does not check

A verse designator is written as given; `\v 1-` is lint's to report. An empty
name gets no line.
