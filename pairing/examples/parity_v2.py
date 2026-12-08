"""The Python side of examples/parity_v2.rs: the lab's findings_v2 check, run as
heart_findings.py runs it, with the inputs the Rust side needs beside it.

  cd ~/projects/pairing-lab
  tools/venv-binaryalign/bin/python <worktree>/pairing/examples/parity_v2.py /tmp/v2 heart-bem-draft heart-pnb-draft
  PARITY_SET=ot tools/venv-binaryalign/bin/python <worktree>/pairing/examples/parity_v2.py /tmp/v2ot heart-itz-draft heart-pid-draft

PARITY_SET=ot is heart_findings.py's set ot (Hebrew, the Spanish ULB as the
gateway, Clear's four Hebrew OTs as the other translations), at "v2
recommended" (rend=stem): the lab has no segmentation of the OT drafts.

writes /tmp/v2/
  gw.tsv                lemma, verse: the gateway (ULB) lacks its rendering there
  mp.tsv                lemma, verse, lacking, checking: the other translations
  <c>/names.txt         findings_v2's proper-name lemmas (MACULA type proper or LN 93)
  <c>/content.txt       findings_v2's content flags, one 0/1 string per verse
  <c>/<a>.tsv           the check's findings, setting "+ Unigram + affixes"
  <c>/<a>.cov.tsv       verse_alert.py's coverage as a ranked list: verses with no
                        link first ("none"), then ascending, ties in verse order
"""
import os, sys

LAB = os.getcwd()
sys.path.insert(0, os.path.join(LAB, "scripts"))
import findings_v2 as F  # noqa: E402
import heart_findings as H  # noqa: E402
import verse_alert as VA  # noqa: E402

CFG = "conf=1,guard=True,gfreq=2,galt=3,names=True,gw=verse,mp=0.4,rend=stemmorph,mspec=0.4,mseg=uniaff"
if os.environ.get("PARITY_SET") == "ot":
    CFG = "conf=1,guard=True,gfreq=2,galt=3,names=True,gw=verse,mp=0.4"
    H.ALIGNERS = {"eflomal": "{c}.eflomal-grow-diag-final-and.align", "comp": "{c}.comp-es419ot-gdfa+eflint.align",
                  "head": "{c}.head-d43multi.align"}
    H.GWC, H.GWL = "es419ot", "es419ot.head-d43multi.align"
    H.MP_DIR = f"{H.HD}/mp-full-ot"
    H.MP_TEXTS = lambda: ["wlc-bsb", "wlc-rv09", "wlc-irvhin", "wlc-avd"]


def main():
    out, corpora = sys.argv[1], sys.argv[2:]
    os.makedirs(out, exist_ok=True)
    cfg = F.parse_cfg(CFG)
    gw = H.gateway_info(F.parse_cfg(H.V2))
    mp = H.mp_prior()
    with open(f"{out}/gw.tsv", "w", encoding="utf-8") as f:
        for l in sorted(gw):
            for v in sorted(gw[l]["lack"]):
                f.write(f"{l}\t{v}\n")
    with open(f"{out}/mp.tsv", "w", encoding="utf-8") as f:
        for k in sorted(mp):
            f.write(f"{k}\t{mp[k][0]}\t{mp[k][1]}\n")
    aux = {"gw": gw, "mp": mp}
    for c in corpora:
        d = f"{out}/{c}"
        os.makedirs(d, exist_ok=True)
        corp = H.corpus_full(c)
        with open(f"{d}/names.txt", "w", encoding="utf-8") as f:
            f.writelines(f"{l}\n" for l in sorted(F.name_lemmas(corp)))
        with open(f"{d}/content.txt", "w", encoding="utf-8") as f:
            f.writelines("".join("1" if x else "0" for x in u.content) + "\n" for u in corp.units)
        alt = F.Alternations(corp.freq)
        keys = F.sense_keys(corp, "lemma")
        seg = H.load_seg(c, cfg.mseg) if cfg.rend == "stemmorph" else None
        for a, p in H.aligners(c).items():
            lk = corp.links(p, noconf=True, judged=False)
            stems = F.read_stems(f"{H.HD}/findings/{c}/full-on-best/{a}.rend.tsv")
            fs = F.check(corp, lk, stems, cfg, keys=keys, aux=aux, alt=alt, seg=seg)
            with open(f"{d}/{a}.tsv", "w", encoding="utf-8") as f:
                for x in fs:
                    f.write("\t".join(map(str, x)) + "\n")
            print(c, a, len(fs), flush=True)
            clk = corp.links(p, judged=False)
            cov = VA.coverage(corp, clk)
            none = [u.key for u, l in zip(corp.units, clk)
                    if sum(u.content) >= 3 and u.words and not any(l)]
            with open(f"{d}/{a}.cov.tsv", "w", encoding="utf-8") as f:
                f.writelines(f"{k}\tnone\n" for k in none)
                f.writelines(f"{k}\t{cov[k]!r}\n" for k in sorted(cov, key=cov.get))


if __name__ == "__main__":
    main()
