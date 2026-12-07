//! `names()` as JSON: the groups `sous_core::names` found, and the references
//! that kept no name lane.

use serde::Serialize;
use sous_core::names::{NameGroup, Spelling, Verdict};
use wasm_bindgen::prelude::*;

use crate::sous::NameReport;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct NamesJson<'a> {
    groups: Vec<GroupJson<'a>>,
    nameless_references: Vec<&'a str>,
}

#[derive(Serialize)]
struct GroupJson<'a> {
    head: SpellingJson<'a>,
    variants: Vec<VariantJson<'a>>,
}

#[derive(Serialize)]
struct SpellingJson<'a> {
    text: &'a str,
    count: u32,
    refs: &'a [String],
}

#[derive(Serialize)]
struct VariantJson<'a> {
    #[serde(flatten)]
    spelling: SpellingJson<'a>,
    distance: u8,
    verdict: &'static str,
}

fn spelling(spelling: &Spelling) -> SpellingJson<'_> {
    SpellingJson {
        text: &spelling.shown,
        count: spelling.count,
        refs: &spelling.refs,
    }
}

fn group(group: &NameGroup) -> GroupJson<'_> {
    GroupJson {
        head: spelling(&group.head),
        variants: group
            .variants
            .iter()
            .map(|variant| VariantJson {
                spelling: spelling(&variant.spelling),
                distance: variant.distance,
                verdict: match variant.verdict {
                    Verdict::Confirmed => "confirmed",
                    Verdict::Dropped => "dropped",
                    Verdict::Unconfirmed => "unconfirmed",
                },
            })
            .collect(),
    }
}

pub(super) fn names_json(report: &NameReport) -> Result<JsValue, JsError> {
    super::overlay::json(&NamesJson {
        groups: report.groups.iter().map(group).collect(),
        nameless_references: report.nameless.iter().map(|id| id.as_str()).collect(),
    })
}
