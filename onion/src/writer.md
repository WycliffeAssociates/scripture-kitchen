# Writer

USFM from words, their attributes and markers by name. The writer knows no source format: a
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

## Markers by name

```text
book.paragraph_as("q1")?;
book.verse("3");
book.open("wj")?;
book.word("Suffer", &[("strong", "G863")])?;
book.note("f", "+", "fr")?;
book.text("3:15 ");
book.part("ft")?;
book.text("Or, ");
book.open("nd")?;
book.text("Lord");
book.end_note();
book.text(" it");
book.close();

→   \q1
    \v 3 \wj \+w Suffer|strong="G863"\+w*\f + \fr 3:15 \ft Or, \+nd Lord\+nd*\f* it\wj*
```

| Call | Takes | From the marker table |
|---|---|---|
| `paragraph_as` | `q1`, `d`, `s1`, `ip` | paragraph markers, at a point in the book they are allowed |
| `open` … `close` | `add`, `wj`, `nd` | character markers the open paragraph or note allows |
| `open_word` … `close` | attributes | a `\w` with markers inside it: `\w the \+nd Lord\+nd*\|strong="H3068"\w*` |
| `note` … `part` … `end_note` | `f`, its caller, `fr` | note markers, and the markers that start a part of one |

A marker the table doesn't allow there is a `Refused` error, and nothing is
written. Deprecated markers are refused, and so are the character markers with
a number for content (`\va`, `\ca`) or a required attribute.

Text in a note is always in a part, so `note` takes the first one. A new
paragraph, verse or chapter closes every open marker, because USFM allows none
of them to cross one; open them again after it.

### `\+`

A character marker inside another, or inside a note's part, is written `\+nd`.
USFM 3.1 allows `\nd` there too and calls `\+` deprecated. Readers of USFM 3.0
take a plain `\nd` as the end of the marker around it; every version reads
`\+nd`, and onion reads both alike.

### Spaces and empty markers

A marker is written when its first text is. A space that text starts with goes
before the marker (`open("add") text(" b")` → ` \add b`), since one after it
would be surplus, and a marker that gets no text is not written.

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

A verse designator is written as given; `\v 1-` is lint's to report, and so is a
book that writes both `\q` and `\q1`. An empty
name gets no line, and a paragraph given no text is written empty.
