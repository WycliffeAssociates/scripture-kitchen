# The aligner job: vetted links in, adapter and pack out

One stateless job. It owns no storage and keeps nothing between runs, so it can run
on the lab's A6000, behind a queue that polls R2, or on a serverless GPU (RunPod and
the like) without change. Whatever schedules it (nightly, every N vetted verses, a
button) is outside the job and still undecided (to-do #12).

```text
              ┌──────────────────────────── job ────────────────────────────┐
request.json ─┤ 1 train    align_train.py  (PyTorch)   → adapter/           │
verses.*     ─┤ 2 align    align_apply.py  (PyTorch)      → links.align     ├─→ result.json
base model   ─┤ 3 pack     pairing-pack-build (Rust)   → <text>.word-alignment │   adapter/
              └─────────────────────────────────────────────────────────────┘   <text>.word-alignment
```

Step 1 is skipped when the request has no vetted links (a cold pass with an existing
adapter, or the base alone). Step 2 aligns only the verses listed in `align`, so a
retrain re-runs stale and unvetted verses, never vetted ones.

## Input

`request.json`:

| field | meaning |
|---|---|
| `job_id` | opaque, echoed back |
| `base` | base model id (`d43multi@<sha256 of model.safetensors>`); the job refuses a mismatch |
| `adapter_in` | optional: the language's current adapter, to align with when not retraining |
| `train` | optional: `{ "rank": 16, "alpha": 16, "targets": "attention-ffn", "lr": 5e-4, "epochs": null }`; `epochs: null` = about 1,000 updates, at least one epoch |
| `align` | verse keys to align (`MAT 1:1` …), or `"all"` |
| `words` | the target splitter version, `words/1`; the job refuses another |
| `versification` | the scheme the keys are in (canon name) |

`verses.keys`, `verses.src`, `verses.tgt`, `verses.talp`: one verse per line, the
lab's format. `src` is the source tokens in recipe-pack order (the pack names each by its
MACULA id from the recipe pack, so a verse's count must match recipe's), `tgt` the target
words under words/1 joined by spaces, `talp` the vetted links (`i-j`, `ixj` for a
vetted "no link"; empty for unvetted verses).

## Output

`result.json`: `job_id`, `base`, the adapter's sha256, `model_version` (base sha +
adapter sha), counts (verses trained, verses aligned, links), timings, and the
software versions (torch, the workspace's git sha for this job and pairing-pack).

`adapter/` (`adapter.safetensors`, `adapter.json`, 2–11 MB) and `<text>.word-alignment`, the
pack for the aligned verses, stamped with `model_version`. Vetted links are never in
it; they stay in the project's overlay, which wins on read.

## Running it

In the container (`word_aligner/build-image.sh` stages the context and builds
`pairing-aligner-job`; the base is mounted, not baked in):

```text
docker run --rm --gpus all --user $(id -u):$(id -g) -v /path/to/d43multi:/model:ro -v $PWD/job:/job pairing-aligner-job /job
```

`run_job.py` is the entrypoint: it refuses a base whose sha256 or a `words` that
doesn't match, trains on the verses whose `talp` is not empty, names the links file
`<model_version>.align` so the pack records it, and writes `out/result.json`,
`out/adapter/` and `out/<versification>.word-alignment`. Measured on the A6000 natively
(32 vetted Telugu verses, 100 aligned): train 128 s, align 12.6 s; AER on the 100
went 37.7 (base) → 33.4, against 33.1 for the lab's candle-trained 32-verse adapter. In the container (torch 2.5.1+cu124): train 141 s, align 23.5 s, AER 32.6; the image is 7.9 GB. With PyTorch inference in place of candle's (same job, same container): the adapter is byte-identical, 1,269 of the 1,270 links are the same, align 14.9 s.

Target words: pairing-pack splits with mise's words/1 and stamps it as the pack's
`words_target`, the same rule the job requires of the request.

By hand, the three steps are:

```text
python -I word_aligner/align_train.py BASE --data job/verses --out job/adapter \
    --lora-rank 16 --lora-targets attention-ffn --lr 5e-4
python -I word_aligner/align_apply.py BASE job/align --adapter job/adapter --device cuda --dtype f16 --out job/links.align
pairing-pack-build job/align job/links.align job/out.alpk target/recipe/nt.recipe target/recipe/ot.recipe
```

A container needs: CUDA 12 runtime, Python with torch, transformers, tokenizers,
safetensors (requirements.txt), and the two Rust binaries built with
`--features cuda`. The base model (1.1 GB) is mounted or baked into the image; the
job checks its sha256.

Costs measured on the A6000 for 200 vetted verses: full fine-tune 96 s (fp16) /
103 s (fp32) in PyTorch against candle's 178 s. Quality against candle's trainer, same
recipes and eval sets: a full fine-tune of otnt on 200 te-glt verses scores AER 15.2 on te-glt's
777 held-out verses (candle 15.2); otnt + LoRA r8 at 5e-4 on 200 te-irv verses scores 18.7 on
te-irv's 1,892 (candle 19.5). Scores in the pairing lab's `data/derived/*.eval-score-pt-*.md`, logs
`logs/pt-fs-d43-te-glt-200.log` and `logs/pt-lora.log` there. PyTorch is the trainer;
candle's trainer and inference are removed (README).

PyTorch inference (`word_aligner/align_apply.py`, 2026-12-09) takes aligner-apply's inputs,
batching and `.align` output, with `--adapter` merged at load. Parity, f16, `lab score
--books MRK,ROM,HEB,1JN,REV`: te-glt full fine-tune AER 15.2 = 15.2 (99.88% of links shared
with candle's, 758 of 777 verses identical), te-irv otnt + r8 adapter 18.7 = 18.7 (99.77%,
1,828 of 1,892); the rest is f16 rounding near the 0.5 threshold. Speed on the A6000, te-irv
1,892 verses, f16, GPU otherwise idle: PyTorch 41.4 verses/s (45.7 s) against candle's 29.3
(64.1 s), and 41.7 against 29.8 on te-glt without an adapter. Load (model + adapter merge +
sha256): 7.6 s in PyTorch, about 9 s in candle. Batch budget barely matters (16k-64k padded
tokens: 40.8-42.5 verses/s); torch.compile fails on torch 2.1's DeBERTa with dynamic shapes.
A New Testament (7,957 verses) aligns in about 3.2 minutes. Aligning a New Testament: about 4 minutes in f16.
