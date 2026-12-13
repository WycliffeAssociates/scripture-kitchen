//! `cargo run -p sous-core --bin gen-unicode` — regenerate the committed
//! Unicode tables from the pinned UCD 17.0.0 extracts in `testdata/ucd/`, the
//! UTS #39 `confusables.txt` of the same version among them.
//!
//! The class table's home is `mise`, which takes no dependencies and so cannot
//! host a generator that wants a hash map; the generator stays here, beside the
//! extracts, and writes across.
//!
//! ```text
//! testdata/ucd/*.txt  →  ../../mise/src/unicode/table.rs
//!                        CLASS_RANGES  coalesced (lo, hi, u16) runs, all planes
//!                        ASCII         flat u16[128]
//!                        BLOCK_INDEX   u16[1024], one entry per BMP cp>>6
//!                        BLOCKS        deduplicated [u16; 64] blocks
//!                     →  src/unicode/pools.rs
//!                        POOLS         sorted (scalar, Pool), G2's neighbour
//!                                      categories, no row a Class bit fixes
//!                        CLOSERS       sorted `Pe` scalars that pool as a
//!                                      bracket
//!                        DIRECTIONLESS sorted `Po` scalars that pool as a
//!                                      quote: `"`, `'`, and their fullwidths
//!                        LOOKALIKES    sorted (scalar, skeleton), the marks
//!                                      `confusables.txt` draws alike
//!                        BRACKETS      sorted (scalar, pair, opens), every
//!                                      `Bidi_Paired_Bracket` scalar
//!                        BRACKET_PAIRS (open, close) by pair, ascending opener
//!                     →  ../../galley/sous-unicode.ts
//!                        KIND_RANGES   coalesced (lo, hi, kind): a message's
//!                                      name for what a scalar is
//!                        CLOSERS       the `Pe` brackets again, for the ride
//!                                      rule in JavaScript
//!                        BRACKET_PAIRS the paired brackets again, for a
//!                                      suppression key
//!                     →  ../../galley/sous-unicode-names.ts
//!                        NAMES         sorted (scalar, name), every `P*`,
//!                                      `S*`, `Cf`, `Cc` and `Z*` scalar's
//!                                      name, lowercased
//!                     →  src/messages/tables.rs
//!                        KIND_RANGES   the TypeScript's kinds again
//!                        NAMES         the TypeScript's names again
//!                        CATEGORIES    coalesced (lo, hi, category), every
//!                                      assigned scalar's General_Category,
//!                                      for the `\p{…}` tests the TypeScript
//!                                      makes
//! ```
//!
//! Never a `build.rs`: every table is a committed, reviewable artifact, and a
//! second run must leave `git diff --exit-code` clean.
//!
//! Five optional arguments override the output paths: table, pools, the two
//! TypeScript modules, then the message tables; the determinism test passes
//! scratch paths and compares the bytes with the committed files.

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

use mise::unicode::bits;
use rustc_hash::FxHashMap;

const MAX_CP: u32 = 0x10_FFFF;
/// Scalars per second-level block. Also the UTF-8 continuation-byte fanout,
/// so one pool serves the decoded two-level lookup and the byte trie.
const BLOCK: usize = 64;

fn main() -> std::io::Result<()> {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let ucd = manifest.join("testdata/ucd");
    let classes = classify(&ucd);
    let rendered = render(&classes);

    let mut args = std::env::args().skip(1);
    let table = args.next().map_or_else(
        || manifest.join("../../mise/src/unicode/table.rs"),
        PathBuf::from,
    );
    let pools_out = args
        .next()
        .map_or_else(|| manifest.join("src/unicode/pools.rs"), PathBuf::from);
    std::fs::write(&table, rendered)?;
    let pools = pools(&ucd);
    let closers = in_pool(&ucd, &pools, "Pe", 1);
    let directionless = in_pool(&ucd, &pools, "Po", 0);
    let lookalikes = lookalikes(&ucd, &classes);
    let pairs = bracket_pairs(&ucd);
    std::fs::write(
        &pools_out,
        render_pools(&pools, &closers, &directionless, &lookalikes, &pairs),
    )?;
    let ts = args.next().map_or_else(
        || manifest.join("../../galley/sous-unicode.ts"),
        PathBuf::from,
    );
    let kinds = kinds(&classes, &pools);
    std::fs::write(&ts, render_ts(&kinds, &closers, &pairs))?;
    let names_out = args.next().map_or_else(
        || manifest.join("../../galley/sous-unicode-names.ts"),
        PathBuf::from,
    );
    let names = names(&ucd, &classes);
    std::fs::write(&names_out, render_names(&names))?;
    let messages_out = args
        .next()
        .map_or_else(|| manifest.join("src/messages/tables.rs"), PathBuf::from);
    std::fs::write(
        &messages_out,
        render_message_tables(&kinds, &names, &categories(&ucd)),
    )?;
    Ok(())
}

// ── UCD parsing ──────────────────────────────────────────────────────────

/// One `lo..hi ; Property` line, with the trailing `# comment` dropped.
fn for_each_range(path: &Path, mut visit: impl FnMut(&str, u32, u32)) {
    let text = std::fs::read_to_string(path).unwrap_or_else(|error| {
        panic!(
            "pinned UCD extract {} must be present: {error}",
            path.display()
        )
    });
    for line in text.lines() {
        let body = line.split('#').next().unwrap_or("").trim();
        if body.is_empty() {
            continue;
        }
        let (range, rest) = body
            .split_once(';')
            .expect("a UCD data line has a property");
        // `InCB; Linker` is two fields; join them so callers name the whole
        // property path.
        let property = rest
            .split(';')
            .map(str::trim)
            .collect::<Vec<_>>()
            .join("; ");
        let range = range.trim();
        let (lo, hi) = match range.split_once("..") {
            Some((lo, hi)) => (hex(lo), hex(hi)),
            None => (hex(range), hex(range)),
        };
        visit(&property, lo, hi);
    }
}

/// `BidiBrackets.txt`'s pairs as `(open, close)`, ascending by opener, less
/// every pair with a `Quotation_Mark` side: `「」` quotes speech.
fn bracket_pairs(ucd: &Path) -> Vec<(u32, u32)> {
    let mut quotes = Vec::new();
    for_each_range(&ucd.join("PropList.txt"), |property, lo, hi| {
        if property == "Quotation_Mark" {
            quotes.extend(lo..=hi);
        }
    });
    let path = ucd.join("BidiBrackets.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "pinned UCD extract {} must be present: {error}",
            path.display()
        )
    });
    let mut pairs: Vec<(u32, u32)> = text
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('#').next()?.split(';').map(str::trim).collect();
            (fields.len() == 3 && fields[2] == "o").then(|| (hex(fields[0]), hex(fields[1])))
        })
        .filter(|(open, close)| !quotes.contains(open) && !quotes.contains(close))
        .collect();
    pairs.sort_unstable();
    pairs
}

fn hex(text: &str) -> u32 {
    u32::from_str_radix(text.trim(), 16).expect("a UCD scalar is hexadecimal")
}

/// `class[cp]` for every scalar; surrogates keep class 0 and are never read.
fn classify(ucd: &Path) -> Vec<u16> {
    let mut class = vec![0u16; MAX_CP as usize + 1];
    let set = |lo: u32, hi: u32, bit: u16, class: &mut Vec<u16>| {
        for cp in lo..=hi.min(MAX_CP) {
            class[cp as usize] |= bit;
        }
    };

    for_each_range(
        &ucd.join("DerivedGeneralCategory.txt"),
        |property, lo, hi| {
            let bit = match property {
                "Mn" | "Mc" | "Me" => bits::MARK,
                "Pc" | "Pd" | "Ps" | "Pe" | "Pi" | "Pf" | "Po" => bits::PUNCTUATION,
                "Sm" | "Sc" | "Sk" | "So" => bits::SYMBOL,
                "Nd" => bits::DECIMAL_DIGIT,
                "Cc" => bits::CONTROL,
                "Cf" => bits::FORMAT,
                _ => return,
            };
            set(lo, hi, bit, &mut class);
        },
    );
    for_each_range(
        &ucd.join("DerivedCoreProperties.txt"),
        |property, lo, hi| {
            let bit = match property {
                "Alphabetic" => bits::ALPHABETIC,
                "Uppercase" => bits::UPPERCASE,
                "Lowercase" => bits::LOWERCASE,
                "InCB; Linker" => bits::LINKER,
                _ => return,
            };
            set(lo, hi, bit, &mut class);
        },
    );
    for_each_range(&ucd.join("PropList.txt"), |property, lo, hi| {
        if property == "White_Space" {
            set(lo, hi, bits::WHITESPACE, &mut class);
        }
    });
    for_each_range(
        &ucd.join("GraphemeBreakProperty.txt"),
        |property, lo, hi| {
            let bit = match property {
                "Extend" | "SpacingMark" | "ZWJ" => bits::EXTENDER,
                "Control" | "CR" | "LF" => bits::COMPLEX | bits::GCB_CONTROL,
                "Prepend" => bits::COMPLEX | bits::PREPEND,
                "Regional_Indicator" | "L" | "V" | "T" | "LV" | "LVT" => bits::COMPLEX,
                _ => return,
            };
            set(lo, hi, bit, &mut class);
        },
    );
    for_each_range(&ucd.join("emoji-data.txt"), |property, lo, hi| {
        if property == "Extended_Pictographic" {
            set(lo, hi, bits::COMPLEX, &mut class);
        }
    });

    // Noncharacters are a spec constant, not a file (UAX #44, table 2-3).
    for cp in 0xFDD0..=0xFDEF {
        class[cp as usize] |= bits::NONCHARACTER;
    }
    for plane in 0..=0x10u32 {
        for last in [0xFFFEu32, 0xFFFF] {
            class[((plane << 16) | last) as usize] |= bits::NONCHARACTER;
        }
    }
    for cp in 0xD800..=0xDFFFu32 {
        class[cp as usize] = 0;
    }
    class
}

// ── The G2 pools ─────────────────────────────────────────────────────────

/// Pool discriminants, mirroring `unicode::Pool`. `Digit` and `Symbol` are
/// fixed by a `Class` bit and `Other` is the default, so none needs a row.
const POOL_NAMES: [&str; 5] = ["Quote", "Bracket", "Dash", "Terminal", "Separator"];
const NO_POOL: u8 = u8::MAX;

/// Every scalar whose pool a `Class` bit does not already fix.
///
/// Painted in reverse precedence, each pass overwriting the last, so the
/// result is `unicode::Pool`'s first-match-wins order.
fn pools(ucd: &Path) -> Vec<(u32, u8)> {
    let mut pool = vec![NO_POOL; MAX_CP as usize + 1];
    paint(ucd, "PropList.txt", &["Terminal_Punctuation"], 4, &mut pool);
    paint(ucd, "PropList.txt", &["Sentence_Terminal"], 3, &mut pool);
    paint(ucd, "PropList.txt", &["Dash"], 2, &mut pool);
    paint(
        ucd,
        "DerivedGeneralCategory.txt",
        &["Ps", "Pe", "Pi", "Pf"],
        1,
        &mut pool,
    );
    paint(ucd, "PropList.txt", &["Quotation_Mark"], 0, &mut pool);
    pool.iter()
        .enumerate()
        .filter(|&(_, &value)| value != NO_POOL)
        .map(|(cp, &value)| (cp as u32, value))
        .collect()
}

/// Every scalar of general category `category` the pool table puts in pool
/// `pool`: `Pe` brackets are the brackets that close, `Po` quotes the quotes
/// that neither open nor close.
fn in_pool(ucd: &Path, pools: &[(u32, u8)], category: &str, pool: u8) -> Vec<u32> {
    let mut out = Vec::new();
    for_each_range(
        &ucd.join("DerivedGeneralCategory.txt"),
        |property, lo, hi| {
            if property == category {
                out.extend((lo..=hi.min(MAX_CP)).filter(|cp| {
                    pools
                        .binary_search_by_key(cp, |row| row.0)
                        .is_ok_and(|at| pools[at].1 == pool)
                }));
            }
        },
    );
    out.sort_unstable();
    out
}

// ── The lookalikes ───────────────────────────────────────────────────────

/// Every punctuation or symbol scalar that shares a `confusables.txt`
/// skeleton with another, beside its skeleton's id.
///
/// ```text
/// 2019 ; 0027        ’ → '     one skeleton: ' ’ ‘ ` ´ ＇ …
/// 201C ; 0027 0027   “ → ''    another:      " “ ” ＂ ״ …
/// 2014 ; 30FC        — → ー    a third, without its letter prototype
/// ```
///
/// A scalar's skeleton is its mapping, or itself when it maps nowhere. Only
/// `P*` and `S*` scalars are members, so a letter prototype such as `ー`
/// names a skeleton without joining it; a skeleton with one member draws
/// nothing alike and is dropped. Ids number the skeletons in sorted order.
fn lookalikes(ucd: &Path, class: &[u16]) -> Vec<(u32, u16)> {
    let path = ucd.join("confusables.txt");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| {
        panic!(
            "pinned confusables extract {} must be present: {error}",
            path.display()
        )
    });
    let mark = |cp: u32| class[cp as usize] & (bits::PUNCTUATION | bits::SYMBOL) != 0;
    let mut skeletons: std::collections::BTreeMap<Vec<u32>, Vec<u32>> = Default::default();
    for line in text.lines() {
        let body = line.split('#').next().unwrap_or("").trim();
        if body.is_empty() {
            continue;
        }
        let mut fields = body.split(';').map(str::trim);
        let source = hex(fields.next().expect("a source scalar"));
        let target: Vec<u32> = fields
            .next()
            .expect("a target sequence")
            .split_whitespace()
            .map(hex)
            .collect();
        if mark(source) {
            skeletons.entry(target).or_default().push(source);
        }
    }
    let mut rows = Vec::new();
    let mut id = 0u16;
    for (target, mut members) in skeletons {
        if let [prototype] = target[..]
            && mark(prototype)
        {
            members.push(prototype);
        }
        if members.len() < 2 {
            continue;
        }
        rows.extend(members.into_iter().map(|cp| (cp, id)));
        id = id.checked_add(1).expect("skeletons fit a u16");
    }
    rows.sort_unstable();
    assert!(
        rows.windows(2).all(|pair| pair[0].0 != pair[1].0),
        "a scalar has one skeleton"
    );
    rows
}

fn paint(ucd: &Path, file: &str, wanted: &[&str], value: u8, pool: &mut [u8]) {
    for_each_range(&ucd.join(file), |property, lo, hi| {
        if wanted.contains(&property) {
            for cp in lo..=hi.min(MAX_CP) {
                pool[cp as usize] = value;
            }
        }
    });
}

fn render_pools(
    rows: &[(u32, u8)],
    closers: &[u32],
    directionless: &[u32],
    lookalikes: &[(u32, u16)],
    pairs: &[(u32, u32)],
) -> String {
    let mut out = String::with_capacity(1 << 16);
    let _ = write!(
        out,
        "//! GENERATED by `cargo run -p sous-core --bin gen-unicode` from the\n\
         //! UCD 17.0.0 extracts in `testdata/ucd/`. Do not edit.\n\
         //!\n\
         //! {} scalars whose G2 pool no `Class` bit fixes. `Nd` answers\n\
         //! `Pool::Digit` and a bare `S*` answers `Pool::Symbol` without a row.\n\
         \n\
         use super::Pool;\n\
         \n\
         /// Sorted by scalar; `pool_of` binary searches it.\n\
         #[rustfmt::skip]\n\
         pub(super) static POOLS: &[(u32, Pool)] = &[\n",
        rows.len(),
    );
    for chunk in rows.chunks(3) {
        out.push_str("   ");
        for &(cp, value) in chunk {
            let _ = write!(out, " (0x{cp:05X}, Pool::{}),", POOL_NAMES[value as usize]);
        }
        out.push('\n');
    }
    out.push_str("];\n");
    let _ = write!(
        out,
        "\n/// The {} `Pe` scalars among the brackets, sorted; `closes` binary searches it.\n\
         #[rustfmt::skip]\n\
         pub(super) static CLOSERS: &[u32] = &[\n",
        closers.len(),
    );
    emit_scalars(&mut out, closers);
    let _ = write!(
        out,
        "\n/// The {} `Po` scalars among the quotes, sorted: a quote that does not say\n\
         /// whether it opens or closes. `is_directionless_quote` binary searches it.\n\
         #[rustfmt::skip]\n\
         pub(super) static DIRECTIONLESS: &[u32] = &[\n",
        directionless.len(),
    );
    emit_scalars(&mut out, directionless);
    let skeletons = lookalikes
        .iter()
        .map(|row| row.1)
        .max()
        .map_or(0, |id| id + 1);
    let _ = write!(
        out,
        "\n/// {} punctuation and symbol scalars in {skeletons} `confusables.txt` skeletons,\n\
         /// sorted by scalar; two scalars look alike when their ids are equal.\n\
         /// `lookalike_of` binary searches it.\n\
         #[rustfmt::skip]\n\
         pub(super) static LOOKALIKES: &[(u32, u16)] = &[\n",
        lookalikes.len(),
    );
    for chunk in lookalikes.chunks(4) {
        out.push_str("   ");
        for &(cp, id) in chunk {
            let _ = write!(out, " (0x{cp:05X}, {id}),");
        }
        out.push('\n');
    }
    out.push_str("];\n");
    let mut brackets: Vec<(u32, usize, bool)> = pairs
        .iter()
        .enumerate()
        .flat_map(|(id, &(open, close))| [(open, id, true), (close, id, false)])
        .collect();
    brackets.sort_unstable();
    let _ = write!(
        out,
        "\n/// The {} `Bidi_Paired_Bracket` scalars of `BidiBrackets.txt` but quotes, sorted, each\n\
         /// with its pair's position in `BRACKET_PAIRS` and whether it opens.\n\
         /// `bracket_of` binary searches it.\n\
         #[rustfmt::skip]\n\
         pub(super) static BRACKETS: &[(u32, u8, bool)] = &[\n",
        brackets.len(),
    );
    for chunk in brackets.chunks(4) {
        out.push_str("   ");
        for &(cp, id, opens) in chunk {
            let _ = write!(out, " (0x{cp:05X}, {id}, {opens}),");
        }
        out.push('\n');
    }
    out.push_str("];\n");
    let _ = write!(
        out,
        "\n/// The {} pairs, `(open, close)`, ascending by opener.\n\
         #[rustfmt::skip]\n\
         pub(super) static BRACKET_PAIRS: &[(u32, u32)] = &[\n",
        pairs.len(),
    );
    for chunk in pairs.chunks(4) {
        out.push_str("   ");
        for &(open, close) in chunk {
            let _ = write!(out, " (0x{open:05X}, 0x{close:05X}),");
        }
        out.push('\n');
    }
    out.push_str("];\n");
    out
}

fn emit_scalars(out: &mut String, scalars: &[u32]) {
    for chunk in scalars.chunks(6) {
        out.push_str("   ");
        for cp in chunk {
            let _ = write!(out, " 0x{cp:05X},");
        }
        out.push('\n');
    }
    out.push_str("];\n");
}

// ── The message kinds ────────────────────────────────────────────────────

/// A message's names for what a scalar is, in `sous-unicode.ts`'s order: the
/// five pools a row names, then the classes. `Terminal` reads `sentenceEnd`.
const KIND_NAMES: [&str; 10] = [
    "quote",
    "bracket",
    "dash",
    "sentenceEnd",
    "separator",
    "digit",
    "symbol",
    "letter",
    "space",
    "other",
];
const KIND_DIGIT: u8 = 5;
const KIND_SYMBOL: u8 = 6;
const KIND_LETTER: u8 = 7;
const KIND_SPACE: u8 = 8;
const KIND_OTHER: u8 = 9;

/// Coalesced `(lo, hi, kind)` runs over every scalar, `other` left out.
///
/// `unicode::pool_of`'s order first (a digit, a pool row, a symbol), then a
/// space and a letter, which the engine pools as `Other`.
fn kinds(class: &[u16], pools: &[(u32, u8)]) -> Vec<(u32, u32, u8)> {
    let mut kind: Vec<u8> = class
        .iter()
        .map(|&bits| {
            if bits & bits::DECIMAL_DIGIT != 0 {
                KIND_DIGIT
            } else if bits & bits::SYMBOL != 0 {
                KIND_SYMBOL
            } else if bits & bits::WHITESPACE != 0 {
                KIND_SPACE
            } else if bits & bits::ALPHABETIC != 0 {
                KIND_LETTER
            } else {
                KIND_OTHER
            }
        })
        .collect();
    for &(cp, pool) in pools {
        if kind[cp as usize] != KIND_DIGIT {
            kind[cp as usize] = pool;
        }
    }
    let mut ranges: Vec<(u32, u32, u8)> = Vec::new();
    for (cp, &value) in kind.iter().enumerate() {
        if value == KIND_OTHER {
            continue;
        }
        let cp = cp as u32;
        match ranges.last_mut() {
            Some(last) if last.1 + 1 == cp && last.2 == value => last.1 = cp,
            _ => ranges.push((cp, cp, value)),
        }
    }
    ranges
}

const TS_HEAD: &str = r#"/**
 * GENERATED by `cargo run -p sous-core --bin gen-unicode` from the UCD
 * 17.0.0 extracts in `sous-chef/core/testdata/ucd/`. Do not edit.
 *
 * What a scalar is, in the words a message uses, from the tables the engine
 * pools marks with.
 *
 * ```text
 * kindOf(0x27)   → "quote"         kindOf(0x2c)  → "separator"
 * kindOf(0x29)   → "bracket"       kindOf(0xa9)  → "symbol"   // ©
 * kindOf(0x2014) → "dash"          kindOf(0x61)  → "letter"
 * kindOf(0x3f)   → "sentenceEnd"   kindOf(0x2a)  → "other"    // *
 * ```
 *
 * `digit` (`Nd`) answers first; then the engine's five pools, first match
 * wins: `quote` (`Quotation_Mark`), `bracket` (`Ps Pe Pi Pf`), `dash`
 * (`Dash`), `sentenceEnd` (`Sentence_Terminal`), `separator`
 * (`Terminal_Punctuation`); then `symbol` (`S*`), `space` (`White_Space`) and
 * `letter` (`Alphabetic`). `other` is everything else.
 */

"#;

const TS_LOOKUPS: &str = r#"];

export function kindOf(scalar: number): MarkKind {
  let low = 0;
  let high = KIND_RANGES.length / 3;
  while (low < high) {
    const mid = (low + high) >> 1;
    if (scalar < KIND_RANGES[mid * 3]!) high = mid;
    else if (scalar > KIND_RANGES[mid * 3 + 1]!) low = mid + 1;
    else return MARK_KINDS[KIND_RANGES[mid * 3 + 2]!]!;
  }
  return "other";
}

/** Every `[lo, hi]` range of one kind, ascending; none for `other`. */
export function rangesOf(kind: MarkKind): readonly (readonly [number, number])[] {
  const index = MARK_KINDS.indexOf(kind);
  const out: [number, number][] = [];
  for (let at = 0; at < KIND_RANGES.length; at += 3) {
    if (KIND_RANGES[at + 2] === index) out.push([KIND_RANGES[at]!, KIND_RANGES[at + 1]!]);
  }
  return out;
}

export function closes(scalar: number): boolean {
  return CLOSERS.includes(scalar);
}
"#;

fn render_ts(kinds: &[(u32, u32, u8)], closers: &[u32], pairs: &[(u32, u32)]) -> String {
    let mut out = String::with_capacity(1 << 16);
    out.push_str(TS_HEAD);
    let names = KIND_NAMES
        .iter()
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = write!(
        out,
        "export const MARK_KINDS = [{names}] as const;\n\
         export type MarkKind = (typeof MARK_KINDS)[number];\n\
         \n\
         /** {} coalesced `lo, hi, kind` triples, ascending; `other` has none. */\n\
         const KIND_RANGES: readonly number[] = [\n",
        kinds.len(),
    );
    for chunk in kinds.chunks(6) {
        out.push(' ');
        for &(lo, hi, kind) in chunk {
            let _ = write!(out, " 0x{lo:x}, 0x{hi:x}, {kind},");
        }
        out.push('\n');
    }
    out.push_str(TS_LOOKUPS);
    let _ = write!(
        out,
        "\n/** The {} `Pe` scalars among the brackets, ascending: a bracket that closes. */\n\
         export const CLOSERS: readonly number[] = [\n",
        closers.len(),
    );
    for chunk in closers.chunks(8) {
        out.push(' ');
        for cp in chunk {
            let _ = write!(out, " 0x{cp:x},");
        }
        out.push('\n');
    }
    out.push_str("];\n");
    let _ = write!(
        out,
        "\n/** The {} `Bidi_Paired_Bracket` pairs, `open, close`, ascending by opener. */\n\
         const BRACKET_PAIRS: readonly number[] = [\n",
        pairs.len(),
    );
    for chunk in pairs.chunks(6) {
        out.push(' ');
        for &(open, close) in chunk {
            let _ = write!(out, " 0x{open:x}, 0x{close:x},");
        }
        out.push('\n');
    }
    out.push_str(TS_PAIRS);
    out
}

const TS_PAIRS: &str = r#"];

/** The pair a bracket belongs to, opener first: `bracketPair(0x29)` → `"()"`. */
export function bracketPair(scalar: number): string | undefined {
  for (let at = 0; at < BRACKET_PAIRS.length; at += 2) {
    if (BRACKET_PAIRS[at] === scalar || BRACKET_PAIRS[at + 1] === scalar) {
      return String.fromCodePoint(BRACKET_PAIRS[at]!, BRACKET_PAIRS[at + 1]!);
    }
  }
  return undefined;
}
"#;

// ── The names ────────────────────────────────────────────────────────────

/// Every punctuation, symbol, format, control and separator scalar's name,
/// lowercased for prose, ascending: `2013;EN DASH;Pd;…` → `(0x2013, "en
/// dash")`. A control's `UnicodeData.txt` name is `<control>`, so it takes its
/// first `NameAliases.txt` alias: `0000;NULL;control` → `(0x0, "null")`.
///
/// The extract holds exactly the `P*`, `S*`, `Cf`, `Cc` and `Z*` lines, so a
/// scalar the class table calls punctuation, a symbol, a format or a control
/// and the extract does not name fails here.
fn names(ucd: &Path, class: &[u16]) -> Vec<(u32, String)> {
    let read = |file: &str| {
        let path = ucd.join(file);
        std::fs::read_to_string(&path).unwrap_or_else(|error| {
            panic!("pinned extract {} must be present: {error}", path.display())
        })
    };
    let mut aliases: FxHashMap<u32, String> = FxHashMap::default();
    for line in read("NameAliases.txt")
        .lines()
        .filter(|line| !line.starts_with('#'))
    {
        let mut fields = line.split(';');
        let cp = hex(fields.next().expect("a scalar"));
        let alias = fields.next().expect("an alias");
        aliases
            .entry(cp)
            .or_insert_with(|| alias.to_ascii_lowercase());
    }
    let named_bits = bits::PUNCTUATION | bits::SYMBOL | bits::FORMAT | bits::CONTROL;
    let named = |cp: u32| class[cp as usize] & named_bits != 0;
    let mut separators = 0;
    let mut rows: Vec<(u32, String)> = read("UnicodeData.txt")
        .lines()
        .filter(|line| !line.is_empty())
        .map(|line| {
            let mut fields = line.split(';');
            let cp = hex(fields.next().expect("a scalar"));
            let name = fields.next().expect("a name");
            let category = fields.next().expect("a category");
            if category.starts_with('Z') {
                separators += 1;
            } else {
                assert!(named(cp), "U+{cp:04X} is no named scalar");
            }
            if category == "Cc" {
                let alias = aliases
                    .get(&cp)
                    .unwrap_or_else(|| panic!("U+{cp:04X} has no alias"));
                return (cp, alias.clone());
            }
            assert!(!name.starts_with('<'), "U+{cp:04X} has no name");
            (cp, name.to_ascii_lowercase())
        })
        .collect();
    rows.sort_unstable();
    let wanted = (0..=MAX_CP).filter(|&cp| named(cp)).count() + separators;
    assert_eq!(
        rows.len(),
        wanted,
        "every punctuation, symbol, format, control and separator scalar is named"
    );
    rows
}

const NAMES_HEAD: &str = r#"/**
 * GENERATED by `cargo run -p sous-core --bin gen-unicode` from the UCD
 * 17.0.0 `UnicodeData.txt` and `NameAliases.txt` extracts in
 * `sous-chef/core/testdata/ucd/`. Do not edit.
 *
 * The Unicode name of every punctuation mark and symbol (general category
 * `P*` or `S*`, which holds every pooled mark), format character (`Cf`),
 * control (`Cc`, by its `NameAliases.txt` alias) and separator (`Z*`),
 * lowercased for prose.
 *
 * ```text
 * nameOf(0x2013)      → "en dash"          codePointOf(0x2013) → "U+2013"
 * nameOf(0x200c)      → "zero width non-joiner"
 * nameOf(0x0)         → "null"             nameOf(0xa0) → "no-break space"
 * nameOf(0x61)        → undefined          // a letter is not named here
 * ```
 *
 * Unicode names are English by definition. A consumer that wants them in
 * another language needs CLDR's character annotations, which kitchen does
 * not ship.
 */

"#;

const NAMES_LOOKUPS: &str = r#"];

export function nameOf(scalar: number): string | undefined {
  let low = 0;
  let high = NAMES.length;
  while (low < high) {
    const mid = (low + high) >> 1;
    const [at, name] = NAMES[mid]!;
    if (scalar < at) high = mid;
    else if (scalar > at) low = mid + 1;
    else return name;
  }
  return undefined;
}

/** `U+` and at least four uppercase hex digits. */
export function codePointOf(scalar: number): string {
  return `U+${scalar.toString(16).toUpperCase().padStart(4, "0")}`;
}
"#;

fn render_names(names: &[(u32, String)]) -> String {
    let mut out = String::with_capacity(1 << 19);
    out.push_str(NAMES_HEAD);
    let _ = write!(
        out,
        "/** {} `[scalar, name]` rows, ascending. */\n\
         const NAMES: readonly (readonly [number, string])[] = [\n",
        names.len(),
    );
    for (cp, name) in names {
        let _ = writeln!(out, "  [0x{cp:x}, \"{name}\"],");
    }
    out.push_str(NAMES_LOOKUPS);
    out
}

// ── The message tables ───────────────────────────────────────────────────

/// `General_Category` values in `DerivedGeneralCategory.txt`'s spelling;
/// `Cn` is every scalar no range names.
const CATEGORY_NAMES: [&str; 29] = [
    "Lu", "Ll", "Lt", "Lm", "Lo", "Mn", "Mc", "Me", "Nd", "Nl", "No", "Pc", "Pd", "Ps", "Pe", "Pi",
    "Pf", "Po", "Sm", "Sc", "Sk", "So", "Zs", "Zl", "Zp", "Cc", "Cf", "Cs", "Co",
];

/// Coalesced `(lo, hi, category)` runs over every assigned scalar.
fn categories(ucd: &Path) -> Vec<(u32, u32, u8)> {
    let mut category = vec![u8::MAX; MAX_CP as usize + 1];
    for_each_range(
        &ucd.join("DerivedGeneralCategory.txt"),
        |property, lo, hi| {
            if property == "Cn" {
                return;
            }
            let index = CATEGORY_NAMES
                .iter()
                .position(|name| *name == property)
                .unwrap_or_else(|| panic!("unknown General_Category {property}"));
            for cp in lo..=hi.min(MAX_CP) {
                category[cp as usize] = index as u8;
            }
        },
    );
    let mut ranges: Vec<(u32, u32, u8)> = Vec::new();
    for (cp, &value) in category.iter().enumerate() {
        if value == u8::MAX {
            continue;
        }
        let cp = cp as u32;
        match ranges.last_mut() {
            Some(last) if last.1 + 1 == cp && last.2 == value => last.1 = cp,
            _ => ranges.push((cp, cp, value)),
        }
    }
    ranges
}

fn render_message_tables(
    kinds: &[(u32, u32, u8)],
    names: &[(u32, String)],
    categories: &[(u32, u32, u8)],
) -> String {
    let mut out = String::with_capacity(1 << 19);
    out.push_str(
        "//! GENERATED by `cargo run -p sous-core --bin gen-unicode` from the UCD\n\
         //! 17.0.0 extracts in `testdata/ucd/`. Do not edit.\n\
         //!\n\
         //! `galley/sous-unicode.ts`'s kinds and `galley/sous-unicode-names.ts`'s\n\
         //! names, the same rows, and each assigned scalar's General_Category.\n\
         \n",
    );
    let kind_names = KIND_NAMES.map(|name| format!("{name:?}")).join(", ");
    let _ = write!(
        out,
        "#[rustfmt::skip]\n\
         pub(super) const KIND_NAMES: [&str; {}] = [{kind_names}];\n\
         \n\
         /// {} coalesced `(lo, hi, kind)` runs, ascending; `other` has none.\n\
         #[rustfmt::skip]\n\
         pub(super) const KIND_RANGES: &[(u32, u32, u8)] = &[\n",
        KIND_NAMES.len(),
        kinds.len(),
    );
    for chunk in kinds.chunks(4) {
        out.push_str("   ");
        for &(lo, hi, kind) in chunk {
            let _ = write!(out, " (0x{lo:05X}, 0x{hi:05X}, {kind}),");
        }
        out.push('\n');
    }
    out.push_str("];\n\n");
    let category_names = CATEGORY_NAMES.map(|name| format!("{name:?}")).join(", ");
    let _ = write!(
        out,
        "#[rustfmt::skip]\n\
         pub(super) const CATEGORY_NAMES: [&str; {}] = [{category_names}];\n\
         \n\
         /// {} coalesced `(lo, hi, category)` runs, ascending; `Cn` has none.\n\
         #[rustfmt::skip]\n\
         pub(super) const CATEGORIES: &[(u32, u32, u8)] = &[\n",
        CATEGORY_NAMES.len(),
        categories.len(),
    );
    for chunk in categories.chunks(4) {
        out.push_str("   ");
        for &(lo, hi, category) in chunk {
            let _ = write!(out, " (0x{lo:05X}, 0x{hi:05X}, {category}),");
        }
        out.push('\n');
    }
    out.push_str("];\n\n");
    let _ = write!(
        out,
        "/// {} `(scalar, name)` rows, ascending.\n\
         #[rustfmt::skip]\n\
         pub(super) const NAMES: &[(u32, &str)] = &[\n",
        names.len(),
    );
    for (cp, name) in names {
        let _ = writeln!(out, "    (0x{cp:05X}, {name:?}),");
    }
    out.push_str("];\n");
    out
}

// ── Emission ─────────────────────────────────────────────────────────────

fn render(class: &[u16]) -> String {
    let ranges = coalesce(class);
    let astral_start = ranges
        .iter()
        .position(|&(lo, _, _)| lo >= 0x1_0000)
        .expect("plane 1 and above carry classified scalars");
    assert_eq!(
        ranges[astral_start].0, 0x1_0000,
        "a range must start exactly at U+10000 so the astral search is a clean suffix"
    );

    let (index, blocks) = two_level(class);
    let mut out = String::with_capacity(1 << 20);
    let _ = write!(
        out,
        "//! GENERATED by `cargo run -p sous-core --bin gen-unicode` from the\n\
         //! UCD 17.0.0 extracts in `testdata/ucd/`. Do not edit.\n\
         //!\n\
         //! {ranges} nonzero ranges, {blocks} deduplicated {BLOCK}-scalar blocks.\n\
         \n\
         /// Coalesced runs of equal nonzero bits over every plane, ascending.\n\
         #[rustfmt::skip]\n\
         pub(super) const CLASS_RANGES: &[(u32, u32, u16)] = &[\n",
        ranges = ranges.len(),
        blocks = blocks.len(),
    );
    for chunk in ranges.chunks(4) {
        out.push_str("   ");
        for &(lo, hi, bits) in chunk {
            let _ = write!(out, " (0x{lo:05X}, 0x{hi:05X}, 0x{bits:04X}),");
        }
        out.push('\n');
    }
    out.push_str("];\n\n");

    let _ = write!(
        out,
        "/// Index of the first [`CLASS_RANGES`] entry at or above U+10000.\n\
         pub(super) const ASTRAL_START: usize = {astral_start};\n\n\
         /// Flat classes for U+0000..=U+007F: one load, no indirection.\n\
         #[rustfmt::skip]\n\
         pub(super) static ASCII: [u16; 128] = [\n"
    );
    emit_u16_rows(&mut out, &class[..128], 8);
    out.push_str("];\n\n");

    let _ = write!(
        out,
        "/// One [`BLOCKS`] id per BMP `cp >> 6`. A UTF-8 lead/continuation\n\
         /// pair yields the same index without decoding the scalar.\n\
         #[rustfmt::skip]\n\
         pub(super) static BLOCK_INDEX: [u16; {}] = [\n",
        index.len()
    );
    emit_u16_rows(&mut out, &index, 16);
    out.push_str("];\n\n");

    let _ = write!(
        out,
        "/// Deduplicated second-level blocks; block 0 is all-zero.\n\
         #[rustfmt::skip]\n\
         pub(super) static BLOCKS: [[u16; {BLOCK}]; {}] = [\n",
        blocks.len()
    );
    for block in &blocks {
        out.push_str("    [\n");
        emit_u16_rows(&mut out, block, 8);
        out.push_str("    ],\n");
    }
    out.push_str("];\n");
    out
}

fn emit_u16_rows(out: &mut String, values: &[u16], per_row: usize) {
    for row in values.chunks(per_row) {
        out.push_str("    ");
        for value in row {
            let _ = write!(out, "0x{value:04X}, ");
        }
        out.truncate(out.len() - 1);
        out.push('\n');
    }
}

fn coalesce(class: &[u16]) -> Vec<(u32, u32, u16)> {
    let mut ranges: Vec<(u32, u32, u16)> = Vec::new();
    for (cp, &bits) in class.iter().enumerate() {
        if bits == 0 {
            continue;
        }
        let cp = cp as u32;
        match ranges.last_mut() {
            Some(last) if last.1 + 1 == cp && last.2 == bits => last.1 = cp,
            _ => ranges.push((cp, cp, bits)),
        }
    }
    ranges
}

/// The BMP as `cp >> 6` indices into deduplicated blocks. Block ids are
/// assigned in first-seen order, so the emission is deterministic.
fn two_level(class: &[u16]) -> (Vec<u16>, Vec<[u16; BLOCK]>) {
    let mut blocks: Vec<[u16; BLOCK]> = vec![[0; BLOCK]];
    let mut seen: FxHashMap<[u16; BLOCK], u16> = FxHashMap::default();
    seen.insert([0; BLOCK], 0);
    let mut index = Vec::with_capacity(0x1_0000 / BLOCK);
    for base in (0..0x1_0000).step_by(BLOCK) {
        let mut block = [0u16; BLOCK];
        block.copy_from_slice(&class[base..base + BLOCK]);
        let id = *seen.entry(block).or_insert_with(|| {
            blocks.push(block);
            u16::try_from(blocks.len() - 1).expect("BMP holds at most 1024 distinct blocks")
        });
        index.push(id);
    }
    (index, blocks)
}
