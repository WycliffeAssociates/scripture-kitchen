//! ```text
//! MACULA rows + TIPNR entities + licence lines  →  one slim pack (layout: README.md)
//!                                         full: →  the same sections, then fields, values, cells
//! ```

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;

use recipe::layout::*;
use recipe::{Testament, VerseId};

use crate::tipnr::Tipnr;
use crate::tsv::{Columns, Row, strong_key};

#[derive(Default)]
pub struct Stats {
    pub name_tokens: usize,
    pub gentilic_tokens: usize,
    pub grouped_lemmas: usize,
    pub matched: usize,
    pub ambiguous: usize,
    /// Per lemma id, the name tokens no entity claimed.
    pub unmatched: BTreeMap<u16, usize>,
    pub reordered: bool,
    /// The TSV row of each token.
    pub order: Vec<usize>,
    /// Per full column: distinct values, cell width, rows NFC changed.
    pub columns: Vec<(&'static str, usize, usize, usize)>,
}

#[derive(Default)]
struct Strings {
    blob: Vec<u8>,
    seen: BTreeMap<String, (u32, u32)>,
}

impl Strings {
    fn put(&mut self, text: &str, out: &mut Vec<u8>) {
        let (offset, len) = *self.seen.entry(text.to_owned()).or_insert_with(|| {
            let at = (self.blob.len() as u32, text.len() as u32);
            self.blob.extend_from_slice(text.as_bytes());
            at
        });
        out.extend_from_slice(&offset.to_le_bytes());
        out.extend_from_slice(&len.to_le_bytes());
    }
}

fn table<'a>(values: impl Iterator<Item = &'a str>) -> Vec<&'a str> {
    let mut all: Vec<&str> = values.collect();
    all.sort_unstable();
    all.dedup();
    all
}

pub fn nfc(text: &str) -> String {
    if text.is_ascii() {
        text.to_owned()
    } else {
        text.nfc().collect()
    }
}

const fn cell_width(values: usize) -> usize {
    match values {
        1 => 0,
        2..=256 => 1,
        257..=65536 => 2,
        _ => 4,
    }
}

fn has_ln_domain(row: &Row, domain: &str) -> bool {
    row.ln
        .split_whitespace()
        .any(|code| code.split('.').next() == Some(domain))
}

/// Nouns, verbs, adjectives, adverbs and numbers, without negation, affirmation
/// and demonstratives: Hebrew by `pos`, Greek by `class` less Louw–Nida 69.
fn is_content(testament: Testament, row: &Row) -> bool {
    match testament {
        Testament::Old => matches!(row.pos, "noun" | "verb" | "adjective" | "adverb"),
        Testament::New => {
            matches!(row.class, "noun" | "verb" | "adj" | "adv" | "num")
                && !has_ln_domain(row, "69")
        }
    }
}

/// Peoples and places named by an adjective or common noun (Israelite,
/// Nazarene): Hebrew's `gentilic`, Greek's Louw–Nida 93 when not proper.
fn is_gentilic(testament: Testament, row: &Row) -> bool {
    match testament {
        Testament::Old => row.kind == "gentilic",
        Testament::New => row.kind != "proper" && has_ln_domain(row, "93"),
    }
}

/// `n40001001001` → word 1; `o010010050031ה` → word 3, morpheme 1, implied:
/// `word << 4 | morpheme << 1 | implied`. The chapter and verse must be the row's.
fn macula_code(testament: Testament, row: &Row) -> Result<u16, String> {
    let bad = || format!("{}: MACULA id {:?} is not this verse's", row.verse, row.id);
    let (prefix, digits) = match testament {
        Testament::New => ('n', 11),
        Testament::Old => ('o', 12),
    };
    let rest = row.id.strip_prefix(prefix).ok_or_else(bad)?;
    let (number, implied) = match rest.strip_suffix('ה') {
        Some(number) if testament == Testament::Old => (number, true),
        _ => (rest, false),
    };
    if number.len() != digits || !number.bytes().all(|b| b.is_ascii_digit()) {
        return Err(bad());
    }
    let at = |from: usize, to: usize| number[from..to].parse::<u16>().map_err(|_| bad());
    if (at(2, 5)?, at(5, 8)?) != (row.verse.chapter(), row.verse.verse()) {
        return Err(bad());
    }
    let word = at(8, 11)?;
    let morpheme = if digits == 12 { at(11, 12)? } else { 0 };
    if word == 0
        || word >= 1 << (16 - MACULA_WORD_SHIFT)
        || morpheme > MACULA_MORPHEME_MASK
        || (testament == Testament::Old && morpheme == 0)
    {
        return Err(bad());
    }
    Ok(word << MACULA_WORD_SHIFT
        | morpheme << MACULA_MORPHEME_SHIFT
        | if implied { MACULA_IMPLIED } else { 0 })
}

fn index_of(table: &[&str], value: &str) -> usize {
    table
        .binary_search(&value)
        .expect("the table holds every value")
}

pub fn build(
    testament: Testament,
    cols: &Columns,
    rows: &[Row],
    tipnr: &Tipnr,
    licences: &[String],
    full: bool,
) -> Result<(Vec<u8>, Stats), String> {
    let mut stats = Stats::default();

    let mut runs: Vec<(VerseId, Vec<usize>)> = Vec::new();
    for (at, row) in rows.iter().enumerate() {
        match runs.last_mut() {
            Some((verse, members)) if *verse == row.verse => members.push(at),
            _ => runs.push((row.verse, vec![at])),
        }
    }
    stats.reordered = !runs.is_sorted_by_key(|r| r.0);
    runs.sort_by_key(|r| r.0);
    if let Some(pair) = runs.windows(2).find(|p| p[0].0 == p[1].0) {
        return Err(format!("{} is split across the TSV", pair[0].0));
    }
    let order: Vec<usize> = runs.iter().flat_map(|r| r.1.iter().copied()).collect();

    let mut ids: BTreeMap<&str, u16> = BTreeMap::new();
    let mut lemma_rows: Vec<(&str, String, BTreeMap<&str, u32>, u32)> =
        vec![("", String::new(), BTreeMap::new(), 0)];
    let mut row_lemma = vec![0u16; rows.len()];
    for &at in &order {
        let row = &rows[at];
        let next = u16::try_from(lemma_rows.len()).map_err(|_| "over 65,535 lemmas")?;
        let id = *ids.entry(row.strong).or_insert_with(|| {
            lemma_rows.push((row.strong, nfc(row.lemma), BTreeMap::new(), 0));
            next
        });
        let entry = &mut lemma_rows[usize::from(id)];
        *entry.2.entry(row.gloss).or_insert(0) += 1;
        entry.3 += 1;
        row_lemma[at] = id;
    }

    let mut first_with: BTreeMap<&str, u16> = BTreeMap::new();
    let groups: Vec<u16> = lemma_rows
        .iter()
        .enumerate()
        .map(|(id, (_, lemma, _, _))| {
            let id = id as u16;
            match testament {
                Testament::New if id != 0 => *first_with.entry(lemma.as_str()).or_insert(id),
                _ => id,
            }
        })
        .collect();
    stats.grouped_lemmas = groups
        .iter()
        .enumerate()
        .filter(|(id, g)| usize::from(**g) != *id)
        .count();

    let classes = table(rows.iter().map(|r| r.class));
    let roles = table(rows.iter().map(|r| r.role));
    if classes.len() > 16 || roles.len() > 16 {
        return Err("over 16 classes or roles".to_owned());
    }
    let dim_values: Vec<Vec<&str>> = (0..cols.dims.len())
        .map(|d| table(rows.iter().map(|r| r.dims[d])))
        .collect();
    if dim_values.iter().any(|v| v.len() > 256) {
        return Err("a dimension with over 256 values".to_owned());
    }

    let mut morph_ids: BTreeMap<(&str, &[&str]), u16> = BTreeMap::new();
    let mut morph_rows: Vec<&Row> = Vec::new();
    let mut token_morph = Vec::with_capacity(rows.len());
    for &at in &order {
        let row = &rows[at];
        let next = u16::try_from(morph_rows.len()).map_err(|_| "over 65,535 morphs")?;
        let id = *morph_ids.entry((row.tag, &row.dims)).or_insert_with(|| {
            morph_rows.push(row);
            next
        });
        token_morph.push(id);
    }

    let prefix = match testament {
        Testament::New => 'G',
        Testament::Old => 'H',
    };
    let mut names: Vec<(u32, u16)> = Vec::new();
    let mut seen_in_verse: BTreeMap<String, u8> = BTreeMap::new();
    let mut verse_now = None;
    for (token, &at) in order.iter().enumerate() {
        let row = &rows[at];
        if verse_now != Some(row.verse) {
            verse_now = Some(row.verse);
            seen_in_verse.clear();
        }
        let key = strong_key(prefix, row.strong);
        let ordinal = {
            let n = seen_in_verse.entry(key.clone()).or_insert(0);
            *n = n.saturating_add(1);
            *n
        };
        if row.kind != "proper" {
            continue;
        }
        stats.name_tokens += 1;
        let mut found: Vec<u16> = tipnr
            .refs
            .get(&(row.verse, key))
            .into_iter()
            .flatten()
            .filter(|(o, _)| o.is_none_or(|o| o == ordinal))
            .map(|(_, e)| *e)
            .collect();
        found.sort_unstable();
        found.dedup();
        match found[..] {
            [entity] => {
                stats.matched += 1;
                names.push((token as u32, entity));
            }
            [] => *stats.unmatched.entry(row_lemma[at]).or_insert(0) += 1,
            _ => stats.ambiguous += 1,
        }
    }

    let mut s = Strings::default();
    let count = SECTION_COUNT + if full { FULL_SECTION_COUNT } else { 0 };
    let mut sections: Vec<Vec<u8>> = vec![Vec::new(); count];
    let put = |s: &mut Strings, section: &mut Vec<u8>, text: &str| s.put(text, section);

    for licence in licences {
        put(&mut s, &mut sections[Section::Licences as usize], licence);
    }
    let mut tables: Vec<Vec<&str>> = vec![classes.clone(), roles.clone(), cols.dims.to_vec()];
    tables.extend(dim_values.iter().cloned());
    let mut start = 0u32;
    for t in &tables {
        sections[Section::Tables as usize].extend_from_slice(&start.to_le_bytes());
        start += t.len() as u32;
        for code in t {
            put(&mut s, &mut sections[Section::Codes as usize], code);
        }
    }
    sections[Section::Tables as usize].extend_from_slice(&start.to_le_bytes());

    for ((strong, lemma, glosses, count), group) in lemma_rows.iter().zip(&groups) {
        let gloss = glosses
            .iter()
            .max_by_key(|(g, n)| (**n, std::cmp::Reverse(**g)))
            .map_or("", |(g, _)| *g);
        let out = &mut sections[Section::Lemmas as usize];
        let mut rec = Vec::new();
        put(&mut s, &mut rec, strong);
        put(&mut s, &mut rec, &nfc(gloss));
        put(&mut s, &mut rec, lemma);
        rec.extend_from_slice(&count.to_le_bytes());
        rec.extend_from_slice(&group.to_le_bytes());
        rec.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&rec);
    }

    for row in &morph_rows {
        let mut rec = Vec::new();
        put(&mut s, &mut rec, row.tag);
        for (d, value) in row.dims.iter().enumerate() {
            rec.push(index_of(&dim_values[d], value) as u8);
        }
        rec.resize(morph_bytes(cols.dims.len()), 0);
        sections[Section::Morphs as usize].extend_from_slice(&rec);
    }

    let mut first = 0u32;
    for (verse, members) in &runs {
        sections[Section::Verses as usize].extend_from_slice(&verse.get().to_le_bytes());
        sections[Section::Starts as usize].extend_from_slice(&first.to_le_bytes());
        first += members.len() as u32;
    }
    sections[Section::Starts as usize].extend_from_slice(&first.to_le_bytes());

    for (token, &at) in order.iter().enumerate() {
        let row = &rows[at];
        sections[Section::LemmaColumn as usize].extend_from_slice(&row_lemma[at].to_le_bytes());
        sections[Section::MorphColumn as usize]
            .extend_from_slice(&token_morph[token].to_le_bytes());
        let code = index_of(&classes, row.class) | index_of(&roles, row.role) << 4;
        sections[Section::ClassRole as usize].push(code as u8);
        let gentilic = is_gentilic(testament, row);
        stats.gentilic_tokens += usize::from(gentilic);
        let flags = if is_content(testament, row) {
            FLAG_CONTENT
        } else {
            0
        } | if row.kind == "proper" { FLAG_NAME } else { 0 }
            | if gentilic { FLAG_GENTILIC } else { 0 };
        sections[Section::Flags as usize].push(flags);
        sections[Section::MaculaColumn as usize]
            .extend_from_slice(&macula_code(testament, row)?.to_le_bytes());
    }

    for (token, entity) in &names {
        let out = &mut sections[Section::Names as usize];
        out.extend_from_slice(&token.to_le_bytes());
        out.extend_from_slice(&entity.to_le_bytes());
        out.extend_from_slice(&[0, 0]);
    }

    let mut dstrong_at = 0u32;
    for entity in &tipnr.entities {
        let mut rec = Vec::new();
        put(&mut s, &mut rec, &entity.ustrong);
        put(&mut s, &mut rec, &entity.name);
        rec.extend_from_slice(&dstrong_at.to_le_bytes());
        rec.extend_from_slice(&(entity.dstrongs.len() as u32).to_le_bytes());
        sections[Section::Entities as usize].extend_from_slice(&rec);
        for d in &entity.dstrongs {
            put(&mut s, &mut sections[Section::Dstrongs as usize], d);
        }
        dstrong_at += entity.dstrongs.len() as u32;
    }
    if full {
        for (c, name) in cols.full.iter().enumerate() {
            let mut changed = 0;
            let cells: Vec<String> = order
                .iter()
                .map(|&at| {
                    let value = nfc(rows[at].full[c]);
                    changed += usize::from(value != rows[at].full[c]);
                    value
                })
                .collect();
            let mut values: Vec<&str> = cells.iter().map(String::as_str).collect();
            values.push("");
            let values = table(values.into_iter());
            let width = cell_width(values.len());
            let first = sections[Section::Values as usize].len() / STR_BYTES;
            for value in &values {
                put(&mut s, &mut sections[Section::Values as usize], value);
            }
            let column = &mut sections[Section::Cells as usize];
            column.resize(align(column.len()), 0);
            let at = column.len();
            for value in &cells {
                let code = index_of(&values, value) as u32;
                column.extend_from_slice(&code.to_le_bytes()[..width]);
            }
            let mut rec = Vec::new();
            put(&mut s, &mut rec, name);
            for n in [first, values.len(), width, at] {
                rec.extend_from_slice(&(n as u32).to_le_bytes());
            }
            sections[Section::Fields as usize].extend_from_slice(&rec);
            stats.columns.push((*name, values.len(), width, changed));
        }
    }
    sections[Section::Strings as usize] = s.blob;
    stats.order = order;

    let mut out = vec![0u8; if full { FULL_BODY_START } else { BODY_START }];
    for (at, section) in sections.iter().enumerate() {
        out.resize(align(out.len()), 0);
        let offset = out.len() as u32;
        out[HEADER_BYTES + 8 * at..HEADER_BYTES + 8 * at + 4]
            .copy_from_slice(&offset.to_le_bytes());
        out[HEADER_BYTES + 8 * at + 4..HEADER_BYTES + 8 * at + 8]
            .copy_from_slice(&(section.len() as u32).to_le_bytes());
        out.extend_from_slice(section);
    }
    let total = out.len() as u32;
    if full {
        out[AT_FULL_SECTIONS..AT_FULL_SECTIONS + 4]
            .copy_from_slice(&(FULL_SECTION_COUNT as u32).to_le_bytes());
    }
    out[..8].copy_from_slice(&MAGIC);
    out[AT_SCHEMA..AT_SCHEMA + 2].copy_from_slice(&SCHEMA.to_le_bytes());
    out[AT_TESTAMENT] = testament as u8;
    out[AT_DIMS] = cols.dims.len() as u8;
    out[AT_VERSIFICATION..AT_VERSIFICATION + 3].copy_from_slice(b"org");
    for (at, n) in [
        (AT_TOKENS, stats.order.len()),
        (AT_VERSES, runs.len()),
        (AT_LEMMAS, lemma_rows.len()),
        (AT_MORPHS, morph_rows.len()),
        (AT_ENTITIES, tipnr.entities.len()),
        (AT_NAMES, names.len()),
        (AT_LICENCES, licences.len()),
        (AT_FILE_BYTES, total as usize),
    ] {
        out[at..at + 4].copy_from_slice(&(n as u32).to_le_bytes());
    }
    Ok((out, stats))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GREEK: &str = include_str!("../../fixtures/macula-greek.tsv");

    #[test]
    fn verses_out_of_order_in_the_tsv_give_the_same_pack() {
        let mut lines: Vec<&str> = GREEK.lines().collect();
        let luke = lines
            .iter()
            .position(|l| l.contains("\tLUK 3:36!"))
            .unwrap();
        let moved: Vec<&str> = lines.drain(luke..).collect();
        lines.splice(1..1, moved);
        let shuffled = lines.join("\n");
        let build_from = |text: &str| {
            let rows = crate::tsv::read(text, &crate::tsv::GREEK).unwrap();
            build(
                Testament::New,
                &crate::tsv::GREEK,
                &rows,
                &Tipnr::default(),
                &[],
                false,
            )
            .unwrap()
        };
        let (bytes, stats) = build_from(&shuffled);
        assert!(stats.reordered);
        assert!(bytes == build_from(GREEK).0);
    }

    fn row<'a>(class: &'a str, pos: &'a str, kind: &'a str, ln: &'a str) -> Row<'a> {
        Row {
            verse: VerseId::parse("MAT 1:1").unwrap(),
            id: "n40001001001",
            strong: "1",
            lemma: "",
            gloss: "",
            class,
            role: "",
            kind,
            ln,
            pos,
            tag: "",
            dims: Vec::new(),
            full: Vec::new(),
        }
    }

    #[test]
    fn macula_ids_pack_word_morpheme_and_implied() {
        let at = |verse: &str, id: &'static str, testament| {
            let mut r = row("", "", "", "");
            r.verse = VerseId::parse(verse).unwrap();
            r.id = id;
            macula_code(testament, &r)
        };
        let (new, old) = (Testament::New, Testament::Old);
        assert_eq!(at("MAT 1:1", "n40001001001", new), Ok(1 << 4));
        assert_eq!(at("GEN 1:5", "o010010050031", old), Ok(3 << 4 | 1 << 1));
        assert_eq!(
            at("GEN 1:5", "o010010050031ה", old),
            Ok(3 << 4 | 1 << 1 | 1)
        );
        assert!(at("MAT 1:2", "n40001001001", new).is_err());
        assert!(at("GEN 1:5", "o010010050030", old).is_err());
        assert!(at("MAT 1:1", "n40001001001ה", new).is_err());
        assert!(at("GEN 1:5", "o01001005003", old).is_err());
    }

    #[test]
    fn negation_is_not_content_in_either_testament() {
        let (new, old) = (Testament::New, Testament::Old);
        assert!(!is_content(new, &row("adv", "", "", "69.3")));
        assert!(is_content(new, &row("adv", "", "", "67.38")));
        assert!(!is_content(old, &row("adv", "particle", "negative", "")));
        assert!(!is_content(
            old,
            &row("adj", "pronoun", "demonstrative", "")
        ));
        assert!(is_content(old, &row("noun", "noun", "common", "")));
    }

    #[test]
    fn gentilics_are_ln_93_in_greek_and_typed_in_hebrew() {
        let (new, old) = (Testament::New, Testament::Old);
        assert!(is_gentilic(new, &row("adj", "", "", "93.411")));
        assert!(!is_gentilic(new, &row("noun", "", "proper", "93.169")));
        assert!(is_gentilic(old, &row("noun", "noun", "gentilic", "")));
        assert!(!is_gentilic(old, &row("noun", "noun", "proper", "")));
    }

    #[test]
    fn greek_ids_with_one_lemma_in_two_byte_forms_share_a_group() {
        let mut lines: Vec<String> = GREEK.lines().map(str::to_owned).collect();
        let copy = lines[1]
            .replace("\tβίβλος\t", "\tβ\u{1f77}βλος\t")
            .replace("\t976\t", "\t9760\t");
        assert_ne!(copy, lines[1]);
        lines.insert(2, copy);
        let text = lines.join("\n");
        let rows = crate::tsv::read(&text, &crate::tsv::GREEK).unwrap();
        let (bytes, stats) = build(
            Testament::New,
            &crate::tsv::GREEK,
            &rows,
            &Tipnr::default(),
            &[],
            false,
        )
        .unwrap();
        let pack = recipe::Recipe::open(&bytes).unwrap();
        let ids: Vec<u16> = (1..pack.meta().lemmas as u16)
            .filter(|id| pack.lemma(*id).unwrap().lemma == "βίβλος")
            .collect();
        assert_eq!(ids.len(), 2);
        assert_eq!(stats.grouped_lemmas, 1);
        assert!(
            ids.iter()
                .all(|id| pack.lemma(*id).unwrap().group == ids[0])
        );
    }

    #[test]
    fn morph_padding_that_is_not_zero_is_refused() {
        let seven = Columns {
            dims: &crate::tsv::GREEK.dims[..7],
            held: &["xml:id", "ref", "class", "morph", "degree"],
            ..crate::tsv::GREEK
        };
        let rows = crate::tsv::read(GREEK, &seven).unwrap();
        let (mut bytes, _) =
            build(Testament::New, &seven, &rows, &Tipnr::default(), &[], false).unwrap();
        recipe::Recipe::open(&bytes).unwrap();
        let at = HEADER_BYTES + 8 * Section::Morphs as usize;
        let offset = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap()) as usize;
        bytes[offset + STR_BYTES + 7] = 1;
        let err = recipe::Recipe::open(&bytes).unwrap_err();
        assert_eq!(
            err.to_string(),
            "recipe pack morphs: padding that is not zero"
        );
    }
}
