# Level 2 — word conventions

Word work starts only after Level 1 observations and judgment have proven the
common substrate. It uses words in free positions; forced positions are
classified from the learned terminal table rather than from a hard-coded
punctuation list. Convention-learned lane.

Status: **casing landed and calibrated (W1, W3); doubled words landed and
calibrated (W2); sticky keys landed as letter run length (W4).**
The walk, the row, and what stands
before a word are [../core/src/words.md](../core/src/words.md), the channels
and the terminal table are [../core/src/judge.md](../core/src/judge.md).

## Approved directions

- **Casing convention:** compare a case-folded word's forms in free positions.
  Bivariant words abstain. Uncased scripts pay almost nothing and stay silent.
  **Landed as `Channel::Casing`, on by default.** "Almost nothing" is measured:
  an uncased chapter's word row is 48 B against English's 5.3 KB, and its walk
  is faster than the substrate's (evidence.md, 2026-09-04).
- **Forced positions are learned, not listed.** Which punctuation a corpus puts
  a capital after is a fact about that corpus, so the row stores the glyph that
  stood before each word and the judge asks a `TerminalTable` built from the
  substrate's own follow lane. A glyph forces at
  `terminal_upper_share_bp` (8,000 = 80%) of its cased handoffs. Quotes and
  brackets ride, and a quote marks the context: `he said, "Name` is the comma
  through a quote, which forces in en_ulb (9,429 bp) while the bare comma does
  not (1,023 bp), and stays free in a corpus that opens speech in lowercase
  (evidence.md, W3 and the quote-context row).
- **Doubled words:** keep adjacent and punctuation-separated counters distinct.
  **Landed as `Channel::Doubled`, on by default: guilty until innocent.** Every
  doubling fires unless that key is doubled at least `support_floor` (5) times
  in the corpus, so `vous vous` x148 is the language and one `surface surface`
  in a word used 47 times is a slip; the word band and `word_support_floor` do
  not apply. `doubled_bare` (on) and `doubled_separated` (off by default) switch each key. A pair
  never spans a verse boundary (JOB 20:7-8 `…'Where is he?'` / `He will fly`);
  a line break inside a verse is whitespace. A separated pair whose separator's
  context forces a capital in the same learned `TerminalTable` the casing
  channel reads is a sentence boundary, not a doubling — `go. Go` is two
  sentences.
- **Doubling has nothing to do with case, so uncased scripts are judged too.**
  That is the one place they stop paying nothing: the walk now hashes every
  word and an uncased chapter keeps one doubles row per distinct word. Measured
  (evidence.md, W2): amh 1.09 MB of chapter rows and hin2017 4.96 MB against ~0
  before, while a cased Bible's doubles lane is 1-17 KB against megabytes of
  casing rows. hin2017 fires 14 rows for it; amh fires none.
- **Productive reduplication recuses the corpus, not the word.** If more than
  `doubles_productive_bp` of the vocabulary appears doubled twice or more,
  doubling means something in this language and the channel abstains for the
  whole corpus. A share and never a count, so Jonah and a whole Bible answer the
  same way. `doubles: Auto | Always | Never` is the override.
- **Sticky keys: landed as letter run length.** A letter repeated more times in
  a row than that letter is ever repeated with support in this corpus —
  `theee` against thousands of `ee`. **Landed as `Channel::LetterRun`, on by
  default.** It is the same shape as the doubled rule one level down: the
  denominator is that LETTER's own habit of repeating (every run of it of two
  or more), so a language that doubles its vowels everywhere is judged on its
  triples, and a script that never repeats a letter is judged on nothing.
  The letter's supported longest is the longest length it repeats on
  `word_support_floor` runs, or 1 where none does; every longer length it
  reaches is a row, and length 2 never fires. So `tyyypo` fires where `y`
  never doubles, and `eee` is silent where `eee` is itself established. The
  site is the word the run sits inside.
- **A sticky key is a review row, not a verdict.** Emphatic spelling
  (`aaaah`), a transliteration convention, and a stuck keyboard all reach the
  same lane, and the counts cannot tell them apart. What the row claims is that
  this text does not otherwise write that letter that way; a person decides.

## Calibrated on the fleet

Word casing fires at **twenty times** glyph-rule volume under shared bands —
p50 201 rows per corpus against the glyph channels' p50 10, over all 1,504
fleet corpora (`core/examples/word_volume.rs`, evidence.md W3). The glyph
staircase at **a tenth of every share** puts it at p50 11 / p90 31 / p95 42,
which is the glyph channels' own volume, so:

- `JudgingConfig::word_bands` = `Staircase::WORD_STEPS`, 250 / 100 / 30 / 10 /
  3 basis points;
- `JudgingConfig::word_support_floor` = 20 — the sweep shows 5, 10, and 20
  identical at that ladder, because its two lowest rungs cannot fire at all;
- `channels.casing` = **true**, since that volume holds. That was the
  condition, and it is met.

A share alone cannot name one slip in a name. At the word ladder a single odd
use fires only once a word has about 334 free uses (1/334 is under 30 bp), and
between 101 and 333 nothing can, so in a New Testament every name but God,
Jesus, Lord and Christ is out of reach. Hence a count beside the share, one way
only:

- `casing.slip_max` = **2** lowercase uses of a word whose usual form is
  Title fire whatever their share, once that usual form has
  `casing.slip_usual_min` = **20** uses. On clean en_ulb NT this names nothing
  and puts all 45 names used 20+ times in reach; at 5 or 10 it names `olives`
  beside Mount of Olives. On the bem_reg Bible it names 50 words, mostly real
  slips (`Lelo mose atile`, `abena lebi`) with homographs among them (`ici
  paulo` in Genesis).
- The other way, a capital in an ordinary word, stays on the share: a count
  there names 47 words in en_ulb NT, nearly all deliberate (Day, Law, Name,
  Glory, Death, the Prophets).
- `casing.ignore_upper` = **true**: all-caps uses are never named. `KING OF
  THE JEWS`, `JESUS OF NAZARETH` and a heading in capitals are set that way on
  purpose.

Letter runs needed no fleet sweep. The rule was that the tier decides the
default unless it shows more than about five rows a corpus, and it shows
**9 rows across the 8 committed corpora — mean 1.1, max 4, three of them
silent** (`core/examples/word_volume.rs`, evidence.md W4), so
`channels.letter_runs` = **true**. Every row the tier fires is a real typo:
`joyfullly` (en_ulb, PSA 81:1), `d'Asssyrie` (francl), `mmmoja`, `wazeee`,
`Aliiita` (swhulb), `yaaake`, `chazooona` (nya).

Doubled words are calibrated on the same fleet
(`core/examples/word_volume.rs`, evidence.md W2 and D1):

- volume is **p50 55 / p90 142 / p95 180 / max 518** rows per corpus, p50 14 /
  p90 80 with the separated key off; the separated lane is mostly vocatives
  and genealogy chains (`Moses, Moses`, `Abiud, Abiud`), which is what
  `doubled_separated` is for, and why it ships off;
- the vocabulary share that doubles has **no knee**: p50 14 / p90 68 / p95 99
  basis points over 1,504 corpora, maximum 477. `doubles_productive_bp` =
  **300** recuses the 4 most reduplicating corpora (kms, djkNT, kmh-m, urim).
  Bantu reduplication (nya 14 bp, swhulb 18 bp) stays judged; a project it
  floods turns the channel off.

The word rule itself is measured: over the 1,504-corpus fleet it agrees with
UAX #29 on 98%+ of words in every spaced script, and on almost none in Thai,
Lao, Khmer, Burmese, Han, Kana, and Tibetan — where neither rule works without
a dictionary and the word lanes abstain. Hebrew's 8.7% is the maqaf, which
UAX 29 splits and this rule joins. Per-script rates: evidence.md, 2026-09-04.

## Idea shelf, not approved rules

- character n-gram surprisal;
- hapax-rate context;
- compound/split comparison against the corpus vocabulary.
- ~~typos as one edit from a frequent word~~ — left the shelf as
  `sous --typos <corpus>`, an on-demand reviewer action (`typos.md`), never a
  channel: too slow to judge on every publication and too noisy to trust
  silently on a short-word language (`evidence.md`, 2026-09-07).

These remain probes until each can state a narrow claim, fair comparison
population, counterexamples, and actionable result. "Not in the vocabulary" is
never sufficient; names, loanwords, and productive morphology are standing
counterexamples.

**Word length left the shelf as an off-by-default channel.**
`Channel::WordLength` names a word used at most `word_length.max_uses` (2)
times that stands `word_length.sigma` (4.0, fractional) standard deviations
above the corpus's own occurrence-weighted mean word length. Only the rare
ones: a long word the corpus keeps using is its vocabulary. Under the word
floor it had before, en_ulb NT named only `righteousness` (88) and
`understanding` (24) and could never name a run-together word, which occurs
once. It is a deviation from the rule above rather than an exception to it:
the standing counterexamples are exactly why `channels.word_length` ships
**false**. It exists because the length is already in the row, and because a
corpus whose typography has run words together has no other lane that sees it.
It abstains in uncased scripts, where a word is in no row at all.
