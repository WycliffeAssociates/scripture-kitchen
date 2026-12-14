//! ```text
//! MACULA rows + TIPNR entities + licence lines  →  one slim pack (layout: README.md)
//!                                         full: →  the same sections, then fields, values, cells
//! ```

use std::collections::BTreeMap;

use unicode_normalization::UnicodeNormalization;

use recipe::layout::*;
use recipe::{Testament, VerseId};

use crate::lowfat::{Item, Sentence, XNode};
use crate::tipnr::Tipnr;
use crate::tsv::{Columns, Row, strong_key};

#[derive(Default)]
pub struct ColumnStats {
    /// Per column: distinct values, width in its tuple, rows NFC changed.
    pub columns: Vec<(&'static str, usize, usize, usize)>,
    /// Per group: members, tuples, id width, sparse, rows with an id stored.
    pub groups: Vec<(String, usize, usize, bool, usize)>,
}

#[derive(Default)]
pub struct TreeStats {
    pub sentences: usize,
    pub nodes: usize,
    pub compounds: usize,
    pub discontinuous: usize,
    pub under_sentence: usize,
    /// Per edge kind: resolved, unresolved.
    pub edges: BTreeMap<String, (usize, usize)>,
}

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
    /// Each sentence as `Trees::bracketed` should write it, built from the XML.
    pub brackets: Vec<String>,
    /// The TSV row of each token.
    pub order: Vec<usize>,
    pub tokens: ColumnStats,
    pub nodes: ColumnStats,
    pub trees: TreeStats,
}

#[derive(Default)]
pub struct Strings {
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

const fn width(count: usize) -> usize {
    match count {
        0 | 1 => 0,
        2..=0x100 => 1,
        0x101..=0x1_0000 => 2,
        0x1_0001..=0x100_0000 => 3,
        _ => 4,
    }
}

fn push_uint(out: &mut Vec<u8>, n: usize, width: usize) {
    out.extend_from_slice(&(n as u32).to_le_bytes()[..width]);
}

/// A group goes sparse when its all-empty tuple covers at least 2 tokens in 5, but
/// not all of them.
const SPARSE_EMPTY: (usize, usize) = (2, 5);

/// Each column's NFC values, sorted with `""` first, and each token's index.
fn column<'v>(rows: usize, raw: impl Fn(usize) -> &'v str) -> (Vec<String>, Vec<u32>, usize) {
    let mut first: BTreeMap<String, u32> = BTreeMap::new();
    let mut changed = 0;
    first.insert(String::new(), 0);
    let ids: Vec<u32> = (0..rows)
        .map(|r| {
            let raw = raw(r);
            let value = nfc(raw);
            changed += usize::from(value != raw);
            let next = first.len() as u32;
            *first.entry(value).or_insert(next)
        })
        .collect();
    let mut values: Vec<(String, u32)> = first.into_iter().collect();
    values.sort_unstable();
    let mut rank = vec![0u32; values.len()];
    for (sorted, (_, id)) in values.iter().enumerate() {
        rank[*id as usize] = sorted as u32;
    }
    let ids = ids.into_iter().map(|id| rank[id as usize]).collect();
    (values.into_iter().map(|(v, _)| v).collect(), ids, changed)
}

/// One column set's sections: `names` in field order, stored in `groups`, with row
/// `r`'s raw value of column `c` from `raw(c, r)`.
#[allow(clippy::too_many_arguments)]
pub fn column_sections<'v>(
    set: ColumnSet,
    names: &[&'static str],
    groups: &[&[&str]],
    tokens: usize,
    raw: impl Fn(usize, usize) -> &'v str,
    s: &mut Strings,
    sections: &mut [Vec<u8>],
    stats: &mut ColumnStats,
) -> Result<(), String> {
    let mut grouped: Vec<&str> = groups.iter().flat_map(|g| g.iter().copied()).collect();
    grouped.sort_unstable();
    let mut listed = names.to_vec();
    listed.sort_unstable();
    if grouped != listed {
        return Err("the groups do not hold each column once".to_owned());
    }
    let columns: Vec<(Vec<String>, Vec<u32>, usize)> = (0..names.len())
        .map(|c| column(tokens, |r| raw(c, r)))
        .collect();
    let at = |name: &str| names.iter().position(|f| *f == name).expect("grouped");
    let mut placed = vec![(0usize, 0usize, 0usize); names.len()];
    for (g, members) in groups.iter().enumerate() {
        let mut cs: Vec<usize> = members.iter().map(|m| at(m)).collect();
        cs.sort_unstable();
        let tuples_at = align(sections[set.tuples as usize].len());
        sections[set.tuples as usize].resize(tuples_at, 0);
        let (tuples, ids, stride) = if let [c] = cs[..] {
            placed[c] = (g, 0, 0);
            (columns[c].0.len(), columns[c].1.clone(), 0)
        } else {
            let mut table: BTreeMap<Vec<u32>, u32> = BTreeMap::new();
            table.insert(vec![0; cs.len()], 0);
            for t in 0..tokens {
                table.insert(cs.iter().map(|&c| columns[c].1[t]).collect(), 0);
            }
            for (id, slot) in table.values_mut().enumerate() {
                *slot = id as u32;
            }
            let ids: Vec<u32> = (0..tokens)
                .map(|t| table[&cs.iter().map(|&c| columns[c].1[t]).collect::<Vec<u32>>()])
                .collect();
            let mut offset = 0;
            for &c in &cs {
                let w = width(columns[c].0.len());
                placed[c] = (g, offset, w);
                offset += w;
            }
            let out = &mut sections[set.tuples as usize];
            for tuple in table.keys() {
                for (m, &c) in cs.iter().enumerate() {
                    push_uint(out, tuple[m] as usize, placed[c].2);
                }
            }
            (table.len(), ids, offset)
        };
        let empty = ids.iter().filter(|id| **id == 0).count();
        let sparse = empty < tokens && empty * SPARSE_EMPTY.1 >= tokens * SPARSE_EMPTY.0;
        let id_width = width(tuples);
        let out = &mut sections[set.cells as usize];
        out.resize(align(out.len()), 0);
        let bitmap_at = out.len();
        let present: Vec<u32> = if sparse {
            let mut words = vec![0u64; tokens.div_ceil(64)];
            for (t, id) in ids.iter().enumerate() {
                if *id != 0 {
                    words[t / 64] |= 1 << (t % 64);
                }
            }
            let mut before = 0u32;
            let mut ranks = Vec::new();
            for block in words.chunks(RANK_BLOCK / 64) {
                ranks.push(before);
                before += block.iter().map(|w| w.count_ones()).sum::<u32>();
            }
            ranks.push(before);
            for w in &words {
                out.extend_from_slice(&w.to_le_bytes());
            }
            for r in &ranks {
                out.extend_from_slice(&r.to_le_bytes());
            }
            ids.iter().copied().filter(|id| *id != 0).collect()
        } else {
            ids
        };
        let ids_at = out.len();
        let rank_at = if sparse {
            bitmap_at + 8 * tokens.div_ceil(64)
        } else {
            bitmap_at
        };
        for id in &present {
            push_uint(out, *id as usize, id_width);
        }
        let mut rec = Vec::new();
        for n in [
            cs.len(),
            tuples,
            stride,
            tuples_at,
            id_width,
            usize::from(sparse),
            present.len(),
            ids_at,
            bitmap_at,
            rank_at,
        ] {
            rec.extend_from_slice(&(n as u32).to_le_bytes());
        }
        sections[set.groups as usize].extend_from_slice(&rec);
        stats
            .groups
            .push((members.join("+"), tuples, id_width, sparse, present.len()));
    }
    let mut first = 0;
    for (c, name) in names.iter().enumerate() {
        let (values, _, changed) = &columns[c];
        let region = s.blob.len();
        let ends = &mut sections[set.values as usize];
        for value in values {
            s.blob.extend_from_slice(value.as_bytes());
            ends.extend_from_slice(&((s.blob.len() - region) as u32).to_le_bytes());
        }
        let (group, offset, member_width) = placed[c];
        let mut rec = Vec::new();
        s.put(name, &mut rec);
        for n in [group, offset, first, values.len(), member_width, region] {
            rec.extend_from_slice(&(n as u32).to_le_bytes());
        }
        sections[set.fields as usize].extend_from_slice(&rec);
        stats
            .columns
            .push((*name, values.len(), member_width, *changed));
        first += values.len();
    }
    Ok(())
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
    full: Option<&[Sentence]>,
) -> Result<(Vec<u8>, Stats), String> {
    let full_pack = full.is_some();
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
    let count = SECTION_COUNT + if full_pack { FULL_SECTION_COUNT } else { 0 };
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
    if let Some(sentences) = full {
        column_sections(
            TOKEN_COLUMNS,
            cols.full,
            cols.groups,
            order.len(),
            |c, r| rows[order[r]].full[c],
            &mut s,
            &mut sections,
            &mut stats.tokens,
        )?;
        tree_sections(
            cols,
            rows,
            &order,
            sentences,
            &mut s,
            &mut sections,
            &mut stats,
        )?;
    }
    sections[Section::Strings as usize] = s.blob;
    stats.order = order;

    let mut out = vec![
        0u8;
        if full_pack {
            FULL_BODY_START
        } else {
            BODY_START
        }
    ];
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
    if full_pack {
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

fn int_column(section: &mut Vec<u8>, head: usize, values: &[usize]) {
    let w = width(values.iter().max().map_or(0, |m| m + 1));
    section.resize(align(section.len()), 0);
    let at = section.len();
    section[head..head + 4].copy_from_slice(&(w as u32).to_le_bytes());
    section[head + 4..head + 8].copy_from_slice(&(at as u32).to_le_bytes());
    for v in values {
        push_uint(section, *v, w);
    }
}

struct Flat {
    parent: Vec<usize>,
    end: Vec<usize>,
    first: Vec<usize>,
    last: Vec<usize>,
    leaf_start: Vec<usize>,
    leaf_count: Vec<usize>,
    flags: Vec<usize>,
    attrs: Vec<Vec<(usize, String)>>,
    node_of: Vec<usize>,
    leaves: Vec<usize>,
}

fn flatten(
    node: &XNode,
    parent: Option<usize>,
    token: &[u32],
    names: &[&str],
    flat: &mut Flat,
) -> Result<(), String> {
    let n = flat.parent.len();
    flat.parent.push(parent.map_or(0, |p| n - p));
    let mut attrs = Vec::new();
    for (name, value) in &node.attrs {
        let c = names
            .iter()
            .position(|a| a == name)
            .ok_or_else(|| format!("a word group attribute {name} the trees do not place"))?;
        attrs.push((c, value.clone()));
    }
    flat.attrs.push(attrs);
    for v in [
        &mut flat.end,
        &mut flat.first,
        &mut flat.last,
        &mut flat.leaf_start,
        &mut flat.leaf_count,
        &mut flat.flags,
    ] {
        v.push(0);
    }
    let start = flat.leaves.len();
    for item in &node.items {
        match item {
            Item::Word(row) => {
                let t = token[*row] as usize;
                flat.node_of[t] = n + 1;
                flat.leaves.push(t);
            }
            Item::Node(child) => flatten(child, Some(n), token, names, flat)?,
        }
    }
    let words = &flat.leaves[start..];
    let (low, high) = (words.iter().min(), words.iter().max());
    let (Some(&low), Some(&high)) = (low, high) else {
        return Err("a word group with no words".to_owned());
    };
    flat.end[n] = flat.parent.len() - n;
    flat.first[n] = low;
    flat.last[n] = high - low;
    flat.leaf_start[n] = start;
    flat.leaf_count[n] = words.len();
    flat.flags[n] = if node.compound { NODE_COMPOUND } else { 0 }
        | if high - low + 1 != words.len() {
            NODE_DISCONTINUOUS
        } else {
            0
        };
    Ok(())
}

/// `A0:n40001002001 A1:n40001002004;n40001002005` → (A0, id), (A1, id), (A1, id);
/// a referent column is its ids, kind the column's name.
fn edge_targets<'v>(
    column: &'static str,
    frame: bool,
    value: &'v str,
) -> Result<Vec<(&'v str, &'v str)>, String> {
    let mut out = Vec::new();
    for item in value.split_whitespace() {
        let (kind, targets) = if frame {
            item.split_once(':')
                .ok_or_else(|| format!("a frame item without a kind: {item:?}"))?
        } else {
            (column, item)
        };
        out.extend(
            targets
                .split(';')
                .filter(|t| !t.is_empty())
                .map(|t| (kind, t)),
        );
    }
    Ok(out)
}

#[allow(clippy::too_many_arguments)]
fn tree_sections(
    cols: &Columns,
    rows: &[Row],
    order: &[usize],
    sentences: &[Sentence],
    s: &mut Strings,
    sections: &mut [Vec<u8>],
    stats: &mut Stats,
) -> Result<(), String> {
    let tokens = order.len();
    let mut token = vec![u32::MAX; rows.len()];
    for (t, &at) in order.iter().enumerate() {
        token[at] = t as u32;
    }
    fn words(items: &[Item], token: &[u32], out: &mut Vec<u32>) {
        for item in items {
            match item {
                Item::Word(row) => out.push(token[*row]),
                Item::Node(node) => words(&node.items, token, out),
            }
        }
    }
    let mut keyed: Vec<(u32, u32, &Sentence)> = Vec::new();
    let mut seen = vec![false; tokens];
    for sentence in sentences {
        let mut ws = Vec::new();
        words(&sentence.items, &token, &mut ws);
        for t in &ws {
            if std::mem::replace(&mut seen[*t as usize], true) {
                return Err(format!("token {t} is in the trees twice"));
            }
        }
        let (Some(&low), Some(&high)) = (ws.iter().min(), ws.iter().max()) else {
            return Err("a sentence with no words".to_owned());
        };
        if (high - low + 1) as usize != ws.len() {
            return Err(format!(
                "the sentence at token {low} is not one run of tokens"
            ));
        }
        keyed.push((low, high, sentence));
    }
    keyed.sort_by_key(|k| k.0);
    let tiles = keyed.windows(2).all(|p| p[1].0 == p[0].1 + 1);
    if !tiles
        || keyed.first().map(|k| k.0) != Some(0)
        || keyed.last().map(|k| k.1 as usize + 1) != Some(tokens)
    {
        let missing = seen.iter().filter(|s| !**s).count();
        return Err(format!(
            "the sentences do not tile the tokens: {missing} tokens in no sentence"
        ));
    }
    let names = cols.node_attrs;
    let mut flat = Flat {
        parent: Vec::new(),
        end: Vec::new(),
        first: Vec::new(),
        last: Vec::new(),
        leaf_start: Vec::new(),
        leaf_count: Vec::new(),
        flags: Vec::new(),
        attrs: Vec::new(),
        node_of: vec![0; tokens],
        leaves: Vec::new(),
    };
    let (mut sentence_token, mut sentence_node) = (Vec::new(), Vec::new());
    for (low, _, sentence) in &keyed {
        sentence_token.push(*low as usize);
        sentence_node.push(flat.parent.len());
        for item in &sentence.items {
            match item {
                Item::Word(row) => {
                    flat.leaves.push(token[*row] as usize);
                    stats.trees.under_sentence += 1;
                }
                Item::Node(node) => flatten(node, None, &token, names, &mut flat)?,
            }
        }
        stats
            .brackets
            .push(crate::lowfat::bracketed(sentence, &token));
    }
    sentence_token.push(tokens);
    sentence_node.push(flat.parent.len());
    let nodes = flat.parent.len();
    stats.trees.sentences = keyed.len();
    stats.trees.nodes = nodes;
    stats.trees.compounds = flat
        .flags
        .iter()
        .filter(|f| **f & NODE_COMPOUND != 0)
        .count();
    stats.trees.discontinuous = flat
        .flags
        .iter()
        .filter(|f| **f & NODE_DISCONTINUOUS != 0)
        .count();

    let tree = &mut sections[Section::Tree as usize];
    tree.resize(TREE_HEAD_BYTES, 0);
    tree[..4].copy_from_slice(&(nodes as u32).to_le_bytes());
    tree[4..8].copy_from_slice(&(keyed.len() as u32).to_le_bytes());
    for (c, values) in [
        &sentence_token,
        &sentence_node,
        &flat.parent,
        &flat.end,
        &flat.first,
        &flat.last,
        &flat.leaf_start,
        &flat.leaf_count,
        &flat.flags,
        &flat.node_of,
        &flat.leaves,
    ]
    .into_iter()
    .enumerate()
    {
        int_column(tree, 8 + 8 * c, values);
    }

    let attrs = &flat.attrs;
    column_sections(
        NODE_COLUMNS,
        names,
        cols.node_groups,
        nodes,
        |c, n| {
            attrs[n]
                .iter()
                .find(|(a, _)| *a == c)
                .map_or("", |(_, v)| v.as_str())
        },
        s,
        sections,
        &mut stats.nodes,
    )?;

    let prefix = if rows.first().is_some_and(|r| r.id.starts_with('o')) {
        "o"
    } else {
        ""
    };
    let ids: BTreeMap<&str, usize> = order
        .iter()
        .enumerate()
        .map(|(t, &at)| (rows[at].id, t))
        .collect();
    let mut edges: Vec<(usize, &str, usize)> = Vec::new();
    for (t, &at) in order.iter().enumerate() {
        for (column, frame) in cols.edges {
            let c = cols
                .full
                .iter()
                .position(|f| f == column)
                .ok_or("an edge column that is not full")?;
            for (kind, target) in edge_targets(column, *frame, rows[at].full[c])? {
                let id = if target.starts_with(['n', 'o']) {
                    target.to_owned()
                } else {
                    format!("{prefix}{target}")
                };
                let to = ids.get(id.as_str()).map_or(0, |to| to + 1);
                let count = stats.trees.edges.entry(kind.to_owned()).or_default();
                if to == 0 {
                    count.1 += 1
                } else {
                    count.0 += 1
                }
                edges.push((t, kind, to));
            }
        }
    }
    let kinds = table(edges.iter().map(|e| e.1));
    let section = &mut sections[Section::Edges as usize];
    section.resize(EDGE_HEAD_BYTES, 0);
    section[..4].copy_from_slice(&(edges.len() as u32).to_le_bytes());
    section[4..8].copy_from_slice(&(kinds.len() as u32).to_le_bytes());
    for kind in &kinds {
        s.put(kind, section);
    }
    let from: Vec<usize> = edges.iter().map(|e| e.0).collect();
    let kind: Vec<usize> = edges.iter().map(|e| index_of(&kinds, e.1)).collect();
    let to: Vec<usize> = edges.iter().map(|e| e.2).collect();
    for (c, values) in [&from, &kind, &to].into_iter().enumerate() {
        int_column(section, 8 + 8 * c, values);
    }
    Ok(())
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
                None,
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
            None,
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
            build(Testament::New, &seven, &rows, &Tipnr::default(), &[], None).unwrap();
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
