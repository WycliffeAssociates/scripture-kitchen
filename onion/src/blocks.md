# Blocks: one span as typed, render-ready blocks

```rust
blocks(source, tokens, cst, span: Range<u32>, para: Option<Range<u32>>, show: &Show) -> Blocks
Blocks { blocks: Vec<Block>, groups: Vec<Group> }
```

A whole book is `0..source.len()`; a passage is resolve's `opening..span.end`
with its `para`. The cases, as data, are `testData/blocks/cases.json`, written
one line per block:

```text
p: ⟨1:1⟩a               Para p, a verse number then text
p+: ⟨1:2⟩b              the same paragraph, opened before the span (continued)
# s1: Title             Heading s1
[wj Come.]              Char wj
(f + [ft Or b.])        Note: footnote, auto caller; x is a cross reference, fe an endnote
{and strong=G1 @0}      Word, its attributes, its alignment group
```

## By example

```text
\c 1\n\p\n\v 1 a\n\v 2 b             whole    → chapter 1, p: ⟨1:1⟩a ⟨1:2⟩b
\c 1\n\p\n\v 1 a\n\v 2 b             1:2      → p+: ⟨1:2⟩b                    starts mid-paragraph
\q1 \v 1 one\n\q2 two \v 2 x         1:2      → q2+: ⟨1:2⟩x                   the poetry line open there
\q2\n\c 1\n\v 2 x   para \q2         from \v 2 → q2+: ⟨1:2⟩x                  para styles text in no paragraph
\q2\n\c 1\n\v 2 x                    from \v 2 → m: ⟨1:2⟩x
\s1 The Creation\n\p\n\v 1 a         1:1      → # s1: The Creation, p: ⟨1:1⟩a  the tile takes its heading
\v 1 a\f + \ft Or b.\f* c            1:1      → p: ⟨1:1⟩a(f + [ft Or b.]) c
\v 1 a\fe † \ft end.\fe*             1:1      → p: ⟨1:1⟩a(fe † [ft end.])      a given caller; - is hidden
\v 1 \w gracious|grace\w*            1:1      → {gracious lemma=grace}
\w In|x-strong="H7225" x-morph="He,R"\w*      → {In strong=H7225 morph=He,R}  x- or not, one field
\zaln-s |x-strong="G5207"\*\zaln-s |x-strong="G1510"\*\w you\w* \w are\w*\zaln-e\*\zaln-e\*
                                              → {you @0} {are @0}, g0 = [G5207, G1510] → words 0 1
\v 1 Before \fig A|src="a.png"\fig* after.    → p: ⟨1:1⟩Before, fig, p+: after.
\tr \th1 Tribe \thr2 Count\n\tr \tc1-2 Total  → table 2: [*Tribe|*>Count] [~2Total]
\esb\n\p A note.\n\esbe                       → sidebar { p: A note. }
\cl Psalm\n\c 1 … \c 2\n\cl Second Psalm      → chapter 1 "Psalm 1", chapter 2 "Second Psalm"
\d A psalm.\n\q1 \v 1 a // b\n\b              → d: A psalm., q1: ⟨3:1⟩a//b, b:
\imt1 Genesis\n\is Intro\n\ip Text.           → # imt1: Genesis, # is: Intro, ip: Text.
```

`Show { verses, headings, notes, xrefs, words }` hides those parts; all are
shown by default. With `words` off a word is its surface as text, and there are
no groups.

```text
hide verses      → p: In the beginning. The earth.
hide notes       → p: ⟨1:1⟩a c(x - [xo 1:1] [xt Jn 1:1]).    cross references stay
hide words       → p: ⟨4:6⟩and you are, then
```

A group is one outermost `\zaln-s`: its `source` holds one attribute list per
`\zaln-s` level (nested ones are more source words), its `words` the order of
each `Word` inside among all the span's words. A line end before closing
punctuation is no space, so `\w are\w*\n\zaln-e\*,` reads `are,`.

## Blocks and USJ

USJ (`usj.rs`) is the standard interchange tree: it mirrors USFM's markers one
to one and covers a whole document, so whoever renders it still needs USFM
knowledge (`\wj`, `\add`, `\zaln`, callers, what a heading is).

Blocks are a view of one span for a renderer that has none: verse numbers are
data, notes are typed with their callers read, `\w` and `\zaln` become one
`Word` with alignment groups, a span that starts mid-paragraph says so
(`continued`), and parts hide through `Show`. A reader app, or a Gospel harmony
showing passages from several books side by side, draws them without knowing
USFM, and so does a renderer that writes something other than HTML.
