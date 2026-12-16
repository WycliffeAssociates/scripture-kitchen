//! `data/schemes/*.json` → each scheme's chapter and verse counts, its
//! excluded verses, and its rows toward `org`.
//!
//! The files are the Copenhagen Alliance mapping format (nida-institute/
//! versification's `standard-mappings/`). This reads `maxVerses`,
//! `excludedVerses` and `mappedVerses`. `partialVerses` (which parts a verse
//! is cut into, `lxx` only) has no reader yet: a row naming a part carries
//! the letter itself. Anything else at the top level is refused, so a format
//! change is noticed here rather than silently dropped.
//!
//! `org`'s own `mappedVerses` (eight rows sending S3Y into DAG) are not read:
//! `org` is the pivot, and every `org` verse is itself.

use std::fmt::Write as _;
use std::path::Path;

use serde_json::Value;

/// The built-in schemes, in the order `canon::schemes()` returns them: `org`,
/// the pivot every mapping passes through, first. A file in `data/schemes/`
/// that is not listed here is an error, and so is a listed one that is missing.
pub const ORDER: [&str; 7] = ["org", "eng", "lxx", "vul", "rsc", "rso", "ulb"];

pub struct Scheme {
    pub name: &'static str,
    /// In book-table order.
    pub books: Vec<(String, Vec<u16>)>,
    /// Sorted.
    pub excluded: Vec<(String, u16, u16)>,
    /// `mappedVerses`, toward `org`, sorted by where each starts here.
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Shape {
    Parallel,
    Merge,
    Split,
}

/// One `mappedVerses` row: `len` verses from `from` (Parallel, Merge) or
/// one (Split), to `len` verses from `to` (Parallel, Split) or one (Merge).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Row {
    pub from: (String, u16, u16),
    pub to: (String, u16, u16, Option<char>),
    pub len: u16,
    pub shape: Shape,
}

impl Row {
    /// Whether the two rows share a verse, here or in `org`.
    fn overlaps(&self, other: &Row) -> bool {
        let here = |r: &Row| if r.shape == Shape::Split { 1 } else { r.len };
        let there = |r: &Row| if r.shape == Shape::Merge { 1 } else { r.len };
        let meet = |a: u16, a_len: u16, b: u16, b_len: u16| a < b + b_len && b < a + a_len;
        let (a, b) = (&self.from, &other.from);
        let (x, y) = (&self.to, &other.to);
        (a.0 == b.0 && a.1 == b.1 && meet(a.2, here(self), b.2, here(other)))
            || (x.0 == y.0 && x.1 == y.1 && meet(x.2, there(self), y.2, there(other)))
    }
}

/// Rows the files get wrong, and what they evidently mean, keyed by scheme
/// and the row's key as written. Each is an unequal range pair that can only
/// be a typo. Any other unequal pair is an error.
///
/// - `vul` `DAG 3:52-23`: a backwards range; `org.json` itself pairs
///   S3Y 1:30-31 with DAG 3:52-53.
/// - `vul` `DAG 13:1-63` and `DAG 14:1-42`: whole chapters sent to their last
///   verse alone; they are Susanna and Bel, verse for verse.
/// - `rso` `PSA 89:2-6` to `PSA 90:1-6`: five verses onto six. The row before
///   already sends 89:0-1 to 90:0-1, so 89:2-6 is 90:2-6.
const ERRATA: [(&str, &str, &str, &str); 4] = [
    ("vul", "DAG 3:52-23", "DAG 3:52-53", "S3Y 1:30-31"),
    ("vul", "DAG 13:1-63", "DAG 13:1-63", "SUS 1:1-63"),
    ("vul", "DAG 14:1-42", "DAG 14:1-42", "BEL 1:1-42"),
    ("rso", "PSA 89:2-6", "PSA 89:2-6", "PSA 90:2-6"),
];

/// Rows dropped by name, each with why. `gen-canon` fails if one is no longer
/// there to drop.
///
/// - `vul` Jonah: `vul.json` counts it as `org` does (1 has 16 verses, 2 has
///   11), as the Vulgate does, but carries `eng.json`'s two rows, which assume
///   `eng`'s 17 and 10: read as written, every verse of vul's Jonah 2 would
///   be one off.
/// - `lxx` EXO 36:25-38: numbered as Brenton, who cuts 36:23 in two; `lxx` is
///   Rahlfs, who doesn't, so each is one verse short. `ADDED` has Rahlfs's.
const DROPPED: [(&str, &str); 16] = [
    ("vul", "JON 1:17"),
    ("vul", "JON 2:1-10"),
    ("lxx", "EXO 36:25"),
    ("lxx", "EXO 36:26"),
    ("lxx", "EXO 36:27"),
    ("lxx", "EXO 36:28"),
    ("lxx", "EXO 36:29"),
    ("lxx", "EXO 36:30"),
    ("lxx", "EXO 36:31"),
    ("lxx", "EXO 36:32"),
    ("lxx", "EXO 36:33"),
    ("lxx", "EXO 36:34"),
    ("lxx", "EXO 36:35"),
    ("lxx", "EXO 36:36"),
    ("lxx", "EXO 36:37"),
    ("lxx", "EXO 36:38"),
];

/// Rows the files lost, by scheme and source verse, each with every target
/// Paratext's `.vrs` lists, in order. A `.vrs` maps one verse to several with
/// several `X = A` lines, but `mappedVerses` is a JSON object whose keys
/// can't repeat, so each file kept only the last; `gen-canon` checks it is
/// still that last target and adds the rest.
const RESTORED: [(&str, &str, &[&str]); 79] = [
    ("eng", "PSA 51:0", &["PSA 51:1", "PSA 51:2"]),
    ("eng", "PSA 52:0", &["PSA 52:1", "PSA 52:2"]),
    ("eng", "PSA 54:0", &["PSA 54:1", "PSA 54:2"]),
    ("eng", "PSA 60:0", &["PSA 60:1", "PSA 60:2"]),
    ("ulb", "PSA 51:0", &["PSA 51:1", "PSA 51:2"]),
    ("ulb", "PSA 52:0", &["PSA 52:1", "PSA 52:2"]),
    ("ulb", "PSA 54:0", &["PSA 54:1", "PSA 54:2"]),
    ("ulb", "PSA 60:0", &["PSA 60:1", "PSA 60:2"]),
    ("rsc", "1CH 12:4", &["1CH 12:4", "1CH 12:5"]),
    ("rsc", "1KI 22:43", &["1KI 22:43", "1KI 22:44"]),
    ("rsc", "2CO 11:32", &["2CO 11:32", "2CO 11:33"]),
    ("rsc", "ISA 3:19", &["ISA 3:19", "ISA 3:20"]),
    ("rsc", "LEV 14:55", &["LEV 14:55", "LEV 14:56"]),
    ("rsc", "NUM 26:1", &["NUM 25:19", "NUM 26:1"]),
    ("rsc", "REV 13:1", &["REV 12:18", "REV 13:1"]),
    ("rso", "1CH 12:4", &["1CH 12:4", "1CH 12:5"]),
    ("rso", "1KI 22:43", &["1KI 22:43", "1KI 22:44"]),
    ("rso", "2CO 11:32", &["2CO 11:32", "2CO 11:33"]),
    ("rso", "ISA 3:19", &["ISA 3:19", "ISA 3:20"]),
    ("rso", "LEV 14:55", &["LEV 14:55", "LEV 14:56"]),
    ("rso", "NUM 26:1", &["NUM 25:19", "NUM 26:1"]),
    ("rso", "REV 13:1", &["REV 12:18", "REV 13:1"]),
    (
        "rso",
        "2CH 37:2",
        &["MAN 1:2", "MAN 1:3", "MAN 1:4", "MAN 1:5"],
    ),
    ("rso", "2CH 37:6", &["MAN 1:7", "MAN 1:8"]),
    ("rso", "2CH 37:7", &["MAN 1:8", "MAN 1:9"]),
    ("rso", "2CH 37:8", &["MAN 1:9", "MAN 1:10"]),
    ("rso", "2CH 37:10", &["MAN 1:10", "MAN 1:11"]),
    (
        "rso",
        "2CH 37:11",
        &["MAN 1:12", "MAN 1:13", "MAN 1:14", "MAN 1:15"],
    ),
    ("vul", "1CH 11:46", &["1CH 11:46", "1CH 11:47"]),
    ("vul", "1CH 12:4", &["1CH 12:4", "1CH 12:5"]),
    ("vul", "1CH 20:7", &["1CH 20:7", "1CH 20:8"]),
    ("vul", "1ES 1:4", &["1ES 1:3", "1ES 1:4"]),
    ("vul", "1ES 1:5", &["1ES 1:4", "1ES 1:5"]),
    ("vul", "1ES 1:10", &["1ES 1:10", "1ES 1:11"]),
    ("vul", "1ES 1:13", &["1ES 1:13", "1ES 1:14"]),
    ("vul", "1ES 2:13", &["1ES 2:9", "1ES 2:10"]),
    ("vul", "1ES 2:26", &["1ES 2:20", "1ES 2:21"]),
    ("vul", "1ES 2:27", &["1ES 2:21", "1ES 2:22"]),
    ("vul", "1ES 2:30", &["1ES 2:25", "1ES 2:26"]),
    ("vul", "1ES 3:17", &["1ES 3:16", "1ES 3:17"]),
    ("vul", "1ES 4:10", &["1ES 4:10", "1ES 4:11"]),
    ("vul", "1ES 4:33", &["1ES 4:33", "1ES 4:34"]),
    ("vul", "1ES 4:40", &["1ES 4:39", "1ES 4:40"]),
    ("vul", "1ES 5:58", &["1ES 5:56", "1ES 5:57"]),
    ("vul", "1ES 5:73", &["1ES 5:70", "1ES 5:71"]),
    ("vul", "1ES 8:6", &["1ES 8:5", "1ES 8:6"]),
    ("vul", "1ES 8:14", &["1ES 8:13", "1ES 8:14"]),
    ("vul", "1ES 8:20", &["1ES 8:19", "1ES 8:20"]),
    ("vul", "1ES 8:50", &["1ES 8:49", "1ES 8:50"]),
    ("vul", "1ES 8:86", &["1ES 8:83", "1ES 8:84"]),
    ("vul", "1MA 1:36", &["1MA 1:34", "1MA 1:35"]),
    ("vul", "ACT 7:55", &["ACT 7:55", "ACT 7:56"]),
    ("vul", "ACT 14:6", &["ACT 14:6", "ACT 14:7"]),
    ("vul", "EXO 40:13", &["EXO 40:13", "EXO 40:14", "EXO 40:15"]),
    ("vul", "EZK 2:9", &["EZK 2:9", "EZK 2:10"]),
    ("vul", "GEN 49:31", &["GEN 49:31", "GEN 49:32"]),
    ("vul", "GEN 50:22", &["GEN 50:22", "GEN 50:23"]),
    ("vul", "ISA 8:22", &["ISA 8:22", "ISA 8:23"]),
    ("vul", "ISA 9:20", &["ISA 9:19", "ISA 9:20"]),
    ("vul", "JDG 21:24", &["JDG 21:24", "JDG 21:25"]),
    ("vul", "JER 37:4", &["JER 37:4", "JER 37:5"]),
    ("vul", "JOB 42:16", &["JOB 42:16", "JOB 42:17"]),
    ("vul", "JOS 21:36", &["JOS 21:36", "JOS 21:37"]),
    ("vul", "JOS 21:37", &["JOS 21:38", "JOS 21:39"]),
    ("vul", "LEV 26:45", &["LEV 26:45", "LEV 26:46"]),
    ("vul", "MIC 5:11", &["MIC 5:10", "MIC 5:11"]),
    ("vul", "MRK 4:40", &["MRK 4:40", "MRK 4:41"]),
    ("vul", "NEH 3:30", &["NEH 3:30", "NEH 3:31"]),
    ("vul", "NEH 12:33", &["NEH 12:33", "NEH 12:34"]),
    ("vul", "NUM 11:34", &["NUM 11:34", "NUM 11:35"]),
    ("vul", "NUM 26:1", &["NUM 25:19", "NUM 26:1"]),
    ("vul", "PSA 14:3", &["PSA 15:2", "PSA 15:3"]),
    ("vul", "PSA 15:10", &["PSA 16:10", "PSA 16:11"]),
    ("vul", "PSA 43:22", &["PSA 44:22", "PSA 44:23"]),
    ("vul", "PSA 55:11", &["PSA 56:11", "PSA 56:12"]),
    ("vul", "PSA 145:2", &["PSA 146:1", "PSA 146:2"]),
    ("vul", "SNG 7:1", &["SNG 7:1", "SNG 7:2"]),
    ("vul", "WIS 19:12", &["WIS 19:12", "WIS 19:13"]),
    ("vul", "WIS 19:20", &["WIS 19:21", "WIS 19:22"]),
];

/// Chapter counts a file gets wrong: scheme, book, chapter, the count as
/// written, the count meant. `gen-canon` fails if the file no longer holds
/// the one written.
///
/// `lxx`'s EZR 11-23 is Nehemiah in the Hebrew's chapters: EZR 13 has 37
/// verses and its rows send `EZR 14:1-17` to `NEH 4:1-17` and `EZR 19:1-37`
/// to `NEH 9:1-37`. Its 23 and 38 are `eng`'s NEH 4 and 9, whose extra verses
/// are already in EZR 13 and 20.
const COUNTS: [(&str, &str, usize, u16, u16); 2] =
    [("lxx", "EZR", 14, 23, 17), ("lxx", "EZR", 19, 38, 37)];

/// Rows no file has, for one passage.
struct Addition {
    scheme: &'static str,
    why: &'static str,
    /// Where it is reported upstream, if it is.
    upstream: Option<&'static str>,
    rows: &'static [(&'static str, &'static str)],
}

/// `gen-canon` fails if the file has a row for any verse an added row covers,
/// on either side: upstream has then mapped the passage itself. How the `lxx`
/// passages were checked is in data/schemes/README.md.
const ADDED: [Addition; 10] = [
    Addition {
        scheme: "eng",
        why: "NA's 19:40 ends with eng's 19:41 (καὶ ταῦτα εἰπὼν ἀπέλυσεν τὴν ἐκκλησίαν)",
        upstream: None,
        rows: &[("ACT 19:40-41", "ACT 19:40")],
    },
    Addition {
        scheme: "eng",
        why: "eng has the KJV's 14 verses; NA joins its 13:12-13 as 13:12",
        upstream: None,
        rows: &[("2CO 13:12-13", "2CO 13:12"), ("2CO 13:14", "2CO 13:13")],
    },
    Addition {
        scheme: "lxx",
        why: "the LXX swaps 1 Kings 20 and 21; the file maps only its 21",
        upstream: Some("https://github.com/nida-institute/versification/issues/30"),
        rows: &[("1KI 20:1-29", "1KI 21:1-29")],
    },
    Addition {
        scheme: "lxx",
        why: "the LXX puts Solomon's own house (MT 7:1-12) after the temple's furnishings",
        upstream: None,
        rows: &[
            ("1KI 7:1-6", "1KI 7:13-18"),
            ("1KI 7:7", "1KI 7:21"),
            ("1KI 7:8-9", "1KI 7:19-20"),
            ("1KI 7:10-11", "1KI 7:23-24"),
            ("1KI 7:12", "1KI 7:26"),
            ("1KI 7:13", "1KI 7:25"),
            ("1KI 7:14-17", "1KI 7:27-30"),
            ("1KI 7:18-31", "1KI 7:32-45"),
            ("1KI 7:32", "1KI 7:47"),
            ("1KI 7:33", "1KI 7:46"),
            ("1KI 7:34-37", "1KI 7:48-51"),
            ("1KI 7:38", "1KI 7:1"),
            ("1KI 7:39-49", "1KI 7:2-12"),
            ("1KI 7:50", "1KI 7:1"),
        ],
    },
    Addition {
        scheme: "lxx",
        why: "the LXX counts Gad after Benjamin, not after Simeon",
        upstream: None,
        rows: &[
            ("NUM 1:24-35", "NUM 1:26-37"),
            ("NUM 1:36-37", "NUM 1:24-25"),
        ],
    },
    Addition {
        scheme: "lxx",
        why: "the LXX orders the tribes otherwise, and its 26:1 holds MT 25:19",
        upstream: None,
        rows: &[
            ("NUM 26:1", "NUM 25:19"),
            ("NUM 26:1", "NUM 26:1"),
            ("NUM 26:15-23", "NUM 26:19-27"),
            ("NUM 26:24-27", "NUM 26:15-18"),
            ("NUM 26:28-31", "NUM 26:44-47"),
            ("NUM 26:32-47", "NUM 26:28-43"),
        ],
    },
    Addition {
        scheme: "lxx",
        why: "the file maps 36:9-17 and 36:20 on, and skips these two rows of stones",
        upstream: None,
        rows: &[("EXO 36:18-19", "EXO 39:11-12")],
    },
    Addition {
        scheme: "lxx",
        why: "Rahlfs's numbering, for the file's Brenton rows in DROPPED",
        upstream: None,
        rows: &[("EXO 36:24-38", "EXO 39:17-31")],
    },
    Addition {
        scheme: "lxx",
        why: "the LXX tells the tabernacle's making in its own order",
        upstream: None,
        rows: &[
            ("EXO 37:1-2", "EXO 36:8-9"),
            ("EXO 37:3-6", "EXO 36:35-38"),
            ("EXO 37:7-21", "EXO 38:9-23"),
            ("EXO 38:1-3", "EXO 37:1-3"),
            ("EXO 38:4", "EXO 37:5"),
            ("EXO 38:5-9", "EXO 37:6-10"),
            ("EXO 38:12-13", "EXO 37:16-17"),
            ("EXO 38:17", "EXO 37:23"),
            ("EXO 38:22", "EXO 38:1"),
            ("EXO 38:23", "EXO 38:3"),
            ("EXO 38:24", "EXO 38:4-5"),
            ("EXO 38:25", "EXO 37:29"),
            ("EXO 38:26", "EXO 38:8"),
            ("EXO 38:27", "EXO 40:31-32"),
            ("EXO 39:1-8", "EXO 38:24-31"),
            ("EXO 39:10", "EXO 39:32"),
            ("EXO 39:12", "EXO 39:1"),
            ("EXO 39:13", "EXO 39:33"),
            ("EXO 39:14", "EXO 39:35"),
            ("EXO 39:16", "EXO 39:37"),
            ("EXO 39:17", "EXO 39:36"),
            ("EXO 39:18", "EXO 39:41"),
            ("EXO 39:19", "EXO 39:40"),
            ("EXO 39:20", "EXO 39:34"),
            ("EXO 39:22-23", "EXO 39:42-43"),
        ],
    },
    Addition {
        scheme: "lxx",
        why: "the LXX has MT 7:6-9 before MT 7:3-5",
        upstream: None,
        rows: &[("EZK 7:3-6", "EZK 7:6-9"), ("EZK 7:7-9", "EZK 7:3-5")],
    },
];

/// Paratext's codes for alternate Greek texts (Theodotion's Bel, Daniel and
/// Susanna; Judges B; Joshua A; Sinaiticus Tobit). `org`, `eng` and `lxx`
/// count them, but they are not USFM book identifiers, no `\id` can name
/// them and no mapping refers to them, so they are dropped. Any other code
/// outside books.tsv is an error.
const PARATEXT_ONLY: [&str; 6] = ["BLT", "DNT", "JDB", "JSA", "SST", "TBS"];

const KNOWN_KEYS: [&str; 6] = [
    "maxVerses",
    "excludedVerses",
    "mappedVerses",
    "partialVerses",
    "mergedVerses",
    "basedOn",
];

/// Reads every scheme. `book_order` is the book table's codes, in order: a
/// scheme's books are emitted in that order, and a code outside it is refused.
pub fn read(dir: &Path, book_order: &[String]) -> Result<Vec<Scheme>, String> {
    let mut on_disk: Vec<String> = std::fs::read_dir(dir)
        .map_err(|e| format!("reading {}: {e}", dir.display()))?
        .filter_map(Result::ok)
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.strip_suffix(".json").map(str::to_owned)
        })
        .collect();
    on_disk.sort();
    for name in &on_disk {
        if !ORDER.contains(&name.as_str()) {
            return Err(format!(
                "data/schemes/{name}.json is not in gen-canon's ORDER; add it there"
            ));
        }
    }
    ORDER
        .iter()
        .map(|&name| {
            let path = dir.join(format!("{name}.json"));
            let text = std::fs::read_to_string(&path)
                .map_err(|e| format!("reading {}: {e}", path.display()))?;
            read_one(name, &text, book_order).map_err(|e| format!("data/schemes/{name}.json: {e}"))
        })
        .collect()
}

fn read_one(name: &'static str, text: &str, book_order: &[String]) -> Result<Scheme, String> {
    let doc: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let doc = doc.as_object().ok_or("not a JSON object")?;
    if let Some(key) = doc.keys().find(|key| !KNOWN_KEYS.contains(&key.as_str())) {
        return Err(format!("unknown top-level key {key:?}"));
    }
    if doc.contains_key("basedOn") {
        return Err("basedOn is not supported; write the scheme out in full".to_owned());
    }

    let max = doc
        .get("maxVerses")
        .and_then(Value::as_object)
        .ok_or("no maxVerses object")?;
    let mut books = Vec::new();
    for code in max.keys() {
        if !book_order.contains(code) && !PARATEXT_ONLY.contains(&code.as_str()) {
            return Err(format!(
                "maxVerses names {code:?}, which is not in books.tsv"
            ));
        }
    }
    for code in book_order {
        let Some(chapters) = max.get(code) else {
            continue;
        };
        let chapters = chapters
            .as_array()
            .ok_or_else(|| format!("maxVerses.{code} is not an array"))?;
        let mut counts = chapters
            .iter()
            .enumerate()
            .map(|(at, n)| count(n).ok_or_else(|| format!("maxVerses.{code}[{at}] is {n}")))
            .collect::<Result<Vec<u16>, String>>()?;
        for (_, book, chapter, wrong, right) in COUNTS
            .iter()
            .filter(|(scheme, book, ..)| *scheme == name && book == code)
        {
            match counts.get_mut(chapter - 1) {
                Some(count) if count == wrong => *count = *right,
                _ => {
                    return Err(format!(
                        "maxVerses {book} {chapter} is no longer {wrong}; COUNTS is stale"
                    ));
                }
            }
        }
        if counts.is_empty() {
            return Err(format!("maxVerses.{code} has no chapters"));
        }
        books.push((code.clone(), counts));
    }

    let mut excluded = Vec::new();
    if let Some(list) = doc.get("excludedVerses") {
        let list = list.as_array().ok_or("excludedVerses is not an array")?;
        for reference in list {
            let reference = reference
                .as_str()
                .ok_or_else(|| format!("excludedVerses holds {reference}"))?;
            let (code, chapter, verse) = bcv(reference)
                .ok_or_else(|| format!("excludedVerses holds {reference:?}, not \"BBB c:v\""))?;
            let last = books
                .iter()
                .find(|(book, _)| *book == code)
                .and_then(|(_, counts)| counts.get(usize::from(chapter).checked_sub(1)?));
            if last.is_none_or(|&last| verse > last) {
                return Err(format!(
                    "excludedVerses holds {reference:?}, outside maxVerses"
                ));
            }
            excluded.push((code, chapter, verse));
        }
    }
    excluded.sort();
    excluded.dedup();

    let mut rows = Vec::new();
    if name != "org"
        && let Some(mapped) = doc.get("mappedVerses")
    {
        let mapped = mapped.as_object().ok_or("mappedVerses is not an object")?;
        let mut used = 0;
        let mut dropped = 0;
        for (key, value) in mapped {
            let value = value
                .as_str()
                .ok_or_else(|| format!("mappedVerses.{key} is {value}"))?;
            if DROPPED.contains(&(name, key.as_str())) {
                dropped += 1;
                continue;
            }
            let (key, value) = match ERRATA
                .iter()
                .find(|(scheme, wrong, _, _)| *scheme == name && wrong == key)
            {
                Some((_, _, key, value)) => {
                    used += 1;
                    (*key, *value)
                }
                None => (key.as_str(), value),
            };
            let row = mapped_row(key, value, book_order)
                .map_err(|e| format!("mappedVerses {key:?}: {value:?}: {e}"))?;
            rows.push(row);
        }
        let to_drop = DROPPED.iter().filter(|(scheme, _)| *scheme == name).count();
        if dropped != to_drop {
            return Err(format!(
                "{to_drop} rows to drop but {dropped} found; one has been fixed upstream?"
            ));
        }
        let listed = ERRATA.iter().filter(|(scheme, ..)| *scheme == name).count();
        if used != listed {
            return Err(format!(
                "{listed} errata listed but {used} found; one has been fixed upstream?"
            ));
        }
        for (_, from, targets) in RESTORED.iter().filter(|(scheme, ..)| *scheme == name) {
            let (last, rest) = targets.split_last().expect("a restored row has targets");
            if mapped.get(*from).and_then(Value::as_str) != Some(*last) {
                return Err(format!(
                    "mappedVerses {from:?} is no longer {last:?}; RESTORED is stale"
                ));
            }
            for to in rest {
                rows.push(
                    mapped_row(from, to, book_order)
                        .map_err(|e| format!("RESTORED {from:?}: {to:?}: {e}"))?,
                );
            }
        }
        let upstream_rows = rows.len();
        for added in ADDED.iter().filter(|added| added.scheme == name) {
            for (from, to) in added.rows {
                let row = mapped_row(from, to, book_order)
                    .map_err(|e| format!("ADDED {from:?}: {to:?}: {e}"))?;
                if let Some(theirs) = rows[..upstream_rows].iter().find(|r| r.overlaps(&row)) {
                    return Err(format!(
                        "ADDED {from:?}: {to:?} is stale: mappedVerses now has {theirs:?} \
                         (added because {}; upstream: {})",
                        added.why,
                        added.upstream.unwrap_or("not reported")
                    ));
                }
                rows.push(row);
            }
        }
    }
    rows.sort();

    Ok(Scheme {
        name,
        books,
        excluded,
        rows,
    })
}

/// One row, as `"BBB c:v[-v]"` or `"BBB c:v<part>"` on each side.
fn mapped_row(key: &str, value: &str, book_order: &[String]) -> Result<Row, String> {
    let (from_book, from_chapter, from_first, from_last, from_part) =
        range(key).ok_or("the key is not \"BBB c:v[-v]\"")?;
    let (to_book, to_chapter, to_first, to_last, to_part) =
        range(value).ok_or("the value is not \"BBB c:v[-v]\"")?;
    for book in [&from_book, &to_book] {
        if !book_order.contains(book) {
            return Err(format!("{book} is not in books.tsv"));
        }
    }
    if from_part.is_some() {
        return Err("a part on the scheme's side is not supported".to_owned());
    }
    let from_len = from_last + 1 - from_first;
    let to_len = to_last + 1 - to_first;
    let (len, shape) = match (from_len, to_len) {
        (a, b) if a == b => (a, Shape::Parallel),
        (a, 1) => (a, Shape::Merge),
        (1, b) => (b, Shape::Split),
        (a, b) => {
            return Err(format!(
                "{a} verses onto {b}; add it to ERRATA if it is a typo"
            ));
        }
    };
    if to_part.is_some() && to_len != 1 {
        return Err("a part on a range".to_owned());
    }
    Ok(Row {
        from: (from_book, from_chapter, from_first),
        to: (to_book, to_chapter, to_first, to_part),
        len,
        shape,
    })
}

/// `"PSA 3:0-8"` → `("PSA", 3, 0, 8, None)`; `"ESG 4:17c"` → `(.., 17, 17, Some('c'))`.
/// A backwards range is refused.
fn range(text: &str) -> Option<(String, u16, u16, u16, Option<char>)> {
    let (book, rest) = text.split_once(' ')?;
    if book.len() != 3 {
        return None;
    }
    let (chapter, verses) = rest.split_once(':')?;
    let chapter = chapter.parse().ok()?;
    let (first, last) = match verses.split_once('-') {
        Some((first, last)) => (first, Some(last)),
        None => (verses, None),
    };
    let (first, part) = match first.strip_suffix(|c: char| c.is_ascii_lowercase()) {
        Some(digits) => (digits, first.chars().last()),
        None => (first, None),
    };
    let first: u16 = first.parse().ok()?;
    let last: u16 = match last {
        Some(last) if part.is_none() => last.parse().ok()?,
        Some(_) => return None,
        None => first,
    };
    (last >= first).then(|| (book.to_owned(), chapter, first, last, part))
}

/// A count, written as a number or (as nida writes them) a decimal string.
/// Zero is refused: no scheme has an empty chapter.
fn count(value: &Value) -> Option<u16> {
    let n = match value {
        Value::Number(n) => u16::try_from(n.as_u64()?).ok()?,
        Value::String(s) => s.parse().ok()?,
        _ => return None,
    };
    (n > 0).then_some(n)
}

/// `"MAT 17:21"` → `("MAT", 17, 21)`.
fn bcv(reference: &str) -> Option<(String, u16, u16)> {
    let (code, rest) = reference.split_once(' ')?;
    let (chapter, verse) = rest.split_once(':')?;
    (code.len() == 3).then_some(())?;
    Some((code.to_owned(), chapter.parse().ok()?, verse.parse().ok()?))
}

pub fn rust(schemes: &[Scheme], header: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// {header}\n");
    out.push_str("use mise::books::BookKey;\n\nuse crate::map::{Row, Shape};\nuse crate::scheme::Scheme;\n\n");
    out.push_str("#[rustfmt::skip]\npub(crate) static SCHEMES: &[Scheme] = &[\n");
    for scheme in schemes {
        let upper = scheme.name.to_ascii_uppercase();
        let _ = writeln!(
            out,
            "    Scheme::builtin({:?}, {upper}_BOOKS, {upper}_EXCLUDED, {upper}_ROWS, {upper}_BY_TARGET),",
            scheme.name
        );
    }
    out.push_str("];\n");
    for scheme in schemes {
        let upper = scheme.name.to_ascii_uppercase();
        let _ = writeln!(
            out,
            "\n#[rustfmt::skip]\nstatic {upper}_BOOKS: &[(BookKey, &[u16])] = &["
        );
        for (code, counts) in &scheme.books {
            let _ = writeln!(out, "    (BookKey::new(*b{code:?}), &[{}]),", join(counts));
        }
        out.push_str("];\n");
        let _ = write!(
            out,
            "\n#[rustfmt::skip]\nstatic {upper}_EXCLUDED: &[([u8; 3], u16, u16)] = &["
        );
        if scheme.excluded.is_empty() {
            out.push_str("];\n");
        } else {
            out.push('\n');
            for (code, chapter, verse) in &scheme.excluded {
                let _ = writeln!(out, "    (*b{code:?}, {chapter}, {verse}),");
            }
            out.push_str("];\n");
        }
        let _ = write!(out, "\n#[rustfmt::skip]\nstatic {upper}_ROWS: &[Row] = &[");
        if !scheme.rows.is_empty() {
            out.push('\n');
        }
        for row in &scheme.rows {
            let (fb, fc, fv) = &row.from;
            let (tb, tc, tv, part) = &row.to;
            let part = part.map_or("None".to_owned(), |p| format!("Some({p:?})"));
            let _ = writeln!(
                out,
                "    Row::new(*b{fb:?}, {fc}, {fv}, *b{tb:?}, {tc}, {tv}, {part}, {}, Shape::{:?}),",
                row.len, row.shape
            );
        }
        out.push_str("];\n");
        let mut by_target: Vec<usize> = (0..scheme.rows.len()).collect();
        by_target.sort_by_key(|&at| &scheme.rows[at].to);
        let index: Vec<String> = by_target.iter().map(usize::to_string).collect();
        let _ = writeln!(
            out,
            "\n#[rustfmt::skip]\nstatic {upper}_BY_TARGET: &[u16] = &[{}];",
            index.join(", ")
        );
    }
    out
}

pub fn typescript(schemes: &[Scheme], header: &str, json: fn(&str) -> String) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "// {header}\n");
    let names: Vec<String> = schemes.iter().map(|s| json(s.name)).collect();
    let _ = writeln!(out, "export type SchemeName = {};\n", names.join(" | "));
    let _ = writeln!(
        out,
        "export const SCHEME_NAMES: readonly SchemeName[] = [{}];\n",
        names.join(", ")
    );
    out.push_str("/** Per scheme, each book's last verse per chapter, chapter 1 first. */\n");
    out.push_str(
        "export const VERSE_COUNTS: Readonly<Record<SchemeName, ReadonlyMap<string, readonly number[]>>> = {\n",
    );
    for scheme in schemes {
        let _ = writeln!(out, "  {}: new Map([", scheme.name);
        for (code, counts) in &scheme.books {
            let _ = writeln!(out, "    [{}, [{}]],", json(code), join(counts));
        }
        out.push_str("  ]),\n");
    }
    out.push_str("};\n\n");
    out.push_str("/** Per scheme, the verses it omits on purpose, as `\"MAT 17:21\"`. */\n");
    out.push_str("export const EXCLUDED: Readonly<Record<SchemeName, ReadonlySet<string>>> = {\n");
    for scheme in schemes {
        let refs: Vec<String> = scheme
            .excluded
            .iter()
            .map(|(code, chapter, verse)| json(&format!("{code} {chapter}:{verse}")))
            .collect();
        let _ = writeln!(out, "  {}: new Set([{}]),", scheme.name, refs.join(", "));
    }
    out.push_str("};\n");
    out
}

fn join(counts: &[u16]) -> String {
    counts
        .iter()
        .map(u16::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The committed `lxx.json`, with one mapping row more.
    fn lxx_with(key: &str, value: &str) -> Result<Scheme, String> {
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/schemes/lxx.json");
        let mut doc: Value =
            serde_json::from_str(&std::fs::read_to_string(path).expect("lxx.json")).unwrap();
        let books = concat!(env!("CARGO_MANIFEST_DIR"), "/../data/books.tsv");
        let codes: Vec<String> = std::fs::read_to_string(books)
            .expect("books.tsv")
            .lines()
            .filter_map(|line| line.split('\t').find(|cell| is_code(cell)))
            .map(str::to_owned)
            .collect();
        doc["mappedVerses"][key] = value.into();
        read_one("lxx", &doc.to_string(), &codes)
    }

    fn is_code(cell: &str) -> bool {
        cell.len() == 3
            && cell.bytes().any(|b| b.is_ascii_uppercase())
            && cell
                .bytes()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit())
    }

    #[test]
    fn an_upstream_row_over_an_added_one_is_an_error() {
        assert!(lxx_with("GEN 1:1", "GEN 1:1").is_ok());
        for (key, value) in [
            ("1KI 20:1-29", "1KI 21:1-29"), // the same row
            ("1KI 20:7", "1KI 21:7"),       // part of it
            ("GEN 1:1", "EZK 7:4"),         // only its target
        ] {
            let error = lxx_with(key, value).err().expect("an overlap");
            assert!(error.contains("is stale"), "{error}");
        }
        let error = lxx_with("1KI 20:7", "1KI 21:7").err().unwrap();
        assert!(error.contains("issues/30"), "{error}");
    }
}
