# Versification schemes

One file per scheme, in the Copenhagen Alliance mapping format
(`maxVerses`, `mappedVerses`, `partialVerses`, `excludedVerses`). `gen-canon`
reads all but `partialVerses`, which only lists the parts `lxx` cuts some
verses into: a mapping row that names a part carries its letter itself.
`org.json`'s own eight `mappedVerses` rows (S3Y into DAG) are not read,
because `org` is the pivot and every `org` verse is itself. Licence and
attribution: `../../NOTICE`.

canon's `lxx` is Rahlfs's edition: its counts, and its rows wherever editions
number differently.

## The six vendored files

`org`, `eng`, `lxx`, `vul`, `rsc` and `rso` are copied unchanged from
nida-institute/versification, `versification-mappings/standard-mappings/`, at
commit `519af776ab65d89a51e37f750779250f940459ef`. To update them, copy the
new files over these, rerun `cargo run -p canon-gen`, and review the table
diff and any fixture that changes.

`ethiopian_custom.json` from the same directory is not vendored: nothing here
asks for it yet.

### Errata

Four `mappedVerses` rows pair ranges of different lengths in a way only a
typo explains. The files stay unchanged; `gen-canon`'s `ERRATA` corrects the
rows as it reads them, and fails if one is no longer there to correct.

| scheme | row as written | read as | why |
|---|---|---|---|
| `vul` | `DAG 3:52-23` → `S3Y 1:30-31` | `DAG 3:52-53` | backwards; `org.json` pairs S3Y 1:30-31 with DAG 3:52-53 |
| `vul` | `DAG 13:1-63` → `SUS 1:63` | `SUS 1:1-63` | a whole chapter onto its last verse; it is Susanna, verse for verse |
| `vul` | `DAG 14:1-42` → `BEL 1:42` | `BEL 1:1-42` | likewise, Bel |
| `rso` | `PSA 89:2-6` → `PSA 90:1-6` | `PSA 90:2-6` | five verses onto six; the row before already sends 89:0-1 to 90:0-1 |

Other rows are dropped (`gen-canon`'s `DROPPED`). `vul.json` counts
Jonah as the Vulgate and `org` do (chapter 1 has 16 verses, chapter 2 has
11), but carries `eng.json`'s Jonah rows (`JON 1:17` → `JON 2:1` and
`JON 2:1-10` → `JON 2:2-11`), which assume `eng`'s 17 and 10. Read as written,
vul's JON 1:17 does not exist and every verse of its Jonah 2 maps one off.
Without them vul's Jonah is `org`'s, verse for verse.

`lxx.json`'s fourteen rows for EXO 36:25-38 (onto MT 39:17-30) follow Brenton,
who cuts 36:23 in two. Rahlfs doesn't, so under his numbers each is one verse
short. They are dropped, and `ADDED` has 36:24-38 onto MT 39:17-31.
The rows are Paratext's own, not a conversion error: its `lxx.vrs` (1.6, in
sillsdev/libpalaso) has the same fourteen, also without 36:24, and names no
edition.

Rows that send one verse to several are restored (`gen-canon`'s `RESTORED`).
A `.vrs` writes those as several `X = A` lines, but `mappedVerses` is a JSON
object whose keys can't repeat, so each file kept only the last target.
`gen-canon` checks the file still holds that last target and adds the others.

| scheme | rows | example |
|---|---|---|
| `eng`, `ulb` | 4 Psalm titles | `PSA 51:0` → 51:1, 51:2 (the file has 51:2 only) |
| `rsc` | 7 | `REV 13:1` → `REV 12:18`, `REV 13:1` |
| `rso` | `rsc`'s 7 and 6 of 2CH 37 | `2CH 37:2` → `MAN 1:2-5` |
| `vul` | 51 | `MRK 4:40` → 4:40, 4:41 |

Rows no file has are added (`gen-canon`'s `ADDED`, each passage with its
reason and any upstream issue). `gen-canon` fails if the file gains a row
sharing a verse with an added one, on either side, so a re-vendor surfaces a
passage upstream has mapped itself.

| scheme | rows | why | upstream |
|---|---|---|---|
| `eng` | `ACT 19:40-41` → `ACT 19:40` | NA's 19:40 ends with KJV's 19:41 ("And when he had thus spoken, he dismissed the assembly") | |
| `eng` | `2CO 13:12-13` → 13:12, `2CO 13:14` → 13:13 | `eng` has the KJV's 14 verses; NA, which `org` follows, joins its 13:12-13 | |
| `lxx` | `1KI 20:1-29` → `1KI 21:1-29` | the LXX swaps the two chapters; the file maps only its 21 | [#30](https://github.com/nida-institute/versification/issues/30) |
| `lxx` | 1KI 7, all 50 verses | Solomon's own house (MT 7:1-12) comes after the temple's furnishings | |
| `lxx` | `NUM 1:24-35` → 1:26-37, `NUM 1:36-37` → 1:24-25 | Gad is counted after Benjamin | |
| `lxx` | NUM 26:15-47, and `NUM 26:1` → 25:19, 26:1 | another order of tribes; 26:1 holds MT 25:19 | |
| `lxx` | `EXO 36:18-19` → `EXO 39:11-12` | the file skips two rows of the breastpiece's stones | |
| `lxx` | `EXO 36:24-38` → `EXO 39:17-31` | Rahlfs's numbering, for the Brenton rows dropped above | |
| `lxx` | EXO 37, and most of 38 and 39 | the tabernacle's making is told in another order | |
| `lxx` | `EZK 7:3-6` → 7:6-9, `EZK 7:7-9` → 7:3-5 | MT 7:6-9 comes first | |

`ulb` numbers both `eng` chapters as `org` does.

Two chapter counts are corrected (`gen-canon`'s `COUNTS`, which fails if the
file no longer holds the one corrected): `lxx`'s EZR 14 is 17, not 23, and EZR
19 is 37, not 38. The file's own rows there are `EZR 14:1-17` → `NEH 4:1-17`
and `EZR 19:1-37` → `NEH 9:1-37`, and Rahlfs and Brenton both number 17 and
37. 23 and 38 are `eng`'s NEH 4 and 9, whose extra verses `lxx` already counts
in EZR 13 and 20.

### How the `lxx` passages were checked

Each verse of Rahlfs's text (CrossWire's `LXX` module) was scored against
every Hebrew verse of the book in MACULA Hebrew, by the Greek Strong's numbers
and word forms MACULA gives each Hebrew word, weighted by rarity (cosine, 0 to
1). Exodus was scored within MT 35-40, because MT 25-31 gives the same items
as instructions. "Same number" is the score of the Hebrew verse canon answered
with before.

| passage | verses | target scores best | median target | median runner-up | median same number |
|---|---|---|---|---|---|
| 1KI 20 | 29 | 29 | 0.78 | 0.34 | 0.02 |
| 1KI 7 | 50 | 50 | 0.70 | 0.28 | 0.01 |
| NUM 1 | 14 | 7 | 0.65 | 0.60 | 0.47 |
| NUM 26 (pairs) | 35 | 35 | 0.80 | 0.36 | 0.16 |
| EXO 36:18-19 | 2 | 2 | 0.66 | 0.06 | 0.00 |
| EXO 36:24-38 | 15 | 15 | 0.77 | 0.36 | 0.00 |
| EXO 37 | 21 | 21 | 0.75 | 0.41 | 0.00 |
| EXO 38 (pairs) | 20 | 20 | 0.52 | 0.36 | 0.00 |
| EXO 39 | 19 | 19 | 0.70 | 0.42 | 0.00 |
| EZK 7 | 7 | 6 | 0.69 | 0.48 | 0.10 |

NUM 1's other seven are its "of the sons of X" verses, one formula twelve
times over: the tribe named decides them, and each tribe's total, the verse
after, scores best. EZK 7:9 ("for thus says the Lord") ties with 11:12 and is
MT 7:5 by its place. EXO 39:7, the bases of the tent's door, is the closest of
its chapter (0.43 against 0.38): MT 38:30 is the one verse that casts them.

Left out, so these still map to their own number:

- EXO 36:8 (half MT 36:8, half 39:1).
- EXO 38:10-11, 14-16 and 18-21: condensed or composite, with no one Hebrew
  verse clearly ahead.
- EXO 39:9 (reads as the rest of MT 38:30) and 39:15 (as MT 39:38): each
  scores higher on the list of things to make in MT 35 (0.59 against 0.44,
  0.61 against 0.52).
- EXO 39:11 (the leftover gold) has no Hebrew verse, and 39:21 (the pegs and
  tools) ties between MT 39:40 and 38:20.

Separately, a few rows start past their own scheme's counts (`rso`'s
`2ES 7:106-140`, `eng`'s `ESG 8:37-41`, `lxx`'s `EZR 13:1-38`). They are kept,
and `map` never answers with a verse its scheme doesn't have.

Every other unequal pair is a real merge or split (one side a single verse),
such as `rsc`'s `PSA 89:0-1` → `PSA 90:0`.

`org`, `eng` and `lxx` also count six Paratext-only texts (BLT, DNT, JDB,
JSA, SST, TBS: alternate Greek forms of Bel, Daniel, Judges, Joshua, Susanna
and Tobit). They are not USFM book identifiers, so `gen-canon` drops them by
name. Any other unknown code is an error.

## `ulb.json`

Measured from `testData/exampleCorpora/en_ulb` (WycliffeAssociates/en_ulb) on
2026-11-05: for each book, the highest verse number in each chapter, with
bridges counting their upper end. en_ulb has no internal gaps, so the counts
are the verses it numbers. `mappedVerses` is `eng.json`'s rows for the 66
books, copied, because en_ulb numbers like `eng` everywhere except:

| chapter | en_ulb | eng | org | en_ulb's footnote |
|---|---|---|---|---|
| ACT 19 | 40 | 41 | 40 | "Some Greek copies number this last sentence as verse 41." |
| 2CO 13 | 13 | 14 | 13 | "Some translations number this sentence as verse 14." |

`eng.json` maps neither chapter, so `ulb` needs no mapping rows of its own
there: in both, `ulb` and `org` already agree. `gen-canon` adds `eng`'s
ACT 19 and 2CO 13 rows (above) to `eng` alone.

The two disagreements the plan expected (3 John 1 and Revelation 12) are not
disagreements: en_ulb has 15 and 18 verses, as `eng` and `org` do.

To re-measure after en_ulb changes, recount `\c`/`\v` the same way and
compare with `eng.json` chapter by chapter. A new difference is a
versification decision for review, not a silent update.
