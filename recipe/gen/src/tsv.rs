//! ```text
//! ref        strong  lemma   english  class  role  type    morph  person … degree
//! MAT 1:1!1  976     βίβλος  book     noun         common  N-NSF         …
//!   → Row { verse: MAT 1:1, strong: "976", class: "noun", tag: "N-NSF", dims: ["", "singular", …] }
//! ```
//!
//! Rows whose `ref` is no verse are skipped, as PSRC0001's builder skips them.

use recipe::{Testament, VerseId};

pub struct Columns {
    pub strong: &'static str,
    pub role: Option<&'static str>,
    pub ln: Option<&'static str>,
    pub pos: Option<&'static str>,
    pub dims: &'static [&'static str],
}

pub const GREEK: Columns = Columns {
    strong: "strong",
    role: Some("role"),
    ln: Some("ln"),
    pos: None,
    dims: &[
        "person", "number", "gender", "case", "tense", "voice", "mood", "degree",
    ],
};

pub const HEBREW: Columns = Columns {
    strong: "strongnumberx",
    role: None,
    ln: None,
    pos: Some("pos"),
    dims: &[
        "lang", "stem", "pos", "person", "gender", "number", "state", "type",
    ],
};

pub const fn columns(testament: Testament) -> &'static Columns {
    match testament {
        Testament::New => &GREEK,
        Testament::Old => &HEBREW,
    }
}

pub struct Row<'a> {
    pub verse: VerseId,
    /// MACULA's `xml:id`: `n40001001001` (book, chapter, verse, word) or
    /// `o010010050031ה` (… word, morpheme, implied article).
    pub id: &'a str,
    pub strong: &'a str,
    pub lemma: &'a str,
    pub gloss: &'a str,
    pub class: &'a str,
    pub role: &'a str,
    pub kind: &'a str,
    pub ln: &'a str,
    pub pos: &'a str,
    pub tag: &'a str,
    pub dims: Vec<&'a str>,
}

pub fn read<'a>(text: &'a str, columns: &Columns) -> Result<Vec<Row<'a>>, String> {
    let mut lines = text.lines();
    let head: Vec<&str> = lines.next().ok_or("an empty TSV")?.split('\t').collect();
    let col = |name: &str| {
        head.iter()
            .position(|h| *h == name)
            .ok_or_else(|| format!("the TSV has no {name} column"))
    };
    let id = col("xml:id")?;
    let (r, s, l, g, c, k, m) = (
        col("ref")?,
        col(columns.strong)?,
        col("lemma")?,
        col("english")?,
        col("class")?,
        col("type")?,
        col("morph")?,
    );
    let role = columns.role.map(col).transpose()?;
    let ln = columns.ln.map(col).transpose()?;
    let pos = columns.pos.map(col).transpose()?;
    let dims = columns
        .dims
        .iter()
        .map(|d| col(d))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(lines
        .filter_map(|line| {
            let f: Vec<&str> = line.split('\t').collect();
            let field = |at: usize| f.get(at).copied().unwrap_or("");
            let verse = VerseId::parse(f.get(r)?.split('!').next()?)?;
            Some(Row {
                verse,
                id: field(id),
                strong: field(s),
                lemma: field(l),
                gloss: field(g),
                class: field(c),
                role: role.map_or("", field),
                kind: field(k),
                ln: ln.map_or("", field),
                pos: pos.map_or("", field),
                tag: field(m),
                dims: dims.iter().map(|d| field(*d)).collect(),
            })
        })
        .collect())
}

/// `"0871a"` → `"H871"`, as TIPNR's `"H0871A"`: MACULA and STEPBible letter homographs differently.
pub fn strong_key(prefix: char, number: &str) -> String {
    let digits = number
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .trim_start_matches('0');
    format!("{prefix}{}", if digits.is_empty() { "0" } else { digits })
}
