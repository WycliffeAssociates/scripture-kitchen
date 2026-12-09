//! Packs an `.align` file against the corpus it was aligned over.
//!
//!     pairing-pack-build <corpus> <align file> <out.alpk>
//!     pairing-pack-build job/work/org job/work/d43multi-a7b6f1c8c991+b4772a1dd1d1.align out/org.alpk
//!
//! `<corpus>` is a path prefix: `<corpus>.keys`, `<corpus>.trg` and `<corpus>.srctext` (else `<corpus>.src`). The verse hashes are over those word lists, split on single spaces
//! the way the editor splits them, so the editor can tell a stale verse from a fresh one. Every link is
//! `p` (proposed); `?` (possible) links become plain links, a link without a probability has no
//! confidence, and a link outside its verse or repeated is dropped and counted. The pack is validated
//! against the texts before it is written.

use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;

use pairing_pack::{
    Link, Meta, Row, Status, Texts, VerseRef, WORDS_VERSION, quantise, validate, verse_hash, write,
};

fn lines(p: &Path) -> std::io::Result<Vec<String>> {
    let t = std::fs::read_to_string(p)?;
    let mut v: Vec<String> = t.split('\n').map(str::to_string).collect();
    if v.last().is_some_and(String::is_empty) {
        v.pop();
    }
    Ok(v)
}

/// The editor's word list: `l.length ? l.split(' ') : []`.
fn words(l: &str) -> Vec<String> {
    if l.is_empty() {
        vec![]
    } else {
        l.split(' ').map(str::to_string).collect()
    }
}

fn run(corpus: &str, align: &Path, out: &Path) -> Result<(), String> {
    let read = |ext: &str| lines(Path::new(&format!("{corpus}{ext}")));
    let keys = read(".keys").map_err(|e| format!("{corpus}.keys: {e}"))?;
    let trg = read(".trg").map_err(|e| format!("{corpus}.trg: {e}"))?;
    let (src, src_name) = match read(".srctext") {
        Ok(s) => (s, "srctext"),
        Err(_) => (
            read(".src").map_err(|e| format!("{corpus}.srctext and .src: {e}"))?,
            "src",
        ),
    };
    let al = lines(align).map_err(|e| format!("{}: {e}", align.display()))?;
    if keys.len() != trg.len() || keys.len() != src.len() || keys.len() != al.len() {
        return Err(format!(
            "line counts differ: keys {}, trg {}, {src_name} {}, align {}",
            keys.len(),
            trg.len(),
            src.len(),
            al.len()
        ));
    }
    let (mut dropped, mut nlinks, mut nconf) = (0usize, 0usize, 0usize);
    let mut texts = Texts::default();
    let mut rows = Vec::with_capacity(keys.len());
    for i in 0..keys.len() {
        let verse = VerseRef::parse(&keys[i]).map_err(|e| format!("{}: {e}", keys[i]))?;
        let (s, g) = (words(&src[i]), words(&trg[i]));
        let mut seen = BTreeSet::new();
        let mut links = Vec::new();
        for tok in al[i].split_whitespace() {
            let (pair, p) = match tok.split_once(':') {
                Some((a, b)) => (a, Some(b)),
                None => (tok, None),
            };
            let parsed = pair
                .split_once(['-', '?'])
                .and_then(|(a, b)| Some((a.parse::<u16>().ok()?, b.parse::<u16>().ok()?)));
            let Some((a, b)) = parsed else {
                return Err(format!("{}: bad link {tok:?}", keys[i]));
            };
            if usize::from(a) >= s.len() || usize::from(b) >= g.len() || !seen.insert((a, b)) {
                dropped += 1;
                continue;
            }
            let conf = match p {
                Some(p) => {
                    Some(quantise(p.parse::<f32>().map_err(|_| {
                        format!("{}: bad probability {tok:?}", keys[i])
                    })?))
                }
                None => None,
            };
            nconf += usize::from(conf.is_some());
            links.push(Link {
                src: a,
                tgt: Some(b),
                status: Status::Proposed,
                conf,
            });
        }
        links.sort();
        nlinks += links.len();
        rows.push(Row {
            verse,
            src_hash: verse_hash(&s),
            tgt_hash: verse_hash(&g),
            links,
        });
        texts.insert(verse, (s, g));
    }
    let name = Path::new(corpus)
        .file_name()
        .map_or(corpus.into(), |n| n.to_string_lossy().into_owned());
    let model = align
        .file_stem()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    let meta = Meta {
        words_source: format!("lab-{src_name}/0"),
        words_target: WORDS_VERSION.into(),
        model,
        versification: name,
    };
    let pack = write(&meta, rows).map_err(|e| e.to_string())?;
    let rep = validate(&pack, Some(&texts));
    if !rep.ok() {
        return Err(format!(
            "the pack does not validate: {:?}",
            &rep.errors[..rep.errors.len().min(5)]
        ));
    }
    std::fs::write(out, &pack).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "{}: {} verses, {nlinks} links ({nconf} with a confidence), {dropped} dropped (outside the verse or repeated); {} B",
        out.display(),
        keys.len(),
        pack.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() != 3 {
        eprintln!("usage: pairing-pack-build <corpus path prefix> <align file> <out.alpk>");
        return ExitCode::from(2);
    }
    match run(&a[0], Path::new(&a[1]), Path::new(&a[2])) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pairing-pack-build: {e}");
            ExitCode::FAILURE
        }
    }
}
