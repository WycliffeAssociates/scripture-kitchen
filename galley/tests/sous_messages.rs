//! `sous-messages.ts` and `sous-messages.en.json` name the same ids, every
//! entry is a headline and details, every argument either tier reads is a
//! parameter `describe` declares for that id in `ParamsById`, a `Glyph` or
//! `Glyphs` parameter is shown inside `<g>` and nowhere else, every `Glyph`
//! has a `…Kind`, `…Name` and `…Code` beside it, a `select` over a kind
//! names every kind, and every message is whole sentences: plain text, or one
//! choice with nothing beside it whose every branch is again whole. Each
//! `Group` in `sous-groups.ts` has a `group.<id>` entry too: a short name and
//! one plain sentence, no arguments.
//!
//! ```text
//! ts    "convention.sentenceStart": { glyph: Glyph; word: string; usualWord: string; upper: number } & Spread;
//! json  "convention.sentenceStart": { "headline": "“{word}” is lowercase after <g>{glyph}</g> here; …",
//!                                     "details": "{count, plural, =1 {After <g>{glyph}</g>, … times.} other {…}}" }
//!       arguments of each tier ⊆ declared                   → ok
//!       inside <g> {glyph} = the Glyph params read          → ok
//!       glyph: Glyph beside glyphKind glyphName glyphCode   → ok
//!       {pool, select, quote {…} … other {…}}               → every PoolName
//!       {count, plural, =1 {…} other {…}} and nothing beside → whole
//!       count =1 → "After [?], this project capitalizes the next word 2162 of 2165 times."
//!                                                           → ends a sentence
//! ```
//!
//! Both files are read as text: the TypeScript by its one-id-per-line blocks,
//! the catalog by `sous_core::messages::Catalog`, each string by its ICU
//! MessageFormat parser (`parse_icu`) into a tree.

use std::collections::{BTreeMap, BTreeSet};

use sous_core::messages::{Catalog, Node, parse_icu};

const TS: &str = include_str!("../sous-messages.ts");
const CATALOG: &str = include_str!("../sous-messages.en.json");
const UNICODE: &str = include_str!("../sous-unicode.ts");
const GROUPS: &str = include_str!("../sous-groups.ts");

/// The block from `start` to the first line that is exactly `end`.
fn block<'a>(source: &'a str, start: &str, end: &str) -> &'a str {
    let at = source
        .find(start)
        .unwrap_or_else(|| panic!("no `{start}` in sous-messages.ts"));
    let rest = &source[at + start.len()..];
    let body = &rest[rest.find('\n').map_or(rest.len(), |n| n + 1)..];
    let stop = body
        .lines()
        .position(|line| line == end)
        .unwrap_or_else(|| panic!("`{start}` is never closed by `{end}`"));
    let len: usize = body.lines().take(stop).map(|line| line.len() + 1).sum();
    &body[..len]
}

fn quoted(text: &str) -> Option<&str> {
    let open = text.find('"')?;
    let rest = &text[open + 1..];
    Some(&rest[..rest.find('"')?])
}

fn message_ids() -> BTreeSet<String> {
    let union = block(TS, "export type MessageId =", "");
    union
        .lines()
        .filter_map(|line| line.trim().strip_prefix('|'))
        .map(|member| {
            quoted(member)
                .expect("a MessageId member is a string")
                .to_owned()
        })
        .collect()
}

/// `{ a: T; b: U }` → `{a: T, b: U}`.
fn fields(object: &str) -> BTreeMap<String, String> {
    let inner = object.trim().trim_start_matches('{').trim_end_matches('}');
    inner
        .split(';')
        .filter_map(|field| field.split_once(':'))
        .map(|(name, ty)| (name.trim().to_owned(), ty.trim().to_owned()))
        .collect()
}

/// The fields of `type Name = { … };`.
fn alias(name: &str) -> BTreeMap<String, String> {
    let start = format!("type {name} = ");
    let line = TS
        .lines()
        .find_map(|line| line.strip_prefix(&start))
        .unwrap_or_else(|| panic!("no `{start}` in sous-messages.ts"));
    fields(line.trim_end_matches(';'))
}

fn declared_params() -> BTreeMap<String, BTreeMap<String, String>> {
    let body = block(TS, "export interface ParamsById {", "}");
    body.lines()
        .filter(|line| line.trim_start().starts_with('"'))
        .map(|line| {
            let id = quoted(line).expect("an id").to_owned();
            let ty = line
                .split_once(": ")
                .expect("`id: type`")
                .1
                .trim_end_matches(';');
            let names = ty
                .split('&')
                .map(str::trim)
                .flat_map(|part| {
                    if part.starts_with('{') {
                        fields(part)
                    } else {
                        alias(part)
                    }
                })
                .collect();
            (id, names)
        })
        .collect()
}

/// The catalog: one `{ headline, details }` object per id, as `json.dumps` or
/// any formatter writes it. Anything else in an entry fails here.
fn catalog() -> BTreeMap<String, [String; 2]> {
    Catalog::parse(CATALOG)
        .unwrap_or_else(|why| panic!("{why}"))
        .entries()
        .map(|(id, [headline, details])| (id.to_owned(), [headline.to_owned(), details.to_owned()]))
        .collect()
}

/// `group.<id>` for every member of `export type Group = "a" | "b";`.
fn group_ids() -> BTreeSet<String> {
    let line = GROUPS
        .lines()
        .find_map(|line| line.strip_prefix("export type Group = "))
        .expect("no `export type Group` in sous-groups.ts");
    strings(line)
        .into_iter()
        .map(|group| format!("group.{group}"))
        .collect()
}

/// Every tier of every finding message: `(id, "headline" | "details", text)`.
fn tiers() -> Vec<(String, &'static str, String)> {
    catalog()
        .into_iter()
        .filter(|(id, _)| !id.starts_with("group."))
        .flat_map(|(id, [headline, details])| {
            [(id.clone(), "headline", headline), (id, "details", details)]
        })
        .collect()
}

/// Every quoted string in `text`.
fn strings(text: &str) -> BTreeSet<String> {
    text.split('"')
        .skip(1)
        .step_by(2)
        .map(str::to_owned)
        .collect()
}

/// The values of every enum a parameter may be typed by: each
/// `export type Name = "a" | "b";` in sous-messages.ts, `MarkKind` from
/// sous-unicode.ts, and `Exclude<MarkKind, …>`.
fn enums() -> BTreeMap<String, BTreeSet<String>> {
    let kinds_line = UNICODE
        .lines()
        .find_map(|line| line.strip_prefix("export const MARK_KINDS = "))
        .expect("sous-unicode.ts lists MARK_KINDS");
    let kinds = strings(kinds_line);
    let mut out = BTreeMap::from([("MarkKind".to_owned(), kinds.clone())]);
    let mut rest = TS;
    while let Some(at) = rest.find("export type ") {
        rest = &rest[at + "export type ".len()..];
        let Some((name, body)) = rest.split_once(" =") else {
            break;
        };
        let body = &body[..body.find(';').expect("a type alias ends")];
        let values = if let Some(excluded) = body.trim().strip_prefix("Exclude<MarkKind,") {
            kinds.difference(&strings(excluded)).cloned().collect()
        } else if body.trim_start().starts_with(['"', '|']) {
            strings(body)
        } else {
            continue;
        };
        out.insert(name.trim().to_owned(), values);
    }
    out
}

/// The argument names an ICU message reads, split by whether a `<g>` tag
/// holds them, and the selectors of every `select`.
#[derive(Debug, Default, PartialEq, Eq)]
struct Read {
    names: BTreeSet<String>,
    in_glyph: BTreeSet<String>,
    outside: BTreeSet<String>,
    selects: Vec<(String, BTreeSet<String>)>,
}

fn read(nodes: &[Node]) -> Read {
    fn walk(nodes: &[Node], in_glyph: bool, out: &mut Read) {
        for node in nodes {
            let name = match node {
                Node::Text(_) | Node::Pound => continue,
                Node::Glyph(inner) => {
                    walk(inner, true, out);
                    continue;
                }
                Node::Arg { name, .. } => name,
                Node::Choice {
                    name,
                    plural,
                    branches,
                } => {
                    if !plural {
                        let selectors = branches.iter().map(|(s, _)| s.clone()).collect();
                        out.selects.push((name.clone(), selectors));
                    }
                    for (_, branch) in branches {
                        walk(branch, in_glyph, out);
                    }
                    name
                }
            };
            out.names.insert(name.clone());
            if in_glyph {
                out.in_glyph.insert(name.clone());
            } else {
                out.outside.insert(name.clone());
            }
        }
    }
    let mut out = Read::default();
    walk(nodes, false, &mut out);
    out
}

fn parsed(id: &str, tier: &str, text: &str) -> Vec<Node> {
    parse_icu(text).unwrap_or_else(|why| panic!("{id} {tier}: {why}"))
}

/// Whole sentences only: plain text with simple arguments, or exactly one
/// `select` or `plural` with nothing beside it whose every branch is again a
/// whole message. `#` stands only in a plural's own branch; anywhere else
/// `intl-messageformat` prints it as `#`.
fn whole(nodes: &[Node], in_plural: bool) -> Result<(), String> {
    if let [
        Node::Choice {
            name,
            plural,
            branches,
        },
    ] = nodes
    {
        for (selector, branch) in branches {
            whole(branch, *plural).map_err(|why| format!("{name} {selector} → {why}"))?;
        }
        return Ok(());
    }
    plain(nodes, in_plural)
}

fn plain(nodes: &[Node], in_plural: bool) -> Result<(), String> {
    for node in nodes {
        match node {
            Node::Choice { name, .. } => {
                return Err(format!("`{name}` stands beside text, a fragment"));
            }
            Node::Pound if !in_plural => return Err("`#` outside a plural's own branch".into()),
            Node::Glyph(inner) => plain(inner, in_plural)?,
            _ => {}
        }
    }
    Ok(())
}

/// One choice on the way to a leaf: the argument, whether it is a plural,
/// the branch taken, and every branch it offers.
#[derive(Debug, Clone)]
struct Step {
    name: String,
    selector: String,
}

/// Every branch of a whole message that holds no further choice, with the
/// choices that reach it.
fn leaves(nodes: &[Node]) -> Vec<(Vec<Step>, Vec<Node>)> {
    let [Node::Choice { name, branches, .. }] = nodes else {
        return vec![(Vec::new(), nodes.to_vec())];
    };
    branches
        .iter()
        .flat_map(|(selector, branch)| {
            let step = Step {
                name: name.clone(),
                selector: selector.clone(),
            };
            leaves(branch).into_iter().map(move |(mut path, leaf)| {
                path.insert(0, step.clone());
                (path, leaf)
            })
        })
        .collect()
}

/// A leaf's own words, arguments and tags left out.
fn words(leaf: &[Node]) -> String {
    leaf.iter()
        .map(|node| match node {
            Node::Text(text) => text.clone(),
            Node::Glyph(inner) => words(inner),
            _ => String::new(),
        })
        .collect()
}

/// The last sentence of a leaf ends at `.`, `?` or `!`, with only closing
/// quotes or a closing `<g>` after it.
fn ends_a_sentence(text: &str) -> bool {
    text.trim_end_matches(['”', '’', '"', '»', ']'])
        .ends_with(['.', '?', '!'])
}

#[test]
fn every_message_id_and_group_has_a_catalog_entry_and_nothing_else_does() {
    let groups = group_ids();
    assert_eq!(groups.len(), 8, "the eight groups were read");
    let ids: BTreeSet<String> = message_ids().union(&groups).cloned().collect();
    let catalog: BTreeSet<String> = catalog().into_keys().collect();
    let declared: BTreeSet<String> = declared_params().into_keys().collect();
    assert_eq!(
        ids.difference(&catalog).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "ids with no catalog entry"
    );
    assert_eq!(
        catalog.difference(&ids).collect::<Vec<_>>(),
        Vec::<&String>::new(),
        "catalog entries with no id"
    );
    assert_eq!(message_ids(), declared, "MessageId and ParamsById disagree");
}

/// A group's headline is its name, a few words with no end mark; its details
/// are one plain sentence of what it holds. Neither takes an argument.
#[test]
fn every_group_entry_is_a_name_and_one_plain_sentence() {
    let catalog = catalog();
    for id in group_ids() {
        let [name, details] = &catalog[&id];
        assert!(
            !name.is_empty()
                && name.split(' ').count() <= 4
                && !name.ends_with('.')
                && !name.contains('{'),
            "{id} headline is no short name: {name}"
        );
        let sentence = details.trim_end_matches('.');
        assert!(
            details.ends_with('.') && !sentence.contains(". ") && !details.contains('{'),
            "{id} details are not one plain sentence: {details}"
        );
        for text in [name, details] {
            let lower = text.to_lowercase();
            for word in FORBIDDEN {
                assert!(!lower.contains(word), "{id} says “{word}”");
            }
        }
    }
}

#[test]
fn every_catalog_argument_is_a_declared_parameter() {
    let declared = declared_params();
    for (id, tier, text) in tiers() {
        let used = read(&parsed(&id, tier, &text));
        let params = declared
            .get(&id)
            .unwrap_or_else(|| panic!("{id} declares no parameters"));
        let unknown: Vec<_> = used
            .names
            .iter()
            .filter(|name| !params.contains_key(*name))
            .collect();
        assert!(
            unknown.is_empty(),
            "{id} {tier} reads {unknown:?}, which describe never provides"
        );
    }
}

/// A mark in quotation marks cannot be read when the mark is one (`“"”`), so
/// every `Glyph` or `Glyphs` is shown inside `<g>`, and `<g>` holds nothing
/// else.
#[test]
fn every_glyph_is_shown_inside_a_glyph_tag_and_nothing_else_is() {
    let declared = declared_params();
    for (id, tier, text) in tiers() {
        let used = read(&parsed(&id, tier, &text));
        let glyph = |name: &String| {
            declared[&id]
                .get(name)
                .is_some_and(|ty| ty == "Glyph" || ty == "Glyphs")
        };
        let bare: Vec<_> = used.outside.iter().filter(|name| glyph(name)).collect();
        assert!(bare.is_empty(), "{id} {tier} shows {bare:?} outside <g>");
        let tagged: Vec<_> = used.in_glyph.iter().filter(|name| !glyph(name)).collect();
        assert!(
            tagged.is_empty(),
            "{id} {tier} tags {tagged:?}, which is no Glyph"
        );
    }
}

/// A reader asks "what is a mark?", so every single mark carries its kind,
/// its Unicode name and its code point.
#[test]
fn every_glyph_has_a_kind_a_name_and_a_code_point_beside_it() {
    for (id, params) in declared_params() {
        for (name, ty) in &params {
            if ty != "Glyph" {
                continue;
            }
            for (suffix, want) in [("Kind", "MarkKind"), ("Name", "string"), ("Code", "string")] {
                assert_eq!(
                    params.get(&format!("{name}{suffix}")).map(String::as_str),
                    Some(want),
                    "{id}'s {name} has no {name}{suffix}: {want}"
                );
            }
        }
    }
}

/// A `select` names only values of its parameter's enum, and one over a kind
/// names every kind, so no kind reads as "a punctuation mark" by omission;
/// `other` there stands for the kind `other`.
#[test]
fn every_select_over_an_enum_names_only_its_values_and_every_kind() {
    let declared = declared_params();
    let enums = enums();
    assert!(
        enums["MarkKind"].contains("sentenceEnd"),
        "MarkKind was read"
    );
    assert!(
        !enums["PoolName"].contains("letter"),
        "PoolName excludes letter"
    );
    assert!(
        enums["HygieneName"].contains("noncharacter"),
        "a multi-line enum was read"
    );
    for (id, tier, text) in tiers() {
        let used = read(&parsed(&id, tier, &text));
        for (name, selectors) in &used.selects {
            let Some(ty) = declared[&id].get(name) else {
                continue;
            };
            let Some(values) = enums.get(ty) else {
                continue;
            };
            let stray: Vec<_> = selectors
                .iter()
                .filter(|selector| *selector != "other" && !values.contains(*selector))
                .collect();
            assert!(
                stray.is_empty(),
                "{id} {tier}: {{{name}, select}} names {stray:?}, which is no {ty}"
            );
            if ty == "MarkKind" || ty == "PoolName" {
                let missing: Vec<_> = values.difference(selectors).collect();
                assert!(
                    missing.is_empty(),
                    "{id} {tier}: {{{name}, select}} never names {missing:?}"
                );
            }
        }
    }
}

const FORBIDDEN: [&str; 10] = [
    "error",
    "wrong",
    "unconventional",
    "channel",
    "run shape",
    "placement",
    "nonletter",
    "band",
    "basis point",
    "site",
];

#[test]
fn the_catalog_never_says_what_the_guide_forbids() {
    for (id, tier, text) in tiers() {
        let lower = text.to_lowercase();
        let words: Vec<&str> = lower.split(|c: char| !c.is_alphabetic()).collect();
        for word in FORBIDDEN {
            let said = if word.contains(' ') {
                lower.contains(word)
            } else {
                words
                    .iter()
                    .any(|w| w.strip_suffix('s').unwrap_or(w) == word || *w == word)
            };
            assert!(!said, "{id} {tier} says “{word}”");
        }
    }
}

/// A headline says one fact and at most one alternative; how the check
/// reached it belongs in the details.
#[test]
fn no_headline_explains_the_rule() {
    const INTERNALS: [&str; 5] = [
        "group of this size",
        "stands alone",
        "when another mark follows",
        "of the same kind",
        "usually followed",
    ];
    for (id, [headline, _]) in catalog() {
        for phrase in INTERNALS {
            assert!(!headline.contains(phrase), "{id} headline says “{phrase}”");
        }
    }
}

/// A SentenceStart row counts the mark's handoffs, never the word, so its
/// headline may not say what the project writes instead of the word.
#[test]
fn a_sentence_start_headline_claims_nothing_about_the_word() {
    let [headline, _] = &catalog()["convention.sentenceStart"];
    let used = read(&parsed("convention.sentenceStart", "headline", headline));
    assert!(
        !used.names.contains("usualWord"),
        "the headline reads usualWord: {headline}"
    );
}

/// A straight quote's pair reversed is a swap only under a known facing, so
/// the swapped headline says which way the quote faces; a mark inside a word
/// names no usual class, since the row has none.
#[test]
fn a_straight_quote_swap_names_its_facing_and_inside_names_no_usual() {
    let catalog = catalog();
    let declared = declared_params();
    let [swapped, _] = &catalog["convention.exactNeighbor.swapped"];
    for (path, leaf) in leaves(&parsed("swapped", "headline", swapped)) {
        let facing = &path[0];
        assert_eq!(
            facing.name, "facing",
            "the swapped headline chooses by facing first"
        );
        let named = match facing.selector.as_str() {
            "opening" => "the opening quote",
            "closing" => "the closing quote",
            _ => continue,
        };
        let text = words(&leaf);
        assert!(text.contains(named), "the {named} branch: {text}");
    }
    for id in [
        "convention.exactNeighbor",
        "convention.exactNeighbor.swapped",
        "convention.runShape.swapped",
    ] {
        assert_eq!(
            declared[id].get("facing").map(String::as_str),
            Some("QuoteFacing"),
            "{id}"
        );
    }
    let inside = &declared["convention.placement.inside"];
    assert!(
        inside.contains_key("glyph")
            && inside.contains_key("count")
            && inside.contains_key("book1")
    );
    assert!(
        !inside.contains_key("usual"),
        "a mark inside a word has no usual class"
    );
    for tier in &catalog["convention.placement.inside"] {
        assert!(tier.contains("letter"), "{tier}");
    }
}

/// Rule 1: a translator gets whole sentences, never a fragment glued beside a
/// choice.
#[test]
fn every_message_is_whole_sentences() {
    let broken: Vec<String> = tiers()
        .into_iter()
        .filter_map(|(id, tier, text)| {
            let why = whole(&parsed(&id, tier, &text), false).err()?;
            Some(format!("{id} {tier}: {why}"))
        })
        .collect();
    assert!(
        broken.is_empty(),
        "{} tiers are not whole sentences:\n{}",
        broken.len(),
        broken.join("\n")
    );
}

/// Every branch is reached by some parameters, renders with no argument
/// missing, and ends a sentence, so no branch is dead or a fragment.
#[test]
fn every_branch_ends_a_sentence() {
    let mut broken = Vec::new();
    for (id, tier, text) in tiers() {
        for (path, leaf) in leaves(&parsed(&id, tier, &text)) {
            let route: Vec<String> = path
                .iter()
                .map(|step| format!("{} {}", step.name, step.selector))
                .collect();
            let starts =
                matches!(leaf.first(), Some(Node::Text(t)) if t.starts_with(char::is_whitespace));
            let ends = matches!(leaf.last(), Some(Node::Text(t)) if t.trim_end() == t && ends_a_sentence(t));
            if starts || !ends {
                broken.push(format!("{id} {tier} [{}]", route.join(" › ")));
            }
        }
    }
    assert!(
        broken.is_empty(),
        "not a whole sentence:\n{}",
        broken.join("\n")
    );
}

/// Rule 2: where branches would multiply, `describe` picks a more specific
/// id, each a few whole sentences.
#[test]
fn no_message_has_more_than_sixteen_branches() {
    for (id, tier, text) in tiers() {
        let n = leaves(&parsed(&id, tier, &text)).len();
        assert!(
            n <= 16,
            "{id} {tier} has {n} branches; split it into ids describe chooses among"
        );
    }
}

/// The parser itself: a nested branch, a styled number, tags, and the
/// refusals.
#[test]
fn the_icu_reader_finds_names_and_refuses_bad_shapes() {
    let read = read(
        &parse_icu(
            "<g>{a}</g> {n, plural, one {only <g>{b}</g>} other {# of {c, number, ::percent .#}}}",
        )
        .unwrap(),
    );
    let set = |names: &[&str]| names.iter().copied().map(String::from).collect();
    assert_eq!(read.names, set(&["a", "b", "c", "n"]));
    assert_eq!(read.in_glyph, set(&["a", "b"]));
    assert_eq!(read.outside, set(&["c", "n"]));
    assert!(parse_icu("{s, select, x {y}}").is_err(), "no other");
    assert!(
        parse_icu("{s, select, x {y} x {z} other {w}}").is_err(),
        "twice"
    );
    assert!(parse_icu("{a").is_err(), "unclosed");
    assert!(parse_icu("a}").is_err(), "stray");
    assert!(parse_icu("<g>{a}").is_err(), "unclosed tag");
    assert!(parse_icu("{a}</g>").is_err(), "stray tag");
    assert!(
        parse_icu("<g>{n, plural, other {x</g>}}").is_err(),
        "a tag across a branch"
    );
    assert!(parse_icu("<b>{a}</b>").is_err(), "a tag other than g");
}

/// Whole sentences: a choice with text beside it is a fragment, a choice
/// nested as a whole branch is not, and `#` belongs to its own plural.
#[test]
fn whole_sentences_refuse_a_fragment_and_take_a_nested_choice() {
    let check = |text: &str| whole(&parse_icu(text).unwrap(), false);
    assert!(check("Plain <g>{a}</g> and {n, number}.").is_ok());
    assert!(check("{n, plural, =1 {One.} other {# of them.}}").is_ok());
    assert!(check("{s, select, x {{n, plural, other {# here.}}} other {None.}}").is_ok());
    assert!(
        check("{n, plural, other {# here}} today.").is_err(),
        "text beside"
    );
    assert!(check(" {s, select, other {A.}}").is_err(), "a space beside");
    assert!(
        check("{n, plural, other {{s, select, other {# here.}}}}").is_err(),
        "# in a select"
    );
    assert!(check("# here.").is_err(), "# outside a plural");
    assert!(
        check("<g>{s, select, other {x}}</g>.").is_err(),
        "a choice in a tag"
    );

    let nodes =
        parse_icu("{s, select, x {{n, plural, =1 {One.} other {# x.}}} other {None.}}").unwrap();
    let found = leaves(&nodes);
    let routes: Vec<String> = found
        .iter()
        .map(|(path, _)| {
            let steps: Vec<String> = path
                .iter()
                .map(|s| format!("{} {}", s.name, s.selector))
                .collect();
            steps.join(" › ")
        })
        .collect();
    assert_eq!(routes, ["s x › n =1", "s x › n other", "s other"]);

    assert!(ends_a_sentence("He said “Go.”"));
    assert!(ends_a_sentence("[x] is here."));
    assert!(!ends_a_sentence("[x] is here"));
    assert!(!ends_a_sentence("all in [ISA]"));
}
