use super::HygieneFinding;
use crate::judge::BracketConfig;
use crate::{HygieneClass, HygieneSite, TextRange};

/// The most opens the stack holds; a deeper open drops the oldest.
pub const BRACKET_DEPTH: usize = 8;

/// One paired bracket in verse text and the verse it stands in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BracketMark {
    span: TextRange,
    verse: u32,
    site: HygieneSite,
    pair: u8,
    opens: bool,
}

impl BracketMark {
    /// The bracket `text[at..]`, in verse `verse` of its chapter.
    pub(crate) fn at(
        text: &str,
        at: usize,
        scalar: char,
        verse: u32,
        pair: u8,
        opens: bool,
    ) -> Self {
        let sited = HygieneFinding::sited(
            text,
            HygieneClass::UnclosedBracket,
            at,
            at + scalar.len_utf8(),
        );
        Self {
            span: sited.span(),
            verse,
            site: sited.site(),
            pair,
            opens,
        }
    }

    pub const fn span(self) -> TextRange {
        self.span
    }

    /// The verse's position among the book's verse rows, or its chapter's.
    pub const fn verse(self) -> u32 {
        self.verse
    }

    /// The pair's position in `unicode::bracket_pair`'s table.
    pub const fn pair(self) -> u8 {
        self.pair
    }

    pub const fn opens(self) -> bool {
        self.opens
    }

    /// The same mark in book coordinates.
    pub(crate) fn rebased(self, start: u32, verses: u32) -> Self {
        Self {
            span: TextRange::new(self.span.from() + start, self.span.to() + start)
                .expect("a rebased chapter span keeps its order"),
            verse: self.verse + verses,
            ..self
        }
    }

    fn finding(self, class: HygieneClass) -> HygieneFinding {
        HygieneFinding {
            class,
            span: self.span,
            run: 1,
            site: self.site,
        }
    }
}

/// Every unmatched bracket of one book's marks, in book order.
pub fn unmatched(marks: &[BracketMark], config: &BracketConfig) -> Vec<HygieneFinding> {
    let mut out = Vec::new();
    if !config.enabled {
        return out;
    }
    let max = config.max_verses.max(1);
    let unclosed = |mark: BracketMark| mark.finding(HygieneClass::UnclosedBracket);
    let mut stack: Vec<BracketMark> = Vec::with_capacity(BRACKET_DEPTH);
    let mut lost_until: Option<u32> = None;
    for &mark in marks {
        let expired = stack
            .iter()
            .take_while(|open| mark.verse - open.verse >= max)
            .count();
        out.extend(stack.drain(..expired).map(unclosed));
        if lost_until.is_some_and(|until| mark.verse >= until) {
            lost_until = None;
        }
        if mark.opens {
            if stack.len() == BRACKET_DEPTH {
                let dropped = stack.remove(0);
                lost_until = lost_until.max(Some(dropped.verse + max));
            }
            stack.push(mark);
        } else if let Some(at) = stack.iter().rposition(|open| open.pair == mark.pair) {
            out.extend(stack.drain(at + 1..).map(unclosed));
            stack.pop();
        } else if lost_until.is_some() {
            stack.clear();
        } else {
            out.push(mark.finding(HygieneClass::UnopenedBracket));
        }
    }
    out.extend(stack.into_iter().map(unclosed));
    out.sort_by_key(|finding| finding.span().from());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::judge::BracketConfig;
    use crate::words::{fold_book, walk::walk};
    use crate::{ChapterObs, Verse, VerseKey};

    const ON: BracketConfig = BracketConfig {
        enabled: true,
        max_verses: 20,
    };

    /// One chapter's text, one verse per line, and its verse rows.
    fn chapter(number: u16, lines: &[&str]) -> (String, Vec<Verse>) {
        let mut text = String::new();
        let mut verses = Vec::new();
        for (at, line) in lines.iter().enumerate() {
            let from = text.len() as u32;
            text.push_str(line);
            text.push('\n');
            let first = at as u16 + 1;
            verses.push(Verse::new(
                VerseKey::new(number, first, first).unwrap(),
                TextRange::new(from, text.len() as u32).unwrap(),
            ));
        }
        (text, verses)
    }

    /// The unmatched brackets of a book of chapters, as `(class, bracket)`.
    fn book(chapters: &[&[&str]], config: &BracketConfig) -> Vec<(HygieneClass, String)> {
        let built: Vec<(String, Vec<Verse>)> = chapters
            .iter()
            .enumerate()
            .map(|(at, lines)| chapter(at as u16 + 1, lines))
            .collect();
        let rows: Vec<_> = built
            .iter()
            .map(|(text, verses)| walk(text, verses))
            .collect();
        let mut start = 0u32;
        let mut text = String::new();
        let obs: Vec<ChapterObs<_>> = built
            .iter()
            .zip(&rows)
            .map(|((chapter, _), row)| {
                let at = start;
                start += chapter.len() as u32;
                text.push_str(chapter);
                ChapterObs {
                    start: at,
                    obs: row,
                }
            })
            .collect();
        unmatched(fold_book(&obs).brackets(), config)
            .into_iter()
            .map(|finding| {
                let span = finding.span();
                (
                    finding.class(),
                    text[span.from() as usize..span.to() as usize].to_string(),
                )
            })
            .collect()
    }

    fn one(lines: &[&str]) -> Vec<(HygieneClass, String)> {
        book(&[lines], &ON)
    }

    fn unclosed(text: &str) -> (HygieneClass, String) {
        (HygieneClass::UnclosedBracket, text.to_string())
    }

    fn unopened(text: &str) -> (HygieneClass, String) {
        (HygieneClass::UnopenedBracket, text.to_string())
    }

    #[test]
    fn nested_pairs_of_every_kind_are_silent() {
        assert!(one(&["(a [b {c} d] e) \u{2045}f\u{2046} \u{ff08}g\u{ff09}"]).is_empty());
    }

    #[test]
    fn a_close_with_nothing_open_and_an_open_never_closed_are_named() {
        assert_eq!(one(&["Selah)", "ati],"]), [unopened(")"), unopened("]")]);
        assert_eq!(one(&["( uwakusefya"]), [unclosed("(")]);
    }

    #[test]
    fn a_stray_open_inside_a_pair_is_named_and_the_pair_still_closes() {
        assert_eq!(one(&["(ba p[ali na)"]), [unclosed("[")]);
        assert_eq!(one(&["(ba ati] na)"]), [unopened("]")]);
    }

    #[test]
    fn a_crossed_pair_names_the_inner_open_and_the_late_close() {
        assert_eq!(one(&["( a [ b ) c ]"]), [unclosed("["), unopened("]")]);
    }

    #[test]
    fn a_quote_is_no_bracket() {
        assert!(one(&["\u{201c}a \u{300c}b \u{ff62}c \u{ab}d"]).is_empty());
    }

    #[test]
    fn a_pair_twelve_verses_long_closes_and_an_open_expires_at_its_twenty_first_verse() {
        let mut lines = vec!["x"; 21];
        lines[8] = "[Jesus rose";
        lines[19] = "signs.]";
        assert!(one(&lines).is_empty());
        let mut lines = vec!["x"; 21];
        lines[0] = "(a";
        lines[19] = "b)";
        assert!(one(&lines).is_empty());
        lines[19] = "x";
        lines[20] = "b)";
        assert_eq!(one(&lines), [unclosed("("), unopened(")")]);
    }

    #[test]
    fn an_open_carries_across_a_chapter_break() {
        let mut seven = vec!["x"; 53];
        seven[52] = "[Then everyone went home.";
        let mut eight = vec!["x"; 11];
        eight[10] = "sin no more.\"]";
        let tight = BracketConfig {
            max_verses: 11,
            ..ON
        };
        assert!(book(&[&seven, &eight], &ON).is_empty());
        assert_eq!(
            book(&[&seven, &eight], &tight),
            [unclosed("["), unopened("]")]
        );
        assert!(
            book(
                &[&seven, &eight],
                &BracketConfig {
                    max_verses: 12,
                    ..ON
                }
            )
            .is_empty()
        );
    }

    #[test]
    fn a_stack_past_its_depth_never_names_what_the_lost_open_decided() {
        assert!(one(&["[ ( ( ( ( ( ( ( ( ]"]).is_empty());
        assert!(one(&["( ( ( ( ( ( ( ( ( ) ) ) ) ) ) ) ) )"]).is_empty());
        assert_eq!(one(&["( ( ( ( ( ( ( ( ("]).len(), BRACKET_DEPTH);
    }

    #[test]
    fn a_close_is_named_again_once_every_lost_open_has_expired() {
        let mut lines = vec!["x"; 22];
        lines[0] = "[ ( ( ( ( ( ( ( ( ) ) ) ) ) ) ) )";
        lines[21] = "]";
        assert_eq!(one(&lines), [unopened("]")]);
        lines[21] = "x";
        lines[1] = "]";
        assert!(one(&lines).is_empty());
    }

    #[test]
    fn switched_off_names_nothing() {
        let off = BracketConfig {
            enabled: false,
            ..ON
        };
        assert!(book(&[&["( ]"]], &off).is_empty());
    }
}
