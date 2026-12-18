//! WA's tagged ULB (en_ulb_tagged, `Checked/44-JHN.xml`): each verse's ULB
//! text and the OpenGNT words its English renders, made USFM 3 alignment.
//!
//! ```text
//! <verse name="Titus 1:1">                         \s5
//!   <preText>\s5 \c 1 \p \v 1</preText>              \c 1
//!   <ULB>Paul, a servant of God …</ULB>              \p
//!   <w OGNTsort="114632" strongs="G3972"             \v 1 \zaln-s |x-strong="G3972" x-lemma="Παῦλος"
//!      morph="N-NSM-P" lemma="Παῦλος"                  x-morph="N-NSM-P" x-occurrence="1" x-occurrences="1"
//!      text="Παῦλος">Paul,</w>                          x-content="Παῦλος" x-ognt-sort="114632"\*\w Paul\w*\zaln-e\*, …
//!   <phrase><w …>√</w><w …>√</w>                    one English run, two words: nested \zaln-s
//!     <phraseWords>that agrees with</phraseWords></phrase>
//!   <w … text="ἡμέρας">for [1] days.</w>            [1] is the <phrase sub="[1]"> (or <w sub="[1]">)
//!   <ULB>He said, <usfm>\q</usfm> "I am …</ULB>      \q inside the verse
//! ```
//!
//! The ULB text is the verse: each English piece is found in it, in order, and
//! wrapped; what no piece claims stays plain. `x-occurrence` counts the Greek
//! surface form in OpenGNT order, and `x-ognt-sort` keeps that order, so a twl
//! quote finds its words exactly. A Greek word no English renders (`√`, or a
//! piece not found in the verse) is an empty `\zaln-s…\zaln-e` at the verse's end.

use std::collections::BTreeMap;

use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};

use super::{Error, Finding};

#[derive(Debug, Clone, Default)]
struct Greek {
    sort: u32,
    strong: String,
    morph: String,
    lemma: String,
    text: String,
}

#[derive(Debug, Default)]
struct Verse {
    name: String,
    pre: String,
    ulb: String,
    markers: Vec<String>,
    /// English and the words it renders, in source order; `sub` marks one
    /// that fills another's `[n]`.
    items: Vec<(Option<String>, String, Vec<Greek>)>,
}

/// One book's USFM and what did not carry.
pub struct Converted {
    pub usfm: String,
    pub pieces: usize,
    pub placed: usize,
}

const MARK: char = '\u{1}';

/// Whether bytes look like one of WA's tagged book files.
pub fn is_tagged(bytes: &[u8]) -> bool {
    let head = &bytes[..bytes.len().min(400)];
    head.windows(13).any(|w| w == b"<book osisID=")
}

pub fn convert(path: &str, text: &str, findings: &mut Vec<Finding>) -> Result<Converted, Error> {
    let verses = read(path, text)?;
    let code = path
        .rsplit('/')
        .next()
        .and_then(|name| name.split(['-', '.']).nth(1))
        .unwrap_or("XXX")
        .to_ascii_uppercase();
    let title = verses
        .first()
        .map(|v| v.name.rsplit_once(' ').map_or(v.name.as_str(), |(t, _)| t))
        .unwrap_or_default()
        .to_owned();
    let mut usfm =
        format!("\\id {code} Unlocked Literal Bible, tagged to OpenGNT\n\\usfm 3.0\n\\h {title}\n");
    let (mut pieces, mut placed) = (0, 0);
    for verse in &verses {
        let (body, p, ok) = verse_usfm(verse, path, findings);
        pieces += p;
        placed += ok;
        for marker in verse.pre.split_whitespace() {
            if marker.starts_with('\\') && !usfm.ends_with('\n') {
                usfm.push('\n');
            } else if !usfm.ends_with('\n') {
                usfm.push(' ');
            }
            usfm.push_str(marker);
        }
        usfm.push(' ');
        usfm.push_str(&body);
    }
    usfm.push('\n');
    Ok(Converted {
        usfm,
        pieces,
        placed,
    })
}

fn verse_usfm(verse: &Verse, path: &str, findings: &mut Vec<Finding>) -> (String, usize, usize) {
    let mut all: Vec<&Greek> = verse.items.iter().flat_map(|(_, _, g)| g).collect();
    all.sort_by_key(|g| g.sort);
    let mut counts: BTreeMap<&str, u16> = BTreeMap::new();
    let mut occurrence: BTreeMap<u32, u16> = BTreeMap::new();
    for g in &all {
        let n = counts.entry(g.text.as_str()).or_default();
        *n += 1;
        occurrence.insert(g.sort, *n);
    }
    let subs: BTreeMap<&str, (&str, &[Greek])> = verse
        .items
        .iter()
        .filter_map(|(sub, english, greek)| {
            Some((sub.as_deref()?, (english.as_str(), greek.as_slice())))
        })
        .collect();
    let mut pieces: Vec<(String, &[Greek])> = Vec::new();
    for (sub, english, greek) in &verse.items {
        if sub.is_some() {
            continue;
        }
        let mut rest = english.as_str();
        while let Some(open) = rest.find('[') {
            let Some(close) = rest[open..].find(']').map(|c| open + c + 1) else {
                break;
            };
            match subs.get(&rest[open..close]) {
                Some((sub_english, sub_greek)) => {
                    pieces.push((rest[..open].to_owned(), greek));
                    pieces.push(((*sub_english).to_owned(), sub_greek));
                    rest = &rest[close..];
                }
                None => break,
            }
        }
        pieces.push((rest.to_owned(), greek));
    }
    pieces.retain(|(english, greek)| {
        let e = english.trim();
        !e.is_empty() && e != "√" && !greek.is_empty()
    });
    let mut claimed: Vec<(usize, usize, &[Greek])> = Vec::new();
    let mut taken: Vec<(usize, usize)> = Vec::new();
    let mut cursor = 0;
    let bounds = Bounds::new(&verse.ulb);
    for (english, greek) in &pieces {
        let english = english.trim();
        match bounds.place(&verse.ulb, english, cursor, &taken) {
            Some(at) => {
                claimed.push((at, at + english.len(), greek));
                taken.push((at, at + english.len()));
                cursor = at + english.len();
            }
            None => findings.push(Finding::new(
                "unplaced",
                path,
                &format!("{}: {english}", verse.name),
            )),
        }
    }
    let placed = claimed.len();
    claimed.sort_by_key(|(s, _, _)| *s);
    let mut out = String::new();
    let mut markers = verse.markers.iter();
    let mut at = 0;
    let mut plain = |out: &mut String, text: &str| {
        for c in text.chars() {
            if c == MARK {
                if let Some(marker) = markers.next() {
                    while out.ends_with(' ') {
                        out.pop();
                    }
                    out.push('\n');
                    out.push_str(marker.trim());
                    out.push(' ');
                }
            } else {
                out.push(c);
            }
        }
    };
    for (start, end, greek) in &claimed {
        plain(&mut out, &verse.ulb[at..*start]);
        let mut sorted: Vec<&Greek> = greek.iter().collect();
        sorted.sort_by_key(|g| g.sort);
        for g in &sorted {
            out.push_str(&milestone(g, &occurrence, &counts));
        }
        words(&mut out, &verse.ulb[*start..*end]);
        for _ in &sorted {
            out.push_str("\\zaln-e\\*");
        }
        at = *end;
    }
    plain(&mut out, &verse.ulb[at..]);
    let rendered: Vec<u32> = claimed
        .iter()
        .flat_map(|(_, _, greek)| greek.iter().map(|g| g.sort))
        .collect();
    for g in all.iter().filter(|g| !rendered.contains(&g.sort)) {
        out.push_str(&milestone(g, &occurrence, &counts));
        out.push_str("\\zaln-e\\*");
    }
    (out.trim_end().to_owned(), pieces.len(), placed)
}

/// Where `words/1` (mise) puts word edges in a verse's ULB text, so a piece
/// lands only on whole words: "in" is not the start of "into".
struct Bounds {
    inside: Vec<bool>,
}

impl Bounds {
    fn new(ulb: &str) -> Bounds {
        let mut inside = vec![false; ulb.len() + 1];
        mise::words::for_each_word(ulb, |start, end| {
            inside[start as usize + 1..end as usize].fill(true);
        });
        Bounds { inside }
    }

    /// The first whole-word `english` at or after `cursor`, else the first
    /// anywhere; never over a `taken` stretch.
    fn place(
        &self,
        ulb: &str,
        english: &str,
        cursor: usize,
        taken: &[(usize, usize)],
    ) -> Option<usize> {
        let fits = |at: &usize| {
            let end = at + english.len();
            !self.inside[*at]
                && !self.inside[end]
                && !taken.iter().any(|(s, e)| *at < *e && end > *s)
        };
        let all = || ulb.match_indices(english).map(|(at, _)| at);
        all()
            .filter(|at| *at >= cursor)
            .find(fits)
            .or_else(|| all().find(fits))
    }
}

/// One Greek word's `\zaln-s`, its OpenGNT sort kept as `x-ognt-sort`.
fn milestone(g: &Greek, occurrence: &BTreeMap<u32, u16>, counts: &BTreeMap<&str, u16>) -> String {
    format!(
        "\\zaln-s |x-strong=\"{}\" x-lemma=\"{}\" x-morph=\"{}\" x-occurrence=\"{}\" x-occurrences=\"{}\" x-content=\"{}\" x-ognt-sort=\"{}\"\\*",
        g.strong,
        g.lemma,
        g.morph,
        occurrence.get(&g.sort).copied().unwrap_or(1),
        counts.get(g.text.as_str()).copied().unwrap_or(1),
        g.text,
        g.sort
    )
}

/// `brothers,` → `\w brothers\w*,`: each `words/1` word (mise) is a `\w`, so a
/// target's word index is the verse text's; the rest stays between them.
fn words(out: &mut String, english: &str) {
    let mut at = 0;
    mise::words::for_each_word(english, |start, end| {
        let (start, end) = (start as usize, end as usize);
        out.push_str(&english[at..start]);
        out.push_str("\\w ");
        out.push_str(&english[start..end]);
        out.push_str("\\w*");
        at = end;
    });
    out.push_str(&english[at..]);
}

fn read(path: &str, text: &str) -> Result<Vec<Verse>, Error> {
    let fail = |message: String| Error::Xml {
        path: path.to_owned(),
        message,
    };
    let mut reader = Reader::from_str(text);
    reader.config_mut().trim_text(false);
    let mut verses: Vec<Verse> = Vec::new();
    let mut open: Vec<String> = Vec::new();
    let mut greek: Option<(Option<String>, Greek, String)> = None;
    let mut phrase: Option<(Option<String>, Vec<Greek>, String)> = None;
    loop {
        let event = reader.read_event().map_err(|e| fail(e.to_string()))?;
        let text = match event {
            Event::Start(start) => {
                let name = start.name().as_ref().to_owned();
                let attr = |key: &str| attribute(&start, key);
                match name.as_str() {
                    "verse" => verses.push(Verse {
                        name: attr("name").unwrap_or_default(),
                        ..Verse::default()
                    }),
                    "w" => {
                        greek = Some((
                            attr("sub"),
                            Greek {
                                sort: attr("OGNTsort").and_then(|s| s.parse().ok()).unwrap_or(0),
                                strong: attr("strongs").unwrap_or_default(),
                                morph: attr("morph").unwrap_or_default(),
                                lemma: attr("lemma").unwrap_or_default(),
                                text: attr("text").unwrap_or_default(),
                            },
                            String::new(),
                        ))
                    }
                    "phrase" => phrase = Some((attr("sub"), Vec::new(), String::new())),
                    _ => {}
                }
                open.push(name);
                continue;
            }
            Event::End(_) => {
                let name = open.pop().unwrap_or_default();
                let verse = verses.last_mut();
                match (name.as_str(), verse) {
                    ("w", Some(verse)) => {
                        if let Some((sub, g, english)) = greek.take() {
                            match phrase.as_mut() {
                                Some((_, words, _)) => words.push(g),
                                None => verse.items.push((sub, english, vec![g])),
                            }
                        }
                    }
                    ("phrase", Some(verse)) => {
                        if let Some((sub, words, english)) = phrase.take() {
                            verse.items.push((sub, english, words));
                        }
                    }
                    _ => {}
                }
                continue;
            }
            Event::Text(t) => t.xml10_content().into_owned(),
            Event::GeneralRef(r) => match r.resolve_char_ref().map_err(|e| fail(e.to_string()))? {
                Some(c) => c.to_string(),
                None => match r.as_ref() {
                    "amp" => "&".into(),
                    "lt" => "<".into(),
                    "gt" => ">".into(),
                    "quot" => "\"".into(),
                    "apos" => "'".into(),
                    _ => "\u{fffd}".into(),
                },
            },
            Event::Eof => break,
            _ => continue,
        };
        let Some(verse) = verses.last_mut() else {
            continue;
        };
        let here = open.last().map(String::as_str);
        let parent = open.len().checked_sub(2).map(|i| open[i].as_str());
        match (here, parent) {
            (Some("preText"), _) => verse.pre.push_str(&text),
            (Some("ULB"), _) => verse.ulb.push_str(&text),
            (Some("usfm"), Some("ULB")) => {
                verse.ulb.push(MARK);
                verse.markers.push(text);
            }
            (Some("w"), _) => {
                if let Some((_, _, english)) = greek.as_mut() {
                    english.push_str(&text);
                }
            }
            (Some("phraseWords"), _) => {
                if let Some((_, _, english)) = phrase.as_mut() {
                    english.push_str(&text);
                }
            }
            _ => {}
        }
    }
    Ok(verses)
}

fn attribute(start: &BytesStart<'_>, key: &str) -> Option<String> {
    start
        .attributes()
        .with_checks(false)
        .flatten()
        .find(|a| a.key.as_ref() == key)
        .and_then(|a| {
            a.normalized_value(XmlVersion::Implicit1_0)
                .ok()
                .map(|v| v.into_owned())
        })
}

#[cfg(test)]
mod tests {
    use super::Bounds;

    #[test]
    fn a_piece_lands_on_whole_words_only() {
        let ulb = "he went into the city in peace";
        let bounds = Bounds::new(ulb);
        assert_eq!(bounds.place(ulb, "in", 0, &[]), Some(22));
        assert_eq!(bounds.place(ulb, "he", 0, &[]), Some(0));
        assert_eq!(bounds.place(ulb, "he", 1, &[]), Some(0));
        assert_eq!(bounds.place(ulb, "he", 0, &[(0, 2)]), None);
        assert_eq!(bounds.place(ulb, "the city", 0, &[]), Some(13));
    }
}
