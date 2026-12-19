# tiffin-prep

Converts notes, questions and study notes into tiffin's notes format: one USFM
book per Bible book, in the `\z` vocabulary of `../vocabulary.ext`.

```text
tiffin_prep::prepare(&Container::read("en_tn")?)?
  → Prepared { notes: Parts { title, language, books: [Book { book: GEN, usfm, fields }, …], articles },
               findings, citations, bare_references, link_ranges, source_bytes }
library.install_notes("en_tn", &prepared.notes, sha256)?      tiffin checks it again, then writes
tiffin-prep lib.sqlite ~/corpora/en_tn --id en_tn             the same, from the command line
```

The reader is picked from the container:

```text
manifest.yaml, Translation Notes, ./tn_GEN.tsv         → 7-column notes TSV
manifest.yaml, Translation Questions, ./tq_GEN.tsv     → 7-column questions TSV
manifest.yaml, Translation Notes, ./en_tn_01-GEN.tsv   → 9-column notes TSV
manifest.yaml, Translation Notes, ./gen                → markdown folder: gen/front/intro.md, gen/01/28.md …
StudyNotes.xml, BookIntros.xml (TyndaleOpenStudyNotes) → Tyndale XML; Profiles.xml, ThemeNotes.xml → its articles
manifest.yaml, Translation Words, bible/kt/grace.md    → articles kt/grace …; bible/config.yaml → verse links
manifest.yaml, TSV Translation Words Links, twl_JHN.tsv → word links (quote, occurrence → article key)
anything else                                          → Err(Unsupported { subject, paths })
```

A WA tN chunk:

```text
gen/01/28.md                                 \c 1
                                             \p \v 28
# Be fruitful, and multiply                  \zitem-s |x-to="29"\*
                                             \zh Be fruitful, and multiply
God told them … (see Genesis 9:1)            \p God told them … (see \ref Genesis 9:1|loc="GEN 9:1"\ref*)
                                             \zitem-e\*
```

A Tyndale note:

```text
<item name="Ps.7.title">                     \c 7
  <p class="sn-text"><span                   \zitem-s\*
    class="sn-excerpt">Cush</span> …         \p \zq Cush\zq* …
                                             \zitem-e\*
<a href="?bref=Pr.8.22-31">Prov 8:22-31</a>  \ref Prov 8:22-31|loc="PRO 8:22-31"\ref*
```

A Tyndale article, and its links:

```text
<item name="AdamAndEve" typename="Profile">           Article { key: "AdamAndEve", title: "Adam and Eve",
  <refs>Gen.2.7-4.2</refs>                                     refs: [GEN 2:7-4:2],
  <p class="profile-body-fl">Adam was …</p>                    usfm: "\m Adam was …",
  <p class="profile-refs"><a href="?bref=Gen.1.26-31">         further: [GEN 1:26-31, …] }
<a href="?item=Blessing_ThemeNote_Filament">           \jmp Blessing|href="article:Blessing"\jmp*
<a href="?item=Gen.1.2_StudyNote_Filament">            \ref study note on 1:2|loc="GEN 1:2"\ref*
<a href="?item=Gen_BookIntro_Filament">                \ref Genesis Book Introduction|loc="GEN 0"\ref*
```

What the vocabulary doesn't hold goes in the item's `fields`, a JSON object:
uW's Tags column (`{"Tags":"keyterm"}`), Tyndale's typename
(`{"typename":"StudyNote"}`). A TSV may add columns after a known header's:
each goes in `fields` under its header name, in file order, and an empty cell
is left out. A header with an unnamed or repeated column is refused. A cell's
literal `\n` (or `<br>` in the 9-column form) starts a paragraph:

```text
Where Scripture begins.\nἀρχῇ has no article.   → \p Where Scripture begins.
                                                  \p ἀρχῇ has no article.
```

A link to a chunk's first verse takes the range
its text names, when the text reads as one passage of the same book:

```text
[10:1–32](../10/01.md)                \ref 10:1–32|loc="GEN 10:1-32"\ref*
[Song of Songs 1:13](./12.md) in 05/  \ref …|loc="SNG 1:13"\ref*   and a link-text-chapter finding
[Exodus 3:1](../01/22.md)             \ref …|loc="GEN 1:22"\ref*   another book: the path stands
```

What a reader can't carry (a table, raw HTML, a link it can't resolve) keeps
its text and is a `Finding { kind, path, detail }`. Citations are found in
note text, never in headings.

Every book and article `prepare` writes passes `tiffin::notes::problems`
(check, lint, fields, article links), and installs. Goldens for six GEN slices
and three Tyndale articles: `tests/read/` (`UPDATE_GOLDENS=1` rewrites them).
Whole resources, each installed into a SQLite file in the temp dir:

```text
cargo run --release -p tiffin-prep --example notes_corpus -- ~/corpora/en_tn ~/corpora/"Tyndale Open Study Notes"
```
