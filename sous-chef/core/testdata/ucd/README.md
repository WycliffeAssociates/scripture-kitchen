# Unicode Character Database extracts (UCD 17.0.0)

The pinned inputs behind `src/unicode/table.rs`, `src/unicode/pools.rs`,
galley's `sous-unicode.ts` and `sous-unicode-names.ts`, and the grapheme-atom
and word conformance gates, with UTS #39's `confusables.txt` of the same version. They are committed reference data, read only by
`bin/gen-unicode.rs`, `bin/gen-lemma.rs` and by tests — `sous-core` opens no file at runtime.

Each extract keeps the file's pristine eight-line header (title, date,
copyright, licence pointer) so its provenance travels with it, followed by
only the lines the generator reads. `GraphemeBreakTest.txt`,
`WordBreakTest.txt` and `GraphemeBreakProperty.txt` are pristine. `UnicodeData.txt` has no header;
its extract is the pristine lines of every `P*`, `S*`, `Cf`, `Cc` and `Z*`
scalar.

## Files

| file | source under `https://www.unicode.org/Public/17.0.0/ucd/` | lines kept | feeds |
| --- | --- | --- | --- |
| `DerivedGeneralCategory.txt` | `extracted/DerivedGeneralCategory.txt` | GC ∈ L\*, M\*, N\*, P\*, S\*, Z\*, Cc, Cf | mark, punctuation, symbol, decimal digit, control, format; `CATEGORIES` in `src/messages/tables.rs`, the `\p{…}` tests `galley/sous-messages.ts` makes |
| `DerivedCoreProperties.txt` | `DerivedCoreProperties.txt` | Alphabetic, Uppercase, Lowercase, `InCB; Linker` | alphabetic, casing, linker |
| `PropList.txt` | `PropList.txt` | White_Space, Quotation_Mark, Dash, Sentence_Terminal, Terminal_Punctuation | whitespace; the four G2 pools of `src/unicode/pools.rs` |
| `GraphemeBreakProperty.txt` | `auxiliary/GraphemeBreakProperty.txt` | pristine | extender, complex, gcb-control, prepend |
| `emoji-data.txt` | `emoji/emoji-data.txt` | Extended_Pictographic | complex |
| `GraphemeBreakTest.txt` | `auxiliary/GraphemeBreakTest.txt` | pristine | `tests/atom_conformance.rs` only |
| `WordBreakTest.txt` | `auxiliary/WordBreakTest.txt` | pristine | `mise/tests/word_break_conformance.rs` only |
| `confusables.txt` | `https://www.unicode.org/Public/17.0.0/security/confusables.txt` (not under `ucd/`) | the 11-line header, then lines whose source is GC `P*` or `S*` | `LOOKALIKES` in `src/unicode/pools.rs`, and through it the quote groups of `src/project.rs` |
| `UnicodeData.txt` | `UnicodeData.txt` | lines whose general category (field 3) is `P*`, `S*`, `Cf`, `Cc` or `Z*`: every pooled mark, and every scalar a hygiene message names | `NAMES` in `galley/sous-unicode-names.ts`, lowercased |
| `NameAliases.txt` | `NameAliases.txt` | the 8-line header, then the `control` and `figment` aliases | a control's name in `NAMES`: its first alias, since `UnicodeData.txt` calls it `<control>` |
| `UnicodeData-lemma.txt` | `UnicodeData.txt` | every line in U+0300..03FF, U+0590..05FF, U+1F00..1FFF and U+FB1D..FB4F | `mise/src/lemma/table.rs` (`fold_lemma/1`'s decompositions, combining classes and lowercase), through `bin/gen-lemma.rs` |
| `BidiBrackets.txt` | `BidiBrackets.txt` | the 8-line header, then every data line | `BRACKETS` and `BRACKET_PAIRS` in `src/unicode/pools.rs` and `galley/sous-unicode.ts`, less any pair with a `Quotation_Mark` side |

Noncharacters (`U+FDD0..=U+FDEF`, every `U+xxFFFE`/`U+xxFFFF`) are a spec
constant, not a file.

## Checksums

xxh3-64 of each committed file, so a silent edit is visible:

| file | xxh3-64 | bytes |
| --- | --- | --- |
| `DerivedCoreProperties.txt` | `b7474ad887ba584a` | 206910 |
| `DerivedGeneralCategory.txt` | `562532f70863528e` | 233096 |
| `GraphemeBreakProperty.txt` | `989f35989eaea2d1` | 99377 |
| `GraphemeBreakTest.txt` | `38c0549730f9c575` | 126570 |
| `WordBreakTest.txt` | `28447c95a1210978` | 322136 |
| `PropList.txt` | `86cd819867f34195` | 21783 |
| `emoji-data.txt` | `dba1f22ec5cbd739` | 39444 |
| `confusables.txt` | `3ed75ae6793dff71` | 118538 |
| `UnicodeData.txt` | `96cf2629cfb20ca7` | 537844 |
| `UnicodeData-lemma.txt` | `b6f3f8cb8b6a874b` | 44002 |
| `NameAliases.txt` | `3734aa165302f43f` | 3051 |
| `BidiBrackets.txt` | `170a299a6c705ffc` | 6300 |

## Reproducing the extracts

From a directory holding the ten pristine `ucd/` downloads and `confusables.txt`:

```sh
{ sed -n '1,8p' DerivedGeneralCategory.txt
  grep -E '; (Lu|Ll|Lt|Lm|Lo|Mn|Mc|Me|Nd|Nl|No|Pc|Pd|Ps|Pe|Pi|Pf|Po|Sm|Sc|Sk|So|Zs|Zl|Zp|Cc|Cf) ' DerivedGeneralCategory.txt
} > out/DerivedGeneralCategory.txt

{ sed -n '1,8p' DerivedCoreProperties.txt
  grep -E '; (Alphabetic|Uppercase|Lowercase)( |#)' DerivedCoreProperties.txt
  grep -E '; InCB; Linker' DerivedCoreProperties.txt
} > out/DerivedCoreProperties.txt

{ sed -n '1,8p' PropList.txt
  grep -E '; (White_Space|Quotation_Mark|Dash|Sentence_Terminal|Terminal_Punctuation) ' \
    PropList.txt
} > out/PropList.txt
{ sed -n '1,8p' emoji-data.txt; grep -E '; Extended_Pictographic' emoji-data.txt; } > out/emoji-data.txt
cp GraphemeBreakProperty.txt GraphemeBreakTest.txt WordBreakTest.txt out/
awk -F';' '$3 ~ /^([PS]|Cf|Cc|Z)/' UnicodeData.txt > out/UnicodeData.txt
grep -E '^(03[0-9A-F]{2}|05[9A-F][0-9A-F]|1F[0-9A-F]{2}|FB(1[D-F]|[234][0-9A-F]));' UnicodeData.txt \
  > out/UnicodeData-lemma.txt
{ sed -n '1,8p' NameAliases.txt; grep -E ';(control|figment)$' NameAliases.txt; } > out/NameAliases.txt
{ sed -n '1,8p' BidiBrackets.txt; grep '^[0-9A-F]' BidiBrackets.txt; } > out/BidiBrackets.txt

# confusables.txt keeps its 11 header lines and every mapping from a mark.
python3 - out/DerivedGeneralCategory.txt confusables.txt out/confusables.txt <<'EOF'
import sys
gc, src, dst = sys.argv[1:4]
marks = set()
for line in open(gc, encoding="utf-8"):
    body = line.split("#")[0].strip()
    if body and body.split(";")[1].strip()[0] in "PS":
        lo, _, hi = body.split(";")[0].strip().partition("..")
        marks.update(range(int(lo, 16), int(hi or lo, 16) + 1))
lines = open(src, encoding="utf-8").read().split("\n")
kept = [l for l in lines[11:] if l.split("#")[0].strip()
        and int(l.split(";")[0], 16) in marks]
open(dst, "w", encoding="utf-8").write("\n".join(lines[:11] + kept) + "\n")
EOF
```

## Version discipline

The pin must match two other things or the gates disagree with each other:

1. **`std`'s Unicode version.** `unicode::tests::std_char_predicates_agree_over_every_scalar`
   compares `is_alphabetic`/`is_uppercase`/`is_lowercase`/`is_whitespace`
   against `char`'s own tables over every scalar. If a toolchain bump moves
   `std` off 17.0.0, bump this pin — do not relax the test.
2. **`unicode-segmentation`'s Unicode version.** It is the dev-dependency
   oracle for `tests/atom_conformance.rs`; a skew would compare the atom rule
   against a different algorithm than `GraphemeBreakTest.txt` states.

## Refreshing to a new Unicode version

1. Re-download the ten files from
   `https://www.unicode.org/Public/<VERSION>/ucd/` and `confusables.txt` from
   `https://www.unicode.org/Public/<VERSION>/security/`, and re-run the trim
   commands above; update the checksum table.
2. Bump `unicode-segmentation` to the release targeting that version.
3. `cargo run -p sous-core --bin gen-unicode` and `cargo run -p sous-core --bin gen-lemma`
   (a new version there is `fold_lemma/2`).
4. `cargo test -p sous-core -p mise` — drift, std cross-check, index-path agreement,
   generator determinism, and every conformance gate must stay green. Run
   `cargo run -p sous-core --release --example atom_fleet` as the calibration
   check and record its count in `sous-chef/evidence.md`.

## Licence

These data files are distributed under the Unicode Licence; each file's own
header carries the terms. They are included as reference data for generation
and testing.
