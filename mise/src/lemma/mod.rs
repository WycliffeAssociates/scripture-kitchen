//! `fold_lemma/1`: one key for every way a Greek or Hebrew lemma is spelled.
//!
//! ```text
//! Key     θεὸς  θεός  θεός (NFD)                → θεο\u{301}σ      grave is acute, final sigma is σ
//!         ά (U+1F71 oxia)  ά (U+03AC tonos)    → α\u{301}
//!         δι’  δι'  διʼ  δι᾽                   → δι’              one apostrophe
//!         אָמַ֣ר  אָמַר                            → א\u{5b8}מ\u{5b7}ר      cantillation, meteg, U+2060, U+200D gone
//!         שָּׁ (dagesh, then shin dot)  שָּׁ (shin dot, then dagesh)   one order: canonical
//!         אָמַר ≠ אמר   דָּבָר ≠ דֶּבֶר   ἤ ≠ ἡ                       points, dagesh, breathings stay
//!         Στέφανος ≠ στέφανος                    case stays: Stephen is not a crown
//! Loose   אָמַר  אמר                            → אמר              every mark gone
//!         ἤ  ἡ  η  Ἠ                           → η                lowercase
//!         בֶּן־אָדָם                              → בנאדמ            maqaf gone, final letters normal
//! None    anything                             → itself
//! ```
//!
//! A key is for comparing, not for showing: it is decomposed. [`Fold::Key`]
//! (the default) is for exact lookups and joins; [`Fold::Loose`] is for search,
//! where different words meet (ἤ "or" and ἡ "the"), so a lookup by it returns
//! several. [`Fold::None`] is the bytes as given.
//!
//! Decomposition, combining classes and lowercase come from UCD 17.0.0 and
//! cover Greek and Coptic, Greek Extended, combining diacritics, Hebrew and
//! Hebrew presentation forms; outside those blocks Loose lowercases only
//! ASCII, and every other scalar passes through. Changing a rule, a block or the Unicode
//! version is `fold_lemma/2`. Tables: `cargo run -p sous-core --bin gen-lemma`.

use std::borrow::Cow;

use crate::unicode;

mod table;

pub const VERSION: &str = "fold_lemma/1";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Fold {
    None,
    #[default]
    Key,
    Loose,
}

const APOSTROPHE: char = '\u{2019}';

pub fn fold_lemma(text: &str, fold: Fold) -> Cow<'_, str> {
    match fold {
        Fold::None => Cow::Borrowed(text),
        Fold::Key => key(text),
        Fold::Loose => match key(text) {
            Cow::Borrowed(key) => loose(key),
            Cow::Owned(key) => match loose(&key) {
                Cow::Borrowed(_) => Cow::Owned(key),
                Cow::Owned(loose) => Cow::Owned(loose),
            },
        },
    }
}

fn key(text: &str) -> Cow<'_, str> {
    if is_key(text) {
        return Cow::Borrowed(text);
    }
    let mut out: Vec<char> = Vec::with_capacity(text.len());
    for scalar in text.chars() {
        match decomposition(scalar) {
            Some(parts) => parts.chars().for_each(|part| push_key(&mut out, part)),
            None => push_key(&mut out, scalar),
        }
    }
    Cow::Owned(out.into_iter().collect())
}

fn is_key(text: &str) -> bool {
    let mut before = 0;
    text.chars().all(|scalar| {
        let class = combining_class(scalar);
        let ordered = class == 0 || before <= class;
        before = class;
        ordered && key_scalar(scalar) == Some(scalar) && decomposition(scalar).is_none()
    })
}

fn push_key(out: &mut Vec<char>, scalar: char) {
    let Some(scalar) = key_scalar(scalar) else {
        return;
    };
    let class = combining_class(scalar);
    let mut at = out.len();
    if class != 0 {
        while at > 0 && combining_class(out[at - 1]) > class {
            at -= 1;
        }
    }
    out.insert(at, scalar);
}

fn key_scalar(scalar: char) -> Option<char> {
    match scalar {
        '\u{0300}' => Some('\u{0301}'),
        '\u{03C2}' => Some('\u{03C3}'),
        '\'' | '\u{02BC}' | '\u{1FBD}' => Some(APOSTROPHE),
        '\u{0591}'..='\u{05AF}' | '\u{05BD}' | '\u{200D}' | '\u{2060}' => None,
        _ => Some(scalar),
    }
}

fn loose(key: &str) -> Cow<'_, str> {
    if key
        .chars()
        .all(|scalar| loose_scalar(scalar) == Some(scalar))
    {
        return Cow::Borrowed(key);
    }
    Cow::Owned(key.chars().filter_map(loose_scalar).collect())
}

fn loose_scalar(scalar: char) -> Option<char> {
    match scalar {
        '\u{05BE}' => None,
        '\u{05DA}' => Some('\u{05DB}'),
        '\u{05DD}' => Some('\u{05DE}'),
        '\u{05DF}' => Some('\u{05E0}'),
        '\u{05E3}' => Some('\u{05E4}'),
        '\u{05E5}' => Some('\u{05E6}'),
        _ if !scalar.is_ascii() && unicode::class_of(scalar).is_mark() => None,
        _ => Some(lowercase(scalar)),
    }
}

fn decomposition(scalar: char) -> Option<&'static str> {
    if scalar.is_ascii() {
        return None;
    }
    table::DECOMPOSITIONS
        .binary_search_by_key(&scalar, |&(from, _)| from)
        .ok()
        .map(|at| table::DECOMPOSITIONS[at].1)
}

fn combining_class(scalar: char) -> u8 {
    if scalar.is_ascii() {
        return 0;
    }
    table::COMBINING_CLASSES
        .binary_search_by_key(&scalar, |&(from, _)| from)
        .map_or(0, |at| table::COMBINING_CLASSES[at].1)
}

fn lowercase(scalar: char) -> char {
    if scalar.is_ascii() {
        return scalar.to_ascii_lowercase();
    }
    table::LOWERCASE
        .binary_search_by_key(&scalar, |&(from, _)| from)
        .map_or(scalar, |at| table::LOWERCASE[at].1)
}

#[cfg(test)]
mod tests;
