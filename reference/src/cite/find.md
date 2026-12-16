# Citations in running prose

```text
"see Rom 1:1, cf. 2 Tim 1:1-2"  -> "Rom 1:1" | "2 Tim 1:1-2"
"Rom 1:1, 5; 2:3"               -> "Rom 1:1, 5; 2:3"   one, three references
"I will mark 2 items"           -> none
"Numbers 3 and 4 were missing"  -> none
"in Numbers 3 and 4"            -> "Numbers 3"
```

`find_citations` looks for a book's name, a space and a number on one line (a tab is a table's column, not a space). It
reads the numbers as `cite` does in prose, and returns the bytes from the name
to the last number that read.

## What names a book

- A whole name, alias or code in the catalogue, never a prefix. The last
  period of each word may be an abbreviation's (`Rom. 8`, `1 Cor. 13:4`).
- It starts with a capital, or is in a script without case. `romans 8:28` is
  not found.
- Peripherals (`INT 5`) are not found unless the host listed the book.
- `Pss` is not found: SBL means Psalms, and the code is the Psalms of Solomon.
- Roman numerals (`II Tim 1:1`) are not read.

## When a bare chapter counts

`Acts 2` is a citation. A verse (`Acts 2:1`) always settles it; without one:

- The chapter must exist in some scheme: not `Acts 40`, nor `Acts 2,000`.
- `Act`, `Pro` and `Sir`, two capitals (`PR 12`), and a full name with a
  period (`We saw John. 3 men`) need a verse.
- **Sentence-initial words.** Numbers, Judges, Job, Mark, Song and Wisdom are
  words first. Opening a sentence, one needs a verse, or the citation must end
  its phrase (`Mark 2.`, a heading `Numbers 3`). So `Mark 2 tells how…` is
  missed, the price of passing over `Mark 2 items`. Inside a sentence
  (`in Mark 2`, `cf. Mark 2`) it counts.

A sentence opens after `.`, `!`, `?` or `:`, or at a line's start past any
bullet or quote mark. `cf.`, `e.g.`, `i.e.`, `viz.`, `vs.`, `esp.`, `ff.` and
`v.` don't end one.

A person's name with a number is still found: `Dan 5 times` is Daniel 5.

## Where a citation ends

- `,` and `;` continue it until another book: `Rom 1:1, 2 Tim 1:1` is two.
- After a verse, a comma's number is a verse, whatever follows. A bare chapter
  continues only where no word but `and` or `or` follows it, so
  `Acts 2, 3 thousand` is Acts 2.
- `and` doesn't continue: `Rom 1:1 and 3` is Romans 1:1.
- `f` and `ff` close it and are left out of the range: `8:28ff` is 8:28.
- A range that doesn't read (`8:5-2`) is its first number. `-` and `–` make
  ranges; `—` is punctuation.
- A number running into something else is no citation: `3rd`, `2%`, `3/4`,
  `3:16:20`.

Markdown is prose here. A caller that has code spans or links drops the ranges
inside them.
