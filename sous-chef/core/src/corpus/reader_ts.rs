//! Renders `reader.ts` from the Rust-owned wire schema.
//!
//! ```text
//! generated_reader_ts() → reader.ts.tmpl with every @@PLACEHOLDER@@ filled
//!   from the layout consts, so the two readers cannot drift.
//! ```

use super::codes::finding_codes;
use super::*;
use crate::codec::{
    Anchor, HygieneClass, HygieneSite, Placement, PresenceKind, RECORD_BOOK_INDEX_OFFSET,
    RECORD_BOOK_SCOPE_OFFSET, RECORD_CODE_OFFSET, RECORD_FLAGS_OFFSET, RECORD_FROM_OFFSET,
    RECORD_LEN, RECORD_PROJECT_SCOPE_OFFSET, RECORD_TO_OFFSET, Reasons,
};
use crate::judge::{BOOK_RATE_MIN_BOOKS, Channel, Cluster, Staircase};
use crate::substrate::{OuterClass, RUN_BUCKETS};
use crate::unicode::Pool;
use crate::words::{Form, LETTER_RUN_MAX, LETTER_RUN_MIN};

/// Every finding code with its rule, as `line` renders it.
fn sous_codes(line: impl Fn(&str, &str) -> String) -> Vec<String> {
    finding_codes()
        .iter()
        .map(|code| line(&code.code, code.rule))
        .collect()
}

/// Render the checked-in TypeScript reader from the Rust-owned wire schema.
pub fn generated_reader_ts() -> String {
    let substitutions: [(&str, String); 104] = [
        ("@@MAGIC@@", format!("0x{MAGIC:08x}")),
        ("@@FORMAT_VERSION@@", FORMAT_VERSION.to_string()),
        ("@@FLAG_UTF16@@", FLAG_UTF16.to_string()),
        (
            "@@HYGIENE_CLASSES@@",
            HygieneClass::ALL
                .iter()
                .map(|class| format!("\"{}\"", class.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@HYGIENE_PLACEMENTS@@",
            Placement::ALL
                .iter()
                .map(|placement| format!("\"{}\"", placement.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@HYGIENE_ANCHORS@@",
            Anchor::ALL
                .iter()
                .map(|anchor| format!("\"{}\"", anchor.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@HYGIENE_SITE_ANCHOR_SHIFT@@",
            HygieneSite::ANCHOR_SHIFT.to_string(),
        ),
        (
            "@@HYGIENE_SITE_ONE_UNIT@@",
            format!("0x{:02x}", HygieneSite::ONE_UNIT),
        ),
        (
            "@@HYGIENE_SITE_LONE_IS_SILENT@@",
            format!("0x{:02x}", HygieneSite::LONE_IS_SILENT),
        ),
        (
            "@@PRESENCE_KINDS@@",
            PresenceKind::ALL
                .iter()
                .map(|kind| format!("\"{}\"", kind.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@SOUS_CODE_UNION@@",
            sous_codes(|code, rule| format!("  /** {rule} */\n  | \"{code}\"")).join("\n"),
        ),
        (
            "@@SOUS_CODES@@",
            sous_codes(|code, _| format!("  \"{code}\",")).join("\n"),
        ),
        ("@@HEADER_BYTES@@", HEADER_BYTES.to_string()),
        (
            "@@DIRECTORY_ENTRY_BYTES@@",
            DIRECTORY_ENTRY_BYTES.to_string(),
        ),
        ("@@RECORD_LEN@@", RECORD_LEN.to_string()),
        ("@@HEADER_MAGIC_OFFSET@@", HEADER_MAGIC_OFFSET.to_string()),
        (
            "@@HEADER_VERSION_OFFSET@@",
            HEADER_VERSION_OFFSET.to_string(),
        ),
        ("@@HEADER_FLAGS_OFFSET@@", HEADER_FLAGS_OFFSET.to_string()),
        (
            "@@HEADER_BOOK_COUNT_OFFSET@@",
            HEADER_BOOK_COUNT_OFFSET.to_string(),
        ),
        (
            "@@HEADER_RECORD_LEN_OFFSET@@",
            HEADER_RECORD_LEN_OFFSET.to_string(),
        ),
        (
            "@@HEADER_TOTAL_FINDINGS_OFFSET@@",
            HEADER_TOTAL_FINDINGS_OFFSET.to_string(),
        ),
        (
            "@@HEADER_PATTERN_COUNT_OFFSET@@",
            HEADER_PATTERN_COUNT_OFFSET.to_string(),
        ),
        (
            "@@HEADER_PATTERN_OFFSET_OFFSET@@",
            HEADER_PATTERN_OFFSET_OFFSET.to_string(),
        ),
        (
            "@@HEADER_SNAPSHOT_ID_OFFSET@@",
            HEADER_SNAPSHOT_ID_OFFSET.to_string(),
        ),
        (
            "@@HEADER_CLUSTER_COUNT_OFFSET@@",
            HEADER_CLUSTER_COUNT_OFFSET.to_string(),
        ),
        (
            "@@HEADER_CLUSTER_OFFSET_OFFSET@@",
            HEADER_CLUSTER_OFFSET_OFFSET.to_string(),
        ),
        ("@@CLUSTER_ENTRY_BYTES@@", CLUSTER_ENTRY_BYTES.to_string()),
        (
            "@@HEADER_TERMINAL_COUNT_OFFSET@@",
            HEADER_TERMINAL_COUNT_OFFSET.to_string(),
        ),
        (
            "@@HEADER_TERMINAL_OFFSET_OFFSET@@",
            HEADER_TERMINAL_OFFSET_OFFSET.to_string(),
        ),
        ("@@TERMINAL_ENTRY_BYTES@@", TERMINAL_ENTRY_BYTES.to_string()),
        (
            "@@TERMINAL_GLYPH_OFFSET@@",
            TERMINAL_GLYPH_OFFSET.to_string(),
        ),
        (
            "@@TERMINAL_CONTEXT_OFFSET@@",
            TERMINAL_CONTEXT_OFFSET.to_string(),
        ),
        (
            "@@TERMINAL_UPPER_OFFSET@@",
            TERMINAL_UPPER_OFFSET.to_string(),
        ),
        (
            "@@TERMINAL_CASED_OFFSET@@",
            TERMINAL_CASED_OFFSET.to_string(),
        ),
        ("@@TERMINAL_QUOTED@@", TERMINAL_QUOTED.to_string()),
        (
            "@@HEADER_PROJECT_COUNT_OFFSET@@",
            HEADER_PROJECT_COUNT_OFFSET.to_string(),
        ),
        (
            "@@HEADER_PROJECT_OFFSET_OFFSET@@",
            HEADER_PROJECT_OFFSET_OFFSET.to_string(),
        ),
        ("@@PROJECT_ENTRY_BYTES@@", PROJECT_ENTRY_BYTES.to_string()),
        ("@@PROJECT_KIND_OFFSET@@", PROJECT_KIND_OFFSET.to_string()),
        ("@@PROJECT_KEY_OFFSET@@", PROJECT_KEY_OFFSET.to_string()),
        (
            "@@PROJECT_MEMBER_COUNT_OFFSET@@",
            PROJECT_MEMBER_COUNT_OFFSET.to_string(),
        ),
        ("@@PROJECT_MEMBER_BYTES@@", PROJECT_MEMBER_BYTES.to_string()),
        (
            "@@PROJECT_MEMBER_OCCURRENCES_OFFSET@@",
            PROJECT_MEMBER_OCCURRENCES_OFFSET.to_string(),
        ),
        (
            "@@PROJECT_MEMBER_ATOM_COUNT_OFFSET@@",
            PROJECT_MEMBER_ATOM_COUNT_OFFSET.to_string(),
        ),
        (
            "@@PROJECT_MEMBER_BOOK_COUNT_OFFSET@@",
            PROJECT_MEMBER_BOOK_COUNT_OFFSET.to_string(),
        ),
        ("@@PROJECT_MEMBER_ATOMS@@", PROJECT_MEMBER_ATOMS.to_string()),
        (
            "@@PROJECT_KINDS@@",
            names(crate::project::ProjectKey::KIND_NAMES.iter().copied()),
        ),
        (
            "@@QUOTE_GROUPS@@",
            names(
                crate::project::QuoteGroup::ALL
                    .iter()
                    .map(|group| group.name()),
            ),
        ),
        (
            "@@QUOTE_PLACEMENTS@@",
            names(
                crate::project::QuotePlacement::ALL
                    .iter()
                    .map(|placement| placement.name()),
            ),
        ),
        ("@@TERMINAL_BRACKETED@@", TERMINAL_BRACKETED.to_string()),
        (
            "@@CLUSTER_PATTERN_OFFSET@@",
            CLUSTER_PATTERN_OFFSET.to_string(),
        ),
        (
            "@@CLUSTER_ATOM_COUNT_OFFSET@@",
            CLUSTER_ATOM_COUNT_OFFSET.to_string(),
        ),
        ("@@CLUSTER_FLAGS_OFFSET@@", CLUSTER_FLAGS_OFFSET.to_string()),
        ("@@CLUSTER_COUNT_OFFSET@@", CLUSTER_COUNT_OFFSET.to_string()),
        ("@@CLUSTER_RECURRING@@", CLUSTER_RECURRING.to_string()),
        ("@@CLUSTER_TRUNCATED@@", CLUSTER_TRUNCATED.to_string()),
        ("@@CLUSTER_FACING_SHIFT@@", CLUSTER_FACING_SHIFT.to_string()),
        ("@@CLUSTER_ATOMS@@", Cluster::ATOMS.to_string()),
        ("@@CLUSTERS_PER_ROW@@", Cluster::PER_ROW.to_string()),
        ("@@PATTERN_ROW_LEN@@", PATTERN_ROW_LEN.to_string()),
        ("@@PATTERN_GLYPH_OFFSET@@", PATTERN_GLYPH_OFFSET.to_string()),
        (
            "@@PATTERN_NEIGHBOR_OFFSET@@",
            PATTERN_NEIGHBOR_OFFSET.to_string(),
        ),
        (
            "@@PATTERN_CHANNEL_OFFSET@@",
            PATTERN_CHANNEL_OFFSET.to_string(),
        ),
        ("@@PATTERN_KEY_OFFSET@@", PATTERN_KEY_OFFSET.to_string()),
        ("@@PATTERN_BAND_OFFSET@@", PATTERN_BAND_OFFSET.to_string()),
        ("@@PATTERN_FLAGS_OFFSET@@", PATTERN_FLAGS_OFFSET.to_string()),
        ("@@PATTERN_LOOKALIKE@@", PATTERN_LOOKALIKE.to_string()),
        (
            "@@PATTERN_NUMERATOR_OFFSET@@",
            PATTERN_NUMERATOR_OFFSET.to_string(),
        ),
        (
            "@@PATTERN_DENOMINATOR_OFFSET@@",
            PATTERN_DENOMINATOR_OFFSET.to_string(),
        ),
        ("@@PATTERN_SHARE_OFFSET@@", PATTERN_SHARE_OFFSET.to_string()),
        ("@@PATTERN_BOOKS_OFFSET@@", PATTERN_BOOKS_OFFSET.to_string()),
        (
            "@@PATTERN_FACING_OFFSET@@",
            PATTERN_FACING_OFFSET.to_string(),
        ),
        ("@@PATTERN_USUAL_OFFSET@@", PATTERN_USUAL_OFFSET.to_string()),
        (
            "@@PATTERN_USUAL_COUNT_OFFSET@@",
            PATTERN_USUAL_COUNT_OFFSET.to_string(),
        ),
        (
            "@@PATTERN_OTHER_COUNT_OFFSET@@",
            PATTERN_OTHER_COUNT_OFFSET.to_string(),
        ),
        ("@@PATTERN_BAND_NONE@@", PATTERN_BAND_NONE.to_string()),
        ("@@PATTERN_DIGIT_GLYPH@@", PATTERN_DIGIT_GLYPH.to_string()),
        ("@@BAND_STEPS@@", Staircase::STEPS.to_string()),
        ("@@LETTER_RUN_MIN@@", LETTER_RUN_MIN.to_string()),
        ("@@LETTER_RUN_MAX@@", LETTER_RUN_MAX.to_string()),
        ("@@RUN_BUCKETS@@", RUN_BUCKETS.to_string()),
        (
            "@@DIRECTIONLESS_QUOTES@@",
            crate::unicode::directionless_quotes()
                .iter()
                .map(|scalar| format!("0x{scalar:x}"))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        ("@@BOOK_RATE_MIN_BOOKS@@", BOOK_RATE_MIN_BOOKS.to_string()),
        (
            "@@CHANNELS@@",
            Channel::ALL
                .iter()
                .map(|channel| format!("\"{}\"", channel.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@POOLS@@",
            Pool::ALL
                .iter()
                .map(|pool| format!("\"{}\"", pool.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@OUTER_CLASSES@@",
            OuterClass::ALL
                .iter()
                .map(|class| format!("\"{}\"", class.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@FACINGS@@",
            crate::substrate::Facing::ALL
                .iter()
                .map(|facing| format!("\"{}\"", facing.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@CASING_FORMS@@",
            Form::ALL
                .iter()
                .map(|form| format!("\"{}\"", form.name()))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        (
            "@@CONVENTION_REASONS@@",
            Reasons::NAMES
                .iter()
                .map(|name| format!("\"{name}\""))
                .collect::<Vec<_>>()
                .join(", "),
        ),
        ("@@DIRECTORY_KEY_OFFSET@@", DIRECTORY_KEY_OFFSET.to_string()),
        (
            "@@DIRECTORY_KEY_TERMINATOR_OFFSET@@",
            DIRECTORY_KEY_TERMINATOR_OFFSET.to_string(),
        ),
        (
            "@@DIRECTORY_LENGTH_OFFSET@@",
            DIRECTORY_LENGTH_OFFSET.to_string(),
        ),
        (
            "@@DIRECTORY_SECTION_OFFSET@@",
            DIRECTORY_SECTION_OFFSET.to_string(),
        ),
        (
            "@@DIRECTORY_FINDING_COUNT_OFFSET@@",
            DIRECTORY_FINDING_COUNT_OFFSET.to_string(),
        ),
        ("@@DIRECTORY_ID_OFFSET@@", DIRECTORY_ID_OFFSET.to_string()),
        ("@@ID_PREFIX_BYTES@@", ID_PREFIX_BYTES.to_string()),
        ("@@SECTION_ALIGNMENT@@", SECTION_ALIGNMENT.to_string()),
        ("@@RECORD_FROM_OFFSET@@", RECORD_FROM_OFFSET.to_string()),
        ("@@RECORD_TO_OFFSET@@", RECORD_TO_OFFSET.to_string()),
        (
            "@@RECORD_BOOK_INDEX_OFFSET@@",
            RECORD_BOOK_INDEX_OFFSET.to_string(),
        ),
        ("@@RECORD_CODE_OFFSET@@", RECORD_CODE_OFFSET.to_string()),
        ("@@RECORD_FLAGS_OFFSET@@", RECORD_FLAGS_OFFSET.to_string()),
        (
            "@@RECORD_BOOK_SCOPE_OFFSET@@",
            RECORD_BOOK_SCOPE_OFFSET.to_string(),
        ),
        (
            "@@RECORD_PROJECT_SCOPE_OFFSET@@",
            RECORD_PROJECT_SCOPE_OFFSET.to_string(),
        ),
    ];

    let mut text = include_str!("../../reader.ts.tmpl").to_string();
    for (placeholder, value) in substitutions {
        text = text.replace(placeholder, &value);
    }
    text
}

fn names<'a>(names: impl Iterator<Item = &'a str>) -> String {
    names
        .map(|name| format!("\"{name}\""))
        .collect::<Vec<_>>()
        .join(", ")
}
