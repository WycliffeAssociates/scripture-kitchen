//! Packs an `.align` file against the corpus it was aligned over.
//!
//!     pairing-pack-build <corpus> <align file> <out.word-alignment> <recipe pack>...
//!     pairing-pack-build job/work/org job/work/d43multi-a7b6f1c8c991+b4772a1dd1d1.align out/org.word-alignment nt.recipe ot.recipe
//!
//! A link's source end is written as its MACULA id in the verse ([`SourceId`],
//! `words_source` `macula/1`). A corpus token's id comes from `<corpus>.srcids`
//! (one MACULA `xml:id` per token, as the lab writes for Hebrew) when that file
//! exists; otherwise from the recipe pack's tokens of the verse by position,
//! which holds when the corpus's tokens are MACULA's (the lab's Greek, from
//! PSRC0001). A verse whose token count differs from the recipe's, or a token
//! with no id, keeps its row but loses the links that name it (counted). Keys
//! must be `org` verses, as the recipe packs are.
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
    Link, Meta, Row, SOURCE_SCHEME, SourceId, Status, Texts, VerseRef, WORDS_VERSION, quantise,
    validate, verse_hash, write,
};
use recipe::{Recipe, VerseId};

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

/// The MACULA id of each of a verse's corpus tokens, `None` where unknown.
fn source_ids(
    key: &str,
    n: usize,
    srcids: Option<&str>,
    recipes: &[Recipe],
) -> Result<Vec<Option<SourceId>>, String> {
    if let Some(line) = srcids {
        let ids: Vec<Option<SourceId>> =
            line.split_whitespace().map(SourceId::from_xml_id).collect();
        if ids.len() != n {
            return Err(format!("{key}: {} srcids for {n} tokens", ids.len()));
        }
        return Ok(ids);
    }
    let tokens: Vec<SourceId> = VerseId::parse(key)
        .and_then(|v| recipes.iter().find_map(|r| r.verse(v)))
        .map(|ts| {
            ts.map(|t| SourceId {
                word: t.macula.word,
                morpheme: t.macula.morpheme,
                implied: t.macula.implied,
            })
            .collect()
        })
        .unwrap_or_default();
    Ok(if tokens.len() == n {
        tokens.into_iter().map(Some).collect()
    } else {
        vec![None; n]
    })
}

fn run(corpus: &str, align: &Path, out: &Path, recipe_paths: &[String]) -> Result<(), String> {
    let recipe_bytes: Vec<Vec<u8>> = recipe_paths
        .iter()
        .map(|p| std::fs::read(p).map_err(|e| format!("{p}: {e}")))
        .collect::<Result<_, _>>()?;
    let recipes: Vec<Recipe> = recipe_bytes
        .iter()
        .zip(recipe_paths)
        .map(|(b, p)| Recipe::open(b).map_err(|e| format!("{p}: {e}")))
        .collect::<Result<_, _>>()?;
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
    let srcids = read(".srcids").ok();
    if srcids.as_ref().is_some_and(|s| s.len() != keys.len()) {
        return Err(format!("{corpus}.srcids: line count differs from keys"));
    }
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
    let (mut no_id, mut unmatched) = (0usize, 0usize);
    let mut texts = Texts::default();
    let mut rows = Vec::with_capacity(keys.len());
    for i in 0..keys.len() {
        let verse = VerseRef::parse(&keys[i]).map_err(|e| format!("{}: {e}", keys[i]))?;
        let (s, g) = (words(&src[i]), words(&trg[i]));
        let ids = source_ids(
            &keys[i],
            s.len(),
            srcids.as_ref().map(|v| v[i].as_str()),
            &recipes,
        )?;
        unmatched += usize::from(!s.is_empty() && ids.iter().all(Option::is_none));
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
            if usize::from(a) >= s.len() || usize::from(b) >= g.len() {
                dropped += 1;
                continue;
            }
            let Some(src_id) = ids[usize::from(a)] else {
                no_id += 1;
                continue;
            };
            if !seen.insert((src_id, b)) {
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
                src: src_id,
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
        words_source: SOURCE_SCHEME.into(),
        words_target: WORDS_VERSION.into(),
        model,
        versification: name,
    };
    let pack = write(&meta, rows).map_err(|e| e.to_string())?;
    let rep = validate(&pack, Some(&texts), &recipes);
    if !rep.ok() {
        return Err(format!(
            "the pack does not validate: {:?}",
            &rep.errors[..rep.errors.len().min(5)]
        ));
    }
    std::fs::write(out, &pack).map_err(|e| format!("{}: {e}", out.display()))?;
    println!(
        "{}: {} verses, {nlinks} links ({nconf} with a confidence), {dropped} dropped (outside the verse or repeated), {no_id} dropped with no MACULA id ({unmatched} verses unmatched); {} B",
        out.display(),
        keys.len(),
        pack.len()
    );
    Ok(())
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 4 {
        eprintln!(
            "usage: pairing-pack-build <corpus path prefix> <align file> <out.word-alignment> <recipe pack>..."
        );
        return ExitCode::from(2);
    }
    match run(&a[0], Path::new(&a[1]), Path::new(&a[2]), &a[3..]) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("pairing-pack-build: {e}");
            ExitCode::FAILURE
        }
    }
}
