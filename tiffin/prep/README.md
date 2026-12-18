# tiffin-prep

Converts notes, questions and study notes into tiffin's notes format: one USFM
book per Bible book, in the `\z` vocabulary of `../vocabulary.ext`.

```text
tiffin_prep::prepare(&Container::read("en_tn")?)?
  → Prepared { books: [Book { book: GEN, usfm }, …], findings, citations, bare_references, source_bytes }
```

The reader is picked from the container:

```text
manifest.yaml, Translation Notes, ./tn_GEN.tsv         → 7-column notes TSV
manifest.yaml, Translation Questions, ./tq_GEN.tsv     → 7-column questions TSV
manifest.yaml, Translation Notes, ./en_tn_01-GEN.tsv   → 9-column notes TSV
manifest.yaml, Translation Notes, ./gen                → markdown folder: gen/front/intro.md, gen/01/28.md …
StudyNotes.xml, BookIntros.xml (TyndaleOpenStudyNotes) → Tyndale XML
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

What a reader can't carry (a table, raw HTML, a link it can't resolve) keeps
its text and is a `Finding { kind, path, detail }`. Citations are found in
note text, never in headings.

Every book `prepare` writes passes `tiffin::notes::lint` and
`tiffin::notes::check::check`. Goldens for six GEN slices: `tests/read/`
(`UPDATE_GOLDENS=1` rewrites them). Whole resources:

```text
cargo run --release -p tiffin-prep --example notes_corpus -- ~/Downloads/en_tn ~/Downloads/"Tyndale Open Study Notes"
```
