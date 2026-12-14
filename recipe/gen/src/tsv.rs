//! ```text
//! ref        strong  lemma   english  class  role  type    morph  person … degree
//! MAT 1:1!1  976     βίβλος  book     noun         common  N-NSF         …
//!   → Row { verse: MAT 1:1, strong: "976", class: "noun", tag: "N-NSF", dims: ["", "singular", …] }
//! ```
//!
//! Rows whose `ref` is no verse are skipped, as PSRC0001's builder skips them. Every
//! column is one the slim pack holds, a `full` column, or a copy checked row by row.

use recipe::{Testament, VerseId};

pub struct Columns {
    pub strong: &'static str,
    pub role: Option<&'static str>,
    pub ln: Option<&'static str>,
    pub pos: Option<&'static str>,
    pub dims: &'static [&'static str],
    /// Held by the slim pack beyond `strong`, `role`, `pos` and `dims`.
    pub held: &'static [&'static str],
    pub full: &'static [&'static str],
    /// The full columns as stored: each group one tuple table and one id a token.
    pub groups: &'static [&'static [&'static str]],
    /// In the TSV, in neither pack.
    pub skipped: &'static [&'static str],
    /// Every lowfat `<wg>` and `<c>` attribute, and how they are stored.
    pub node_attrs: &'static [&'static str],
    pub node_groups: &'static [&'static [&'static str]],
    /// Full columns of MACULA ids resolved into edges, and whether each is a frame.
    pub edges: &'static [(&'static str, bool)],
    /// (column, the column it equals in every row).
    pub copies: &'static [(&'static str, &'static str)],
}

pub const GREEK: Columns = Columns {
    strong: "strong",
    role: Some("role"),
    ln: Some("ln"),
    pos: None,
    dims: &[
        "person", "number", "gender", "case", "tense", "voice", "mood", "degree",
    ],
    held: &["xml:id", "ref", "class", "morph"],
    full: &[
        "text",
        "after",
        "normalized",
        "lemma",
        "english",
        "gloss",
        "type",
        "domain",
        "ln",
        "frame",
        "subjref",
        "referent",
    ],
    groups: &[
        &["text", "normalized"],
        &["after"],
        &["english", "gloss"],
        &["lemma", "type", "domain", "ln"],
        &["frame"],
        &["subjref"],
        &["referent"],
    ],
    skipped: &["mandarin"],
    node_attrs: &[
        "class",
        "role",
        "rule",
        "type",
        "articular",
        "clauseType",
        "junction",
        "predication",
        "Rule",
        "nodeId",
    ],
    node_groups: &[
        &[
            "class",
            "role",
            "rule",
            "type",
            "articular",
            "clauseType",
            "junction",
            "predication",
        ],
        &["Rule", "nodeId"],
    ],
    edges: &[("frame", true), ("subjref", false), ("referent", false)],
    copies: &[],
};

pub const HEBREW: Columns = Columns {
    strong: "strongnumberx",
    role: None,
    ln: None,
    pos: Some("pos"),
    dims: &[
        "lang", "stem", "pos", "person", "gender", "number", "state", "type",
    ],
    held: &["xml:id", "ref", "class", "morph"],
    full: &[
        "text",
        "after",
        "transliteration",
        "lemma",
        "english",
        "gloss",
        "sensenumber",
        "greek",
        "greekstrong",
        "lexdomain",
        "contextualdomain",
        "coredomain",
        "sdbh",
        "extends",
        "frame",
        "subjref",
        "participantref",
    ],
    groups: &[
        &["text", "transliteration", "after"],
        &["english", "gloss"],
        &[
            "lemma",
            "sensenumber",
            "lexdomain",
            "coredomain",
            "sdbh",
            "greekstrong",
            "greek",
        ],
        &["contextualdomain"],
        &["extends"],
        &["frame"],
        &["subjref"],
        &["participantref"],
    ],
    skipped: &["mandarin"],
    node_attrs: &["class", "role", "rule", "head", "clausetype", "articular"],
    node_groups: &[&["class", "role", "rule", "head", "clausetype", "articular"]],
    edges: &[
        ("frame", true),
        ("subjref", false),
        ("participantref", false),
    ],
    copies: &[("stronglemma", "lemma")],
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
    /// One per `Columns::full`, as the TSV has it.
    pub full: Vec<&'a str>,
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
    let full = columns
        .full
        .iter()
        .map(|f| col(f))
        .collect::<Result<Vec<_>, _>>()?;
    let copies = columns
        .copies
        .iter()
        .map(|(c, of)| Ok((col(c)?, col(of)?)))
        .collect::<Result<Vec<_>, String>>()?;
    let known = |h: &str| {
        [columns.strong, "lemma", "english", "type"].contains(&h)
            || [columns.role, columns.ln, columns.pos].contains(&Some(h))
            || columns.held.contains(&h)
            || columns.dims.contains(&h)
            || columns.full.contains(&h)
            || columns.skipped.contains(&h)
            || columns.copies.iter().any(|(c, _)| *c == h)
    };
    if let Some(h) = head.iter().find(|h| !known(h)) {
        return Err(format!("the TSV's {h} column is in neither pack"));
    }
    let mut rows = Vec::new();
    for line in lines {
        let f: Vec<&str> = line.split('\t').collect();
        let field = |at: usize| f.get(at).copied().unwrap_or("");
        let Some((verse, ordinal)) = f.get(r).and_then(|r| {
            let (verse, ordinal) = r.split_once('!').unwrap_or((r, ""));
            Some((VerseId::parse(verse)?, ordinal))
        }) else {
            continue;
        };
        if field(id).get(9..12).and_then(|w| w.parse::<u16>().ok()) != ordinal.parse().ok() {
            return Err(format!(
                "{}: ref {:?} is not word {:?}",
                verse,
                field(r),
                field(id)
            ));
        }
        if let Some((c, of)) = copies.iter().find(|(c, of)| field(*c) != field(*of)) {
            return Err(format!(
                "{}: {} differs from {}",
                field(id),
                head[*c],
                head[*of]
            ));
        }
        rows.push(Row {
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
            full: full.iter().map(|d| field(*d)).collect(),
        });
    }
    Ok(rows)
}

/// `"0871a"` → `"H871"`, as TIPNR's `"H0871A"`: MACULA and STEPBible letter homographs differently.
pub fn strong_key(prefix: char, number: &str) -> String {
    let digits = number
        .trim_end_matches(|c: char| c.is_ascii_alphabetic())
        .trim_start_matches('0');
    format!("{prefix}{}", if digits.is_empty() { "0" } else { digits })
}
