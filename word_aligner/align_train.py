"""Train the binary word aligner in PyTorch: a full fine-tune or a LoRA adapter.

Written from docs/word-aligner-spec.md and our Rust trainer (aligner/src/train.rs,
aligner/src/lora.rs), never from BinaryAlign's code (CC BY-NC-ND). The output is
read by our candle `aligner-apply` unchanged:

    full fine-tune  <out>/model.safetensors   every deberta.* weight + classifier.*
                    <out>/config.json         the base's, vocab_size and architectures set
                    <out>/tokenizer files     copied from --tokenizer
    LoRA            <out>/adapter.safetensors <linear>.lora_A [r, in], <linear>.lora_B
                                              [out, r] per adapted linear, + classifier.*
                    <out>/adapter.json        base dir, sha256 of its model.safetensors,
                                              rank, alpha, targets

Method (the spec's "Training"): one example per source word and direction,
    [CLS] s0 .. [WORD_SEP] si [WORD_SEP] .. sn [SEP] t0 .. tm [SEP]   cut to 512
labels 1/0 on target subwords, ignored elsewhere; both directions shuffled
together; masked BCE averaged over labelled positions; AdamW (no decay on biases
and LayerNorm), linear warmup over --warmup of the updates then linear decay to 0;
global gradient-norm clip. LoRA freezes the base and trains A, B and the head;
the update is x (W + (alpha/r) B A)^T, A ~ N(0, 1/in), B = 0.

usage:
  python -I word_aligner/align_train.py BASE --data data/ba/fs-d43-te-glt-200 --out runs/pt-x \
      [--tokenizer DIR] [--epochs 1] [--lr 2e-5] [--batch 8] [--fp16] \
      [--lora-rank 16 --lora-alpha 16 --lora-targets attention-ffn]
"""
import argparse, hashlib, json, math, os, random, shutil, sys, time

import torch
from safetensors.torch import load_file, save_file
from tokenizers import Tokenizer
from transformers import DebertaV2Config, DebertaV2Model

# Encoders other than mDeBERTa (lab trials): the attribute their weights sit under.
# deberta-v2 keeps its own path below, unchanged.
PREFIX = {"bert": "bert", "modernbert": "model", "xlm-roberta": "roberta"}

MAX_LEN = 512
WORD_SEP = " [WORD_SEP] "
TOKENIZER_FILES = ["tokenizer.json", "spm.model", "added_tokens.json", "special_tokens_map.json", "tokenizer_config.json"]
ATTENTION = ["attention.self.query_proj", "attention.self.key_proj", "attention.self.value_proj", "attention.output.dense"]
FFN = ["intermediate.dense", "output.dense"]


# ------------------------------------------------------------------ data

def parse_gold(line):
    """talp line -> (sure, possible, ignore cells, ignore source words, ignore target words)."""
    sure, poss, icell, isrc, itgt = set(), set(), set(), set(), set()
    for tok in line.split():
        if "-" in tok:
            a, b = tok.split("-")
            sure.add((int(a), int(b)))
        elif "p" in tok:
            a, b = tok.split("p")
            poss.add((int(a), int(b)))
        elif "x" in tok:
            a, b = tok.split("x")
            if a and b:
                icell.add((int(a), int(b)))
            elif a:
                isrc.add(int(a))
            elif b:
                itgt.add(int(b))
            else:
                raise ValueError(f"bad gold item {tok!r}")
        else:
            raise ValueError(f"bad gold item {tok!r}")
    return sure, poss, icell, isrc, itgt


def label(gold, i, j, drop_possible):
    sure, poss, icell, isrc, itgt = gold
    if i in isrc or j in itgt or (i, j) in icell:
        return None
    return 1.0 if (i, j) in sure or (not drop_possible and (i, j) in poss) else 0.0


def words(tok, line):
    return [tok.encode(w, add_special_tokens=False).ids for w in line.split()]


def load_verses(tok, stem, limit):
    rd = lambda ext: open(f"{stem}.{ext}", encoding="utf-8").read().split("\n")
    src, tgt, talp = rd("src"), rd("tgt"), rd("talp")
    for xs in (src, tgt, talp):
        if xs and xs[-1] == "":
            xs.pop()
    if not (len(src) == len(tgt) == len(talp)):
        sys.exit(f"{stem}: {len(src)} src, {len(tgt)} tgt, {len(talp)} talp lines")
    n = min(limit or len(src), len(src))
    return [(words(tok, src[k]), words(tok, tgt[k]), parse_gold(talp[k])) for k in range(n)]


def all_tags(verses):
    tags = []
    for v, (s, t, _) in enumerate(verses):
        if not s or not t:
            continue
        for rev in (False, True):
            tags += [(v, rev, i) for i in range(len(t if rev else s))]
    return tags


def example(sp, a, b, i):
    """ids and, per position, the word of `b` it belongs to (None elsewhere)."""
    cls, sep, wsep = sp
    ids = [cls]
    for k, w in enumerate(a):
        if k == i:
            ids.append(wsep)
        ids += w
        if k == i:
            ids.append(wsep)
    ids.append(sep)
    word_of = [None] * len(ids)
    for j, w in enumerate(b):
        ids += w
        word_of += [j] * len(w)
    ids.append(sep)
    word_of.append(None)
    return ids[:MAX_LEN], word_of[:MAX_LEN]


def labelled(sp, verses, tag, drop_possible):
    v, rev, i = tag
    s, t, gold = verses[v]
    a, b = (t, s) if rev else (s, t)
    ids, word_of = example(sp, a, b, i)
    y, w = [0.0] * len(ids), [0.0] * len(ids)
    for pos, j in enumerate(word_of):
        if j is None:
            continue
        lab = label(gold, j, i, drop_possible) if rev else label(gold, i, j, drop_possible)
        if lab is not None:
            y[pos], w[pos] = lab, 1.0
    return ids, y, w


def collate(rows, device):
    n = max(len(r[0]) for r in rows)
    ids = torch.zeros((len(rows), n), dtype=torch.long)
    mask = torch.zeros((len(rows), n), dtype=torch.long)
    y = torch.zeros((len(rows), n))
    w = torch.zeros((len(rows), n))
    for k, (a, b, c) in enumerate(rows):
        ids[k, :len(a)] = torch.tensor(a)
        mask[k, :len(a)] = 1
        y[k, :len(b)] = torch.tensor(b)
        w[k, :len(c)] = torch.tensor(c)
    return ids.to(device), mask.to(device), y.to(device), w.to(device)


# ------------------------------------------------------------------ model

class LoRALinear(torch.nn.Module):
    """A frozen linear plus a trainable low-rank update scaled by alpha / rank."""

    def __init__(self, base, rank, alpha):
        super().__init__()
        self.base = base
        for p in base.parameters():
            p.requires_grad_(False)
        self.scale = alpha / rank
        self.lora_A = torch.nn.Parameter(torch.randn(rank, base.in_features) / math.sqrt(base.in_features))
        self.lora_B = torch.nn.Parameter(torch.zeros(base.out_features, rank))

    def forward(self, x):
        return self.base(x) + (x @ self.lora_A.t() @ self.lora_B.t()) * self.scale


class Aligner(torch.nn.Module):
    def __init__(self, cfg):
        super().__init__()
        self.deberta = DebertaV2Model(cfg)
        p = cfg.classifier_dropout if getattr(cfg, "classifier_dropout", None) is not None else cfg.hidden_dropout_prob
        self.dropout = torch.nn.Dropout(p)
        self.classifier = torch.nn.Linear(cfg.hidden_size, 1)

    def forward(self, ids, mask):
        h = self.deberta(input_ids=ids, attention_mask=mask).last_hidden_state
        return self.classifier(self.dropout(h)).squeeze(-1)


class EncoderAligner(torch.nn.Module):
    """Aligner over any transformers encoder; weights under PREFIX[model_type]."""

    def __init__(self, cfg, prefix):
        super().__init__()
        from transformers import AutoModel
        self.prefix = prefix
        setattr(self, prefix, AutoModel.from_config(cfg))
        p = getattr(cfg, "classifier_dropout", None)
        p = p if p is not None else getattr(cfg, "hidden_dropout_prob", 0.0)
        self.dropout = torch.nn.Dropout(p)
        self.classifier = torch.nn.Linear(cfg.hidden_size, 1)

    def forward(self, ids, mask):
        h = getattr(self, self.prefix)(input_ids=ids, attention_mask=mask).last_hidden_state
        return self.classifier(self.dropout(h)).squeeze(-1)


def special_ids(tok):
    """[CLS], [SEP] and [WORD_SEP] ids. mDeBERTa names [CLS]/[SEP]; another
    encoder's are the first and last ids its post-processor wraps a text in."""
    sp = tuple(tok.token_to_id(t) for t in ("[CLS]", "[SEP]", WORD_SEP))
    if None in sp[:2]:
        ids = tok.encode("a", add_special_tokens=True).ids
        sp = (ids[0], ids[-1], tok.token_to_id(WORD_SEP))
    if None in sp:
        sys.exit(f"tokenizer lacks [CLS]/[SEP] or {WORD_SEP!r}")
    return sp


def read_weights(base):
    st = os.path.join(base, "model.safetensors")
    return load_file(st) if os.path.exists(st) else torch.load(os.path.join(base, "pytorch_model.bin"), map_location="cpu")


def load_encoder(base, raw, vocab, seed):
    """Another encoder: its config through AutoConfig, weights under PREFIX, the
    embedding table cut or grown (N(0, 0.02), seeded) to the tokenizer's vocab."""
    from transformers import AutoConfig
    prefix = PREFIX[raw["model_type"]]
    cfg = AutoConfig.from_pretrained(base)
    t = read_weights(base)
    emb_key = next(k for k in t if k.startswith(prefix + ".embeddings.") and t[k].dim() == 2
                   and t[k].shape[0] == cfg.vocab_size)
    g = torch.Generator().manual_seed(seed)
    emb = t[emb_key]
    if emb.shape[0] >= vocab:
        emb = emb[:vocab]
    else:
        emb = torch.cat([emb, torch.randn(vocab - emb.shape[0], emb.shape[1], generator=g) * 0.02])
    t[emb_key] = emb
    cfg.vocab_size = vocab
    if "classifier.weight" not in t:
        t["classifier.weight"] = torch.randn(1, cfg.hidden_size, generator=g) * 0.02
        t["classifier.bias"] = torch.zeros(1)
    m = EncoderAligner(cfg, prefix)
    keep = {k: v.float() for k, v in t.items() if k.startswith(prefix + ".") or k.startswith("classifier.")}
    missing, _ = m.load_state_dict(keep, strict=False)
    # the pooler is unused (the head reads every token), and BinaryAlign's checkpoints drop it
    missing = [k for k in missing if not k.endswith("position_ids") and ".pooler." not in k]
    if missing:
        sys.exit(f"weights lack {missing[:5]}")
    return m, raw, cfg


def load_model(base, vocab, seed, lora):
    raw = json.load(open(os.path.join(base, "config.json")))
    if raw.get("model_type") != "deberta-v2":
        if lora:
            sys.exit("LoRA is wired for mDeBERTa only")
        return load_encoder(base, raw, vocab, seed)
    cfg = DebertaV2Config(**{k: v for k, v in raw.items() if k not in ("architectures", "_name_or_path")})
    st = os.path.join(base, "model.safetensors")
    t = load_file(st) if os.path.exists(st) else torch.load(os.path.join(base, "pytorch_model.bin"), map_location="cpu")
    g = torch.Generator().manual_seed(seed)
    emb = t["deberta.embeddings.word_embeddings.weight"]
    if emb.shape[0] >= vocab:
        emb = emb[:vocab]
    else:
        emb = torch.cat([emb, torch.randn(vocab - emb.shape[0], emb.shape[1], generator=g) * 0.02])
    t["deberta.embeddings.word_embeddings.weight"] = emb
    cfg.vocab_size = vocab
    if "classifier.weight" not in t:
        t["classifier.weight"] = torch.randn(1, cfg.hidden_size, generator=g) * 0.02
        t["classifier.bias"] = torch.zeros(1)
    m = Aligner(cfg)
    missing, unexpected = m.load_state_dict({k: v.float() for k, v in t.items()}, strict=False)
    missing = [k for k in missing if not k.endswith("position_ids")]
    if missing:
        sys.exit(f"weights lack {missing[:5]}")
    if lora:
        rank, alpha, targets = lora
        for p in m.parameters():
            p.requires_grad_(False)
        for layer in m.deberta.encoder.layer:
            for name in targets:
                parent, attr = layer, name.split(".")
                for a in attr[:-1]:
                    parent = getattr(parent, a)
                setattr(parent, attr[-1], LoRALinear(getattr(parent, attr[-1]), rank, alpha))
        for p in m.classifier.parameters():
            p.requires_grad_(True)
    return m, raw, cfg


def decays(name):
    return not (name.endswith(".bias") or "LayerNorm" in name)


def lr_factor(step, warmup, total):
    if step < warmup:
        return step / max(warmup, 1)
    return max((total - min(step, total)) / max(total - warmup, 1), 0.0)


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 20), b""):
            h.update(b)
    return h.hexdigest()


def save(m, raw, cfg, args, lora):
    os.makedirs(args.out, exist_ok=True)
    sd = m.state_dict()
    if lora:
        out = {}
        for k, v in sd.items():
            if k.endswith(".lora_A") or k.endswith(".lora_B"):
                out["deberta." + k if not k.startswith("deberta.") else k] = v
        out["classifier.weight"], out["classifier.bias"] = sd["classifier.weight"], sd["classifier.bias"]
        # LoRALinear nests the frozen linear as `.base`; names stay <linear>.lora_A
        out = {k.replace(".base.", "."): v.float().contiguous().cpu() for k, v in out.items()}
        save_file(out, os.path.join(args.out, "adapter.safetensors"))
        rank, alpha, targets = lora
        meta = {"base": os.path.realpath(args.base), "base_sha256": sha256(os.path.join(args.base, "model.safetensors")),
                "rank": rank, "alpha": alpha, "targets": targets}
        json.dump(meta, open(os.path.join(args.out, "adapter.json"), "w"), indent=2)
        return os.path.getsize(os.path.join(args.out, "adapter.safetensors"))
    prefix = getattr(m, "prefix", "deberta")
    out = {k: v.float().contiguous().cpu() for k, v in sd.items()
           if not k.endswith("position_ids") and (k.startswith(prefix + ".") or k.startswith("classifier."))}
    save_file(out, os.path.join(args.out, "model.safetensors"))
    c = dict(raw)
    c["vocab_size"] = cfg.vocab_size
    c["architectures"] = ["DebertaForBinaryTokenClassification" if prefix == "deberta" else "EncoderForBinaryTokenClassification"]
    json.dump(c, open(os.path.join(args.out, "config.json"), "w"), indent=2)
    for f in TOKENIZER_FILES:
        p = os.path.join(args.tokenizer, f)
        if os.path.exists(p):
            shutil.copy(p, os.path.join(args.out, f))
    return os.path.getsize(os.path.join(args.out, "model.safetensors"))


# ------------------------------------------------------------------ main

def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("base")
    ap.add_argument("--tokenizer", help="dir with tokenizer.json holding [WORD_SEP] (default: base)")
    ap.add_argument("--data", action="append", required=True, help="stem: reads .src .tgt .talp; repeatable")
    ap.add_argument("--out", required=True)
    ap.add_argument("--epochs", type=int, default=1)
    ap.add_argument("--lr", type=float, default=2e-5)
    ap.add_argument("--weight-decay", type=float, default=0.01)
    ap.add_argument("--warmup", type=float, default=0.1)
    ap.add_argument("--batch", type=int, default=8)
    ap.add_argument("--max-grad-norm", type=float, default=1.0)
    ap.add_argument("--keep-possible", action="store_true")
    ap.add_argument("--seed", type=int, default=42)
    ap.add_argument("--limit", type=int)
    ap.add_argument("--max-steps", type=int)
    ap.add_argument("--device", default="cuda" if torch.cuda.is_available() else "cpu")
    ap.add_argument("--fp16", action="store_true", help="mixed precision (CUDA)")
    ap.add_argument("--log-every", type=int, default=100)
    ap.add_argument("--save-every-epoch", action="store_true", help="also save <out>/epoch-N after each epoch but the last")
    ap.add_argument("--lora-rank", type=int)
    ap.add_argument("--lora-alpha", type=float, default=16.0)
    ap.add_argument("--lora-targets", choices=["attention", "attention-ffn"], default="attention")
    args = ap.parse_args()
    args.tokenizer = args.tokenizer or args.base
    random.seed(args.seed)
    torch.manual_seed(args.seed)
    dev = torch.device(args.device)

    tok = Tokenizer.from_file(os.path.join(args.tokenizer, "tokenizer.json"))
    sp = special_ids(tok)
    vocab = tok.get_vocab_size(with_added_tokens=True)
    lora = None
    if args.lora_rank:
        lora = (args.lora_rank, args.lora_alpha, ATTENTION + (FFN if args.lora_targets == "attention-ffn" else []))
    t0 = time.time()
    m, raw, cfg = load_model(args.base, vocab, args.seed, lora)
    m.to(dev).train()
    trained = [(n, p) for n, p in m.named_parameters() if p.requires_grad]
    print(f"loaded {sum(p.numel() for p in m.parameters())} parameters "
          f"({sum(p.numel() for _, p in trained)} trained), vocab {vocab}, in {time.time() - t0:.1f}s", file=sys.stderr)

    verses = [v for stem in args.data for v in load_verses(tok, stem, args.limit)]
    tags = all_tags(verses)
    drop_possible = not args.keep_possible
    per_epoch = math.ceil(len(tags) / args.batch)
    total = per_epoch * args.epochs
    warmup = math.ceil(total * args.warmup)
    stop = min(args.max_steps or total, total)
    print(f"{len(verses)} verses, {len(tags)} examples per epoch; {total} updates ({warmup} warmup)", file=sys.stderr)

    groups = [{"params": [p for n, p in trained if decays(n)], "weight_decay": args.weight_decay},
              {"params": [p for n, p in trained if not decays(n)], "weight_decay": 0.0}]
    opt = torch.optim.AdamW(groups, lr=args.lr, betas=(0.9, 0.999), eps=1e-8)
    sched = torch.optim.lr_scheduler.LambdaLR(opt, lambda s: lr_factor(s, warmup, total))
    scaler = torch.cuda.amp.GradScaler(enabled=args.fp16)
    params = [p for _, p in trained]

    step, start = 0, time.time()
    win, win_n = 0.0, 0
    for epoch in range(args.epochs):
        order = tags[:]
        random.shuffle(order)
        for b0 in range(0, len(order), args.batch):
            if step >= stop:
                break
            rows = [labelled(sp, verses, t, drop_possible) for t in order[b0:b0 + args.batch]]
            ids, mask, y, w = collate(rows, dev)
            with torch.autocast(device_type=dev.type, dtype=torch.float16, enabled=args.fp16):
                logits = m(ids, mask)
            per = torch.nn.functional.binary_cross_entropy_with_logits(logits.float(), y, reduction="none")
            loss = (per * w).sum() / w.sum().clamp(min=1.0)
            opt.zero_grad(set_to_none=True)
            scaler.scale(loss).backward()
            scaler.unscale_(opt)
            gnorm = torch.nn.utils.clip_grad_norm_(params, args.max_grad_norm if args.max_grad_norm > 0 else float("inf"))
            scaler.step(opt)
            scaler.update()
            sched.step()
            step += 1
            win += loss.item()
            win_n += 1
            if step % args.log_every == 0 or step == stop:
                print(f"epoch {epoch} step {step}/{stop} loss {win / win_n:.4f} lr {sched.get_last_lr()[0]:.2e} "
                      f"gnorm {gnorm:.2f} elapsed {time.time() - start:.0f}s", file=sys.stderr)
                win, win_n = 0.0, 0
        if args.save_every_epoch and epoch + 1 < args.epochs and step < stop:
            final, args.out = args.out, os.path.join(args.out, f"epoch-{epoch + 1}")
            m.eval()
            save(m, raw, cfg, args, lora)
            m.train()
            args.out = final
            print(f"saved epoch {epoch + 1} -> {os.path.join(final, f'epoch-{epoch + 1}')}", file=sys.stderr)
    secs = time.time() - start
    print(f"trained {step} updates in {secs:.0f}s: {step * args.batch / secs:.1f} examples/s", file=sys.stderr)
    m.eval()
    size = save(m.cpu(), raw, cfg, args, lora)
    print(f"{'adapter' if lora else 'model'}.safetensors {size / 1e6:.1f} MB -> {args.out}", file=sys.stderr)


if __name__ == "__main__":
    main()
