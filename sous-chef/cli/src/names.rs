//! The `--names` action: one name's spellings, checked against a source.
//!
//! ```text
//! Aaroni (207)   ← 3 spellings
//!     Aroni (139)   confirmed   LEV 1:5, LEV 1:7, LEV 1:8
//! ```

use std::time::Instant;

use sous_core::names::{
    NameConfig, NameGroup, NameSource, SourceNames, TargetNames, Verdict, name_groups,
};
use sous_core::{BookKey, VerseKey};

use crate::*;

/// Loads the target and the optional source as USFM or vref, then prints
/// every group.
pub(crate) fn run_names(args: &Args) -> Result<(), Box<dyn std::error::Error>> {
    let started = Instant::now();
    let config = NameConfig::default();
    let target = source::load(&args.target, args.parallel)?;
    let names = TargetNames::of(&target, &config);
    let walked = started.elapsed();
    let source = args
        .source
        .as_deref()
        .map(|path| source::load(path, args.parallel))
        .transpose()?
        .unwrap_or_default();
    let lanes: Vec<(BookKey, Vec<VerseKey>, SourceNames)> = source
        .iter()
        .map(|book| {
            (
                ProjectedBook::key(book),
                book.verses().map(|verse| verse.key()).collect(),
                SourceNames::of(book),
            )
        })
        .collect();
    let sources: Vec<NameSource<'_>> = lanes
        .iter()
        .map(|(book, verses, names)| NameSource {
            book: *book,
            verses,
            names,
            crosswalk: None,
        })
        .collect();
    let groups = name_groups(&names, &sources, &config);
    print!("{}", format_names_report(&groups, !sources.is_empty()));
    eprintln!(
        "{} likely names, {} groups in {:?} (walk {:?})",
        names.spellings.len(),
        groups.len(),
        started.elapsed(),
        walked
    );
    Ok(())
}

/// Built as a string so a test can check it without capturing stdout.
pub(crate) fn format_names_report(groups: &[NameGroup], sourced: bool) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let mut dropped = String::new();
    let mut counts = [0usize; 3];
    for group in groups {
        let mut lines = String::new();
        for variant in &group.variants {
            counts[variant.verdict as usize] += 1;
            let line = format!(
                "    {} ({})   {}{}   {}\n",
                variant.spelling.shown,
                variant.spelling.count,
                verdict_name(variant.verdict),
                if variant.distance == 2 {
                    ", two edits"
                } else {
                    ""
                },
                variant.spelling.refs.join(", ")
            );
            match variant.verdict {
                Verdict::Dropped => dropped.push_str(&format!(
                    "    {} ({}) ≠ {} ({})\n",
                    variant.spelling.shown,
                    variant.spelling.count,
                    group.head.shown,
                    group.head.count
                )),
                _ => lines.push_str(&line),
            }
        }
        if lines.is_empty() {
            continue;
        }
        let shown = lines.lines().count();
        let _ = writeln!(
            out,
            "{} ({})   \u{2190} {} spelling{}   {}",
            group.head.shown,
            group.head.count,
            shown,
            if shown == 1 { "" } else { "s" },
            group.head.refs.join(", ")
        );
        out.push_str(&lines);
    }
    let mut head = format!(
        "Possible name spellings: names one edit apart, or two when long. {} confirmed, {} unconfirmed",
        counts[Verdict::Confirmed as usize],
        counts[Verdict::Unconfirmed as usize],
    );
    if sourced {
        let _ = write!(
            head,
            ", {} dropped by the source",
            counts[Verdict::Dropped as usize]
        );
    } else {
        head.push_str("; no source, so nothing is confirmed");
    }
    head.push_str(".\n");
    if !dropped.is_empty() {
        out.push_str("Dropped: the source names someone else in their verses.\n");
        out.push_str(&dropped);
    }
    head + &out
}

fn verdict_name(verdict: Verdict) -> &'static str {
    match verdict {
        Verdict::Confirmed => "confirmed",
        Verdict::Dropped => "dropped",
        Verdict::Unconfirmed => "unconfirmed",
    }
}
