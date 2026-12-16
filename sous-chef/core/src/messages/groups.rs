//! Which group a finding belongs to and how much text it is about: the
//! tables of `sous-groups.ts`.
//!
//! ```text
//! classify(&{ id: "convention.placement.follows.digit", … })  → numbers, span
//! classify(&{ id: "convention.bookRate.follows", digit: false }) → punctuation, book
//! classify(&{ id: "hygiene.unidentified", class: "format" })  → characters, span
//! classify_diagnostic("chapter-gap")                          → Some(verses, chapter)
//! group_message_id("verses")                                  → "group.verses"
//! ```

use super::Message;

pub const GROUPS: [&str; 8] = [
    "verses",
    "usfm",
    "completeness",
    "characters",
    "punctuation",
    "words",
    "numbers",
    "titles",
];

/// How much text a finding is about, widest first.
pub const SCOPES: [&str; 5] = ["project", "book", "chapter", "verse", "span"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Classified {
    pub group: &'static str,
    pub scope: &'static str,
}

const fn at(group: &'static str, scope: &'static str) -> Classified {
    Classified { group, scope }
}

/// `group.<id>`, the group's catalog entry.
pub fn group_message_id(group: &str) -> String {
    format!("group.{group}")
}

fn hygiene_group(class: &str) -> &'static str {
    match class {
        "doubleSpace" | "doubleSpaceAfterSentence" | "unclosedBracket" | "unopenedBracket" => {
            "punctuation"
        }
        "digitInWord" | "digitBeforeCapital" | "spaceInNumber" => "numbers",
        "heldShift" => "words",
        _ => "characters",
    }
}

/// `None` for an id no table names.
pub fn classify(message: &Message) -> Option<Classified> {
    let digit = || {
        if message.params.get("digit").and_then(|v| v.as_bool()) == Some(true) {
            "numbers"
        } else {
            "punctuation"
        }
    };
    let id = message.id;
    Some(match id {
        _ if id.starts_with("hygiene.") => {
            let class = message.params.get("class").and_then(|v| v.as_str())?;
            at(hygiene_group(class), "span")
        }
        "presence.missing" | "presence.extra" | "presence.empty" => at("verses", "verse"),
        "sourceCopy" | "length.long" | "length.short" => at("completeness", "verse"),
        "convention.placement.follows.digit" | "convention.placement.precedes.digit" => {
            at("numbers", "span")
        }
        "convention.placement.inside" => at(digit(), "span"),
        "convention.bookRate.follows" | "convention.bookRate.precedes" => at(digit(), "book"),
        "convention.rarity" | "convention.rarity.lookalike" => at("characters", "span"),
        "convention.casing"
        | "convention.casing.afterMark"
        | "convention.wordLength"
        | "convention.doubled.bare"
        | "convention.doubled.separated"
        | "convention.letterRun"
        | "convention.sentenceStart" => at("words", "span"),
        _ if id.starts_with("convention.") => at("punctuation", "span"),
        "project.mixedQuotes" => at("punctuation", "project"),
        "project.numberShapes" => at("numbers", "project"),
        _ => return None,
    })
}

/// An onion diagnostic's group and scope, by its name; `None` for a name
/// onion does not have.
pub fn classify_diagnostic(name: &str) -> Option<Classified> {
    const USFM: Classified = at("usfm", "span");
    Some(match name {
        "unclosed-note"
        | "unclosed-char"
        | "unclosed-at-eof"
        | "unterminated-container"
        | "unterminated-milestone"
        | "orphan-closer"
        | "orphan-terminator"
        | "orphan-container-end"
        | "content-outside-sidebar-rule"
        | "unknown-marker"
        | "nested-spelling-misuse"
        | "missing-paragraph"
        | "book-code-unknown"
        | "book-code-not-uppercase"
        | "ca-cp-placement"
        | "va-vp-placement"
        | "caller-shape"
        | "numbering-mix"
        | "marker-not-ws-preceded"
        | "delimiter-shape"
        | "empty-paragraph"
        | "attr-trailing-form-deprecated"
        | "attr-both-lists"
        | "attr-terminator-mismatch"
        | "attr-pipe-hint"
        | "attr-unknown-name"
        | "attr-malformed"
        | "attr-required-if"
        | "deprecated-marker"
        | "deprecated-attribute"
        | "marker-out-of-band"
        | "paragraph-before-first-chapter"
        | "delimiter-surplus"
        | "duplicate-usfm"
        | "remove-marker"
        | "block-marker-own-line"
        | "char-marker-line-join"
        | "collapse-blank-lines"
        | "normalize-newlines"
        | "trim-text-edges"
        | "delimiter-single"
        | "designator-ws-single"
        | "marker-ws-at-line-start" => USFM,
        "missing-id" | "duplicate-id" => at("usfm", "book"),
        "chapter-duplicate"
        | "chapter-out-of-order"
        | "chapter-gap"
        | "missing-chapter"
        | "chapter-without-designator"
        | "chapter-ends-early" => at("verses", "chapter"),
        "designator-malformed"
        | "verse-duplicate"
        | "verse-out-of-order"
        | "verse-gap"
        | "missing-verse-one"
        | "verse-before-first-chapter"
        | "verse-without-designator"
        | "verse-beyond-scheme"
        | "designator-glued"
        | "bridge-empty-verses"
        | "dedupe-verse-number" => at("verses", "verse"),
        _ => return None,
    })
}
