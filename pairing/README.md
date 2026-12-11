# pairing

Word alignment on the device: which word of a translation goes with which
Greek or Hebrew word, kept current on every save, with no GPU and no network.

```text
let mut fl = FastLoop::build(&verses, Opts::default());   whole project: Model 2's gdfa start, the HMM with fertility and annealing, union fills
let mut fl = FastLoop::build(&verses, Opts::model2_posterior());   the earlier recipe: posterior start and fills, the plain HMM
hmm::cold(&ids, &HmmOpts::best(), &model2_gdfa(…)).union  the cold aligner, one shot (sym:: for other symmetrisations)
fl.pin(key, &server_links);                               the trained aligner's links, or the team's vetted ones
let saved = fl.update(&verse);                            one save: 2–8 ms on a New Testament
fl.unit(key)  → Unit { words, spans, links: [Link { source, target, conf, origin }] }
fl.edits_since_build()                                    the host rebuilds in the background when this grows

stems::find(&forms, &verses, n_lemmas, StemOpts::default())     lemma → letter stem
  kept for the lemmas linked_forms(&verses, …) has: a confident link
Unigram::train(&types, UnigramOpts::for_types(n)), Affixes::learn(linked_forms(…), …)   word → pieces
check(&verses, &Inputs { forms, stems, pieces, names, gateway_lacks, others }, &CheckOpts::default())
  → [NearMiss { θεός, ACT 21:20, "lsa" ~ "lesa", 1092 of 1121 }, Missing { … }, Name { Ἰησοῦς, "yesy" ~ "yesu" }]
coverage(&verses, &CoverageOpts::default())                    the review list: no link first, then by share linked
  → [Covered { MAT 5:34, linked: 0, any_link: false, … }, …, Covered { MRK 9:40, linked: 0, any_link: true, … }, …]
```

## Where it sits

```text
 server (GPU, a queued job)                    device (galley's wasm, in Sefer)
 ─────────────────────────                     ────────────────────────────────
 trainer: PyTorch, LoRA adapter per language   pairing::FastLoop   ◄── this crate
 aligner: PyTorch, mDeBERTa + adapter               │  fills words an edit changed
        │                                           │  keeps pinned links verbatim
        └─► <text>.word-alignment ──► pin() ────────┤
     team vets (…word-alignment-vetted) ─► pin() ───┘
                                                    ▼
                                          the check (renderings, names)
```

The trained aligner is far stronger than anything that runs here (11.4 AER on
the English ULB against Model 2's 30.8), so this crate never replaces its links.
It keeps a project usable between server passes: a verse typed or edited this
minute has links now, and the next server pass upgrades them.

## Choices

| | Choice | Why |
|---|---|---|
| Target words | `words/1` from `mise`, case-folded | One versioned splitter for the editor, sous and alignment; verse hashes depend on it |
| Source words | Opaque lemma ids + a content flag | The source pack (`recipe`) owns what a token is; MACULA tokens, Hebrew split into morphemes |
| Start | Pinned links, else the server pass, else Model 2 | The HMM is only as good as its start; re-deriving a strong pass loses 4–11 AER |
| Recipe | `Opts::default()`: the HMM with fertility and annealing from Model 2's gdfa links, union fills. `Opts::model2_posterior()` keeps the earlier one | After 100 saves, AER BSB 32.5 against 35.5, IRVHin 42.9 against 46.9, Muong 29.2 against 41.4; RV09 27.4 against 25.4. A save costs 2.9–3.6 ms instead of 2.1–2.7 (lab finding 69) |
| Model 2's start | Grow-diag-final-and of each direction's best; `model2_posterior`: posterior ≥ 0.1 | gdfa keeps one-to-many renderings the posterior start drops; with fertility and annealing it beats eflomal on three unseen Luke texts (33.2 against 34.1) |
| Fill | Union of each direction's best, confidence the larger of the two posteriors; `model2_posterior`: links at forward × reverse ≥ 0.1 | Beats Model 2 from the same start; fills edited words within 1.3–3.1 AER of the server pass. The product would put 54% of union links under 0.7 and 49% under coverage's 0.5; the larger posterior, 14% and 4% (13 NT texts) |
| Entry points | `FastLoop` (over `HmmState`) for the kitchen; `hmm::cold` + `sym` for a one-off or batch run | The state is kept current save by save; the cold run trains once, 4 passes, and gives each direction's links for any symmetrisation |
| Cold aligner | `hmm::cold`: Model 2's gdfa links, the HMM with fertility and annealing, 4 passes; `.union` carries the fills' confidence | Equals the lab's `hmm-cold` file for file once both use this crate's Model 2 and maths; against the lab's libm build, 99.97–100% of links and the same AER to 0.1 on 28 texts. 17–20 s an NT on one core |
| Symmetrisation | `sym`: union, intersect, grow-diag-final-and as atools runs them | Byte-identical to atools on 84 of 84 lab files |
| State | Each verse's share sparse (its entries, rows and jump buckets) | 192 MB an NT with fertility (was 2.4 GB with a dense row-total vector per verse); updates stay exact |
| New words | Grow the vocabulary; under VB every row total re-reads | The cold rebuild counts them too; after 100 saves of 5 new words, 94–99% of links equal a cold rebuild and the edited verses score 0.6–1.7 AER better than it |
| Per save | Subtract the verse's counts, add the new ones, relink only new words | 1.65 ms mean, 5.48 ms max; untouched and pinned links never move |
| Drift | `edits_since_build`; the host rebuilds | After 200 saves 95% of links equal a cold rebuild (88.6% on edited verses) |
| Determinism | Own `exp`, `ln`, `pow`, `digamma`; no sum in hash-map order | Native and wasm32 give the same links (digests `c7a14fe2e1e88223`, `Opts::model2_posterior` `8c705b5d92427ad0`; the cold aligner's five files on RV09 and Muong); equality is on links, never floats |
| Boundary | Plain Rust; depends on `mise` and `rustc-hash` only | galley's wasm wraps it, as it wraps onion; no wasm-bindgen here |
| Check | Findings v2 at the lab's recommended setting, typed `CheckOpts` | Equals `findings_v2.py` row for row on three NT draft histories and two OT ones (stems only: the lab has no OT segmentation) × three aligners (`examples/parity_v2.rs`) |
| Lemma keys | recipe's `Lemma::group`: Greek ids sharing an NFC lemma share one; each Hebrew id is its own | Old Strong's numbers split Greek inflected forms (εἰμί 17 ways); a pointed Hebrew lemma is several homonyms (הוּא is the his/my/your/their suffixes). Keyed so, 97–98% of NT and 91–98% of OT (kind, verse) findings are shared with the lab's keying |
| Coverage | Per verse, content words linked at p ≥ 0.5; verses with no link first, then ascending | Verses the zero-shot aligner linked nothing in were rewritten 2.5–30× more often; the cut is the caller's. Equals `verse_alert.py` on all 15 runs |
| Priors | Gateway lacks and other translations' lacks are inputs | They come from other texts; the host computes them once per gateway and set |
| Names | Lemmas the host marks: recipe's `name` or `gentilic` (proper nouns, NT Louw–Nida 93, OT gentilics) | The NT's names now equal the lab's (575 and 583 lemmas on two drafts); the OT adds MACULA's gentilics (221 lemmas on Itzá) |
| Stems | The v1 crate's Model 1 letter windows | Equal to the lab's stems on every lemma |
| Pieces | Own Unigram ∪ alignment-learned affixes, in letters with their marks | HF `tokenizers` builds for wasm32 but trains in hash-map order on libm's `ln`; ours runs its algorithm in order and equals the lab's pieces on every word. One Unigram piece per 8 word types: of 0.06–0.33 it finds the most later-filled missing renderings on four drafts (`examples/segment_sweep.rs`) |
| Not here | The trained aligner, training, packs | Server code and `alignpack` |

Measured against the lab's aligner on the Reina-Valera 1909 (7,938 verses):
Model 2 and HMM links identical on every verse (AER 27.89 and 25.25 both). The
check takes 0.1–0.2 s on a New Testament; training Unigram 0.5–3.7 s. The
check, stems and pieces have their own native = wasm digest (`5e73797699168b9e`).

## Licences

Code MIT. The source pack and gloss data it may later read are separate assets
with their own licences (MACULA CC BY 4.0, TIPNR CC BY 4.0); nothing here bundles
them.
