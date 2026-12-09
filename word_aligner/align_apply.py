"""Apply the binary word aligner in PyTorch: the same inputs and `.align` output as
candle's `aligner-apply` (aligner/src/bin/aligner-apply.rs, aligner/src/lib.rs).

For every verse and both directions, one example per word of the side being
asked about (align_train.example: the word marked with [WORD_SEP], the other
side after [SEP]); a word pair's probability in one direction is the max of the
sigmoid over the other side's subwords, and a link is kept when
`(P_fwd(i,j) + P_rev(j,i)) / 2 > threshold`. Lines are `i-j:p` with p to four
places, as candle writes them. Examples are batched as candle batches them:
`--chunk` verses at a time, sorted longest first, at most `--batch-tokens`
padded tokens a forward pass.

`--adapter DIR` merges a LoRA adapter (align_train's or aligner-train's
adapter.safetensors + adapter.json) into the base at load, `W += (alpha/r) B A`
in f32, and takes the adapter's head, after checking the base's sha256.

usage:
  python -I word_aligner/align_apply.py MODEL STEM [--adapter DIR] [--out FILE]
      [--dtype f16|f32] [--batch-tokens 32768] [--chunk 256] [--threshold 0.5]
"""
import argparse, json, os, sys, time

import numpy as np
import torch
from safetensors.torch import load_file
from tokenizers import Tokenizer
from transformers import DebertaV2Config

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from align_train import Aligner, example, load_encoder, sha256, special_ids, words  # noqa: E402


def load(model_dir, adapter, device, dtype):
    raw = json.load(open(os.path.join(model_dir, "config.json")))
    if raw.get("model_type") != "deberta-v2":
        if adapter:
            sys.exit("adapters are wired for mDeBERTa only")
        tok = Tokenizer.from_file(os.path.join(model_dir, "tokenizer.json"))
        m, _, _ = load_encoder(model_dir, raw, raw["vocab_size"], 0)
        m.eval().to(device)
        if dtype == "f16":
            m.half()
        return m, tok, special_ids(tok)
    cfg = DebertaV2Config(**{k: v for k, v in raw.items() if k not in ("architectures", "_name_or_path")})
    t = load_file(os.path.join(model_dir, "model.safetensors"))
    if adapter:
        meta = json.load(open(os.path.join(adapter, "adapter.json")))
        got = sha256(os.path.join(model_dir, "model.safetensors"))
        if got != meta["base_sha256"]:
            sys.exit(f"adapter was trained on {meta['base']} (sha256 {meta['base_sha256']}), "
                     f"but {model_dir} has sha256 {got}")
        a = load_file(os.path.join(adapter, "adapter.safetensors"))
        scale = meta["alpha"] / meta["rank"]
        for layer in range(cfg.num_hidden_layers):
            for m in meta["targets"]:
                lin = f"deberta.encoder.layer.{layer}.{m}"
                w = t[f"{lin}.weight"].float()
                t[f"{lin}.weight"] = w + (a[f"{lin}.lora_B"].float() @ a[f"{lin}.lora_A"].float()) * scale
        for n in ("classifier.weight", "classifier.bias"):
            t[n] = a[n]
    cfg.vocab_size = t["deberta.embeddings.word_embeddings.weight"].shape[0]
    m = Aligner(cfg)
    missing, _ = m.load_state_dict({k: v.float() for k, v in t.items()}, strict=False)
    missing = [k for k in missing if not k.endswith("position_ids")]
    if missing:
        sys.exit(f"weights lack {missing[:5]}")
    m.eval().to(device)
    if dtype == "f16":
        m.half()
    tok = Tokenizer.from_file(os.path.join(model_dir, "tokenizer.json"))
    return m, tok, special_ids(tok)


def plan_batches(lens, max_tokens):
    """lib.rs plan_batches: longest first, each batch at most max_tokens padded tokens."""
    order = sorted(range(len(lens)), key=lambda k: -lens[k])
    batches, cur, cur_max = [], [], 0
    for k in order:
        mx = max(cur_max, lens[k])
        if cur and (len(cur) + 1) * mx > max_tokens:
            batches.append(cur)
            cur, cur_max = [], 0
        cur_max = max(cur_max, lens[k])
        cur.append(k)
    if cur:
        batches.append(cur)
    return batches


@torch.inference_mode()
def probs(m, examples, max_tokens, device):
    """Sigmoid probabilities per position of each example, as float32 arrays."""
    lens = [len(ids) for ids, _ in examples]
    out = [None] * len(examples)
    for batch in plan_batches(lens, max_tokens):
        n = lens[batch[0]]
        ids = np.zeros((len(batch), n), dtype=np.int64)
        mask = np.zeros((len(batch), n), dtype=np.int64)
        for r, k in enumerate(batch):
            ids[r, :lens[k]] = examples[k][0]
            mask[r, :lens[k]] = 1
        ids = torch.from_numpy(ids).to(device, non_blocking=True)
        mask = torch.from_numpy(mask).to(device, non_blocking=True)
        p = torch.sigmoid(m(ids, mask).float()).cpu().numpy()
        for r, k in enumerate(batch):
            out[k] = p[r, :lens[k]]
    return out


def align_many(m, tok, sp, pairs, threshold, max_tokens, device):
    toks = [(words(tok, s), words(tok, t)) for s, t in pairs]
    examples, tags = [], []
    for v, (s, t) in enumerate(toks):
        if not s or not t:
            continue
        for rev, a, b in ((False, s, t), (True, t, s)):
            for i in range(len(a)):
                ids, word_of = example(sp, a, b, i)
                # positions of the other side's subwords, and their word
                pos = [k for k, j in enumerate(word_of) if j is not None]
                examples.append((ids, (np.array(pos, dtype=np.int64), np.array([word_of[k] for k in pos], dtype=np.int64))))
                tags.append((v, rev, i))
    ps = probs(m, examples, max_tokens, device)
    # fwd[v][i, j] and rev[v][j, i]: the max over the other side's subwords
    fwd = [np.zeros((len(s), len(t)), dtype=np.float32) for s, t in toks]
    rev = [np.zeros((len(t), len(s)), dtype=np.float32) for s, t in toks]
    for (_, (pos, word)), (v, r, i), p in zip(examples, tags, ps):
        np.maximum.at((rev if r else fwd)[v][i], word, p[pos])
    out = []
    for f, r in zip(fwd, rev):
        avg = (f + r.T) / np.float32(2)  # f32, as candle
        ii, jj = np.nonzero(avg > threshold)
        out.append([(int(i), int(j), float(avg[i, j])) for i, j in zip(ii, jj)])
    return out


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("model_dir")
    ap.add_argument("stem", help="reads <stem>.src and <stem>.tgt")
    ap.add_argument("--out")
    ap.add_argument("--adapter")
    ap.add_argument("--threshold", type=float, default=0.5)
    ap.add_argument("--limit", type=int)
    ap.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    ap.add_argument("--dtype", choices=["f32", "f16"], default="f32")
    ap.add_argument("--batch-tokens", type=int, default=32768)
    ap.add_argument("--chunk", type=int, default=256, help="verses per chunk")
    ap.add_argument("--compile", action="store_true", help="torch.compile the model (dynamic shapes)")
    args = ap.parse_args()
    dev = torch.device(args.device)
    t0 = time.time()
    m, tok, sp = load(args.model_dir, args.adapter, dev, args.dtype)
    if args.compile:
        m = torch.compile(m, dynamic=True)
    if dev.type == "cuda":
        torch.cuda.synchronize()
    print(f"loaded in {time.time() - t0:.1f}s", file=sys.stderr)
    rd = lambda ext: open(f"{args.stem}.{ext}", encoding="utf-8").read().split("\n")
    src, tgt = rd("src"), rd("tgt")
    for xs in (src, tgt):
        if xs and xs[-1] == "":
            xs.pop()
    if len(src) != len(tgt):
        sys.exit(f"{len(src)} src lines but {len(tgt)} tgt lines")
    n = min(args.limit or len(src), len(src))
    pairs = list(zip(src[:n], tgt[:n]))
    start = time.time()
    lines = []
    for c in range(0, n, max(args.chunk, 1)):
        for links in align_many(m, tok, sp, pairs[c:c + args.chunk], args.threshold, args.batch_tokens, dev):
            lines.append(" ".join(f"{i}-{j}:{p:.4f}" for i, j, p in links))
        print(f"{len(lines)}/{n} lines, {len(lines) / (time.time() - start):.2f} verses/s", file=sys.stderr)
    out = open(args.out, "w", encoding="utf-8") if args.out else sys.stdout
    for l in lines:
        out.write(l + "\n")
    out.flush()
    s = time.time() - start
    print(f"{n} lines in {s:.1f}s: {n / s:.2f} verses/s", file=sys.stderr)


if __name__ == "__main__":
    main()
