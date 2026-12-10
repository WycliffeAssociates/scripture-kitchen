"""The aligner job's entrypoint (JOB.md): vetted links in, adapter and pack out.

    python -I run_job.py JOB_DIR [--base /model] [--out JOB_DIR/out]

JOB_DIR holds request.json and verses.{keys,src,tgt,talp}. The base model is a
directory (config.json, model.safetensors, tokenizer files); the job refuses it
when its model.safetensors does not hash to the request's `base`. Standard
library only, so the container's Python needs nothing beyond requirements.txt.

Steps, each a subprocess so a failure names its step:
  1 train  align_train.py on the verses whose talp is not empty (skipped when
           there are none or the request has no `train`)
  2 align  align_apply.py on the `align` verses, with the new adapter, else
           adapter_in, else the base alone
  3 pack   pairing-pack-build, with the recipe packs (sources become MACULA
           ids); the links file is named <model_version>.align and
           the corpus prefix <versification>, which the pack records
"""
import argparse
import hashlib
import json
import math
import os
import shutil
import subprocess
import sys
import time

WORDS = "words/1"
HERE = os.path.dirname(os.path.abspath(__file__))
TRAIN = os.path.join(HERE, "align_train.py")
APPLY = os.path.join(HERE, "align_apply.py")
UPDATES = 1000  # epochs: null means about this many updates, at least one epoch


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for b in iter(lambda: f.read(1 << 24), b""):
            h.update(b)
    return h.hexdigest()


def lines(path):
    with open(path, encoding="utf-8") as f:
        xs = f.read().split("\n")
    return xs[:-1] if xs and xs[-1] == "" else xs


def write(path, xs):
    with open(path, "w", encoding="utf-8") as f:
        f.write("".join(x + "\n" for x in xs))


def run(step, cmd, timings):
    t0 = time.time()
    print(f"[{step}] " + " ".join(cmd), file=sys.stderr, flush=True)
    r = subprocess.run(cmd)
    timings[step] = round(time.time() - t0, 1)
    if r.returncode != 0:
        sys.exit(f"step {step} failed with exit code {r.returncode}")


def version(cmd):
    try:
        return subprocess.run(cmd, capture_output=True, text=True).stdout.strip()
    except OSError:
        return ""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("job")
    ap.add_argument("--base", default=os.environ.get("BASE_DIR", "/model"))
    ap.add_argument("--out")
    ap.add_argument("--recipe", default=os.environ.get("RECIPE_DIR", "/job-src/recipe"),
                    help="directory holding nt.recipe and ot.recipe")
    ap.add_argument("--device", default="cuda")
    a = ap.parse_args()
    job = a.job
    out = a.out or os.path.join(job, "out")
    work = os.path.join(job, "work")
    os.makedirs(out, exist_ok=True)
    os.makedirs(work, exist_ok=True)
    req = json.load(open(os.path.join(job, "request.json"), encoding="utf-8"))

    # refusals before any work
    if req.get("words") != WORDS:
        sys.exit(f"words {req.get('words')!r}: this job splits target words with {WORDS} only")
    base_id, _, want = req["base"].partition("@")
    have = sha256(os.path.join(a.base, "model.safetensors"))
    if have != want:
        sys.exit(f"base {req['base']}: the mounted model.safetensors is sha256 {have}")
    keys, src, tgt, talp = (lines(os.path.join(job, f"verses.{x}")) for x in ("keys", "src", "tgt", "talp"))
    if not (len(keys) == len(src) == len(tgt) == len(talp)):
        sys.exit(f"verses: {len(keys)} keys, {len(src)} src, {len(tgt)} tgt, {len(talp)} talp lines")
    timings = {}

    # 1 train on the vetted verses only (an empty talp line is unvetted, not "no links")
    vetted = [i for i, t in enumerate(talp) if t.strip()]
    adapter = req.get("adapter_in")
    if req.get("train") and vetted:
        tr = req["train"]
        stem = os.path.join(work, "train")
        write(stem + ".src", [src[i] for i in vetted])
        write(stem + ".tgt", [tgt[i] for i in vetted])
        write(stem + ".talp", [talp[i] for i in vetted])
        batch = int(tr.get("batch", 8))
        epochs = tr.get("epochs")
        if epochs is None:
            # one example per word, both directions: words / batch updates an epoch
            per_epoch = max(1, sum(len(src[i].split()) + len(tgt[i].split()) for i in vetted) // batch)
            epochs = max(1, math.ceil(UPDATES / per_epoch))
        adapter = os.path.join(out, "adapter")
        cmd = [sys.executable, "-I", TRAIN, a.base, "--data", stem, "--out", adapter,
               "--epochs", str(epochs), "--batch", str(batch), "--lr", str(tr.get("lr", 5e-4)),
               "--device", a.device]
        if tr.get("rank"):
            cmd += ["--lora-rank", str(tr["rank"]), "--lora-alpha", str(tr.get("alpha", tr["rank"])),
                    "--lora-targets", tr.get("targets", "attention-ffn")]
        if a.device == "cuda":
            cmd.append("--fp16")
        run("train", cmd, timings)
    elif adapter:
        adapter = os.path.join(job, adapter) if not os.path.isabs(adapter) else adapter

    adapter_sha = ""
    if adapter:
        f = "adapter.safetensors" if os.path.exists(os.path.join(adapter, "adapter.safetensors")) else "model.safetensors"
        adapter_sha = sha256(os.path.join(adapter, f))
    model_version = f"{base_id}-{want[:12]}" + (f"+{adapter_sha[:12]}" if adapter_sha else "")

    # 2 align the requested verses
    want_keys = None if req.get("align", "all") == "all" else set(req["align"])
    rows = [i for i, k in enumerate(keys) if want_keys is None or k in want_keys]
    if want_keys is not None and len(rows) != len(want_keys):
        missing = sorted(want_keys - {keys[i] for i in rows})
        sys.exit(f"align: {len(missing)} keys not in verses.keys, first {missing[:3]}")
    vers = req.get("versification", "org")
    stem = os.path.join(work, vers)
    write(stem + ".keys", [keys[i] for i in rows])
    write(stem + ".src", [src[i] for i in rows])
    write(stem + ".tgt", [tgt[i] for i in rows])
    shutil.copyfile(stem + ".tgt", stem + ".trg")  # pairing-pack-build reads <corpus>.trg
    links = os.path.join(work, f"{model_version}.align")
    cmd = [sys.executable, "-I", APPLY, a.base, stem, "--device", a.device, "--out", links]
    if a.device == "cuda":
        cmd += ["--dtype", "f16"]
    if adapter:
        cmd += ["--adapter", adapter]
    run("align", cmd, timings)

    # 3 pack
    pack = os.path.join(out, f"{vers}.word-alignment")
    recipes = [os.path.join(a.recipe, f"{t}.recipe") for t in ("nt", "ot")]
    run("pack", ["pairing-pack-build", stem, links, pack, *recipes], timings)

    n_links = sum(len(l.split()) for l in lines(links))
    result = {
        "job_id": req.get("job_id"),
        "base": req["base"],
        "adapter_sha256": adapter_sha,
        "model_version": model_version,
        "counts": {"verses_trained": len(vetted) if "train" in timings else 0,
                   "verses_aligned": len(rows), "links": n_links},
        "timings_s": timings,
        "software": {
            "python": sys.version.split()[0],
            "torch": version([sys.executable, "-I", "-c", "import torch; print(torch.__version__)"]),
            "trainer": os.environ.get("TRAINER_GIT_SHA", ""),
            "aligner_apply": os.environ.get("TRAINER_GIT_SHA", ""),
            "pairing_pack": os.environ.get("PAIRING_PACK_GIT_SHA", ""),
        },
        "outputs": {"adapter": "adapter/" if "train" in timings else None, "pack": os.path.basename(pack)},
    }
    with open(os.path.join(out, "result.json"), "w", encoding="utf-8") as f:
        json.dump(result, f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(json.dumps(result["counts"]), file=sys.stderr)


if __name__ == "__main__":
    main()
