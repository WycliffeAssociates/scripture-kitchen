//! Per-verse link coverage, ranked for review: the share of a verse's
//! content source words with a link at `min_conf` or above.
//!
//! ```text
//! coverage(&verses, &CoverageOpts::default())
//!   → [Covered { key: MAT 5:34, linked: 0, any_link: false, … },   no link at all: first, in verse order
//!      Covered { key: MAT 7:10, linked: 0, any_link: false, … },
//!      Covered { key: MRK 9:40, linked: 0, any_link: true, … },     then ascending linked / content
//!      …                                                                    ties in verse order
//!      Covered { key: REV 22:21, linked == content, … }]
//!                                         a Bemba draft, zero-shot head links: 165 of 7,665 verses lead
//! ```
//!
//! Verses the aligner linked nothing in lead: on draft histories they were
//! rewritten 2.5–30× more often than others. Where to cut the list is the
//! caller's. A verse with no target words, or fewer than `min_content`
//! content words, is left out: an empty verse is sous's to report.

use crate::check::Verse;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoverageOpts {
    /// A content word counts as linked through a link at this confidence.
    pub min_conf: f32,
    /// Verses with fewer content words are left out.
    pub min_content: usize,
}

impl Default for CoverageOpts {
    fn default() -> Self {
        Self { min_conf: 0.5, min_content: 3 }
    }
}

/// One verse's coverage: `linked` of its `content` source words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Covered {
    pub key: u32,
    pub linked: u32,
    pub content: u32,
    /// Any link in the verse at all, at any confidence and from any word.
    pub any_link: bool,
}

impl Covered {
    pub fn share(&self) -> f64 {
        f64::from(self.linked) / f64::from(self.content)
    }
}

/// The review list: verses with no link first, then ascending by share,
/// ties in the order given.
pub fn coverage(verses: &[Verse], opts: &CoverageOpts) -> Vec<Covered> {
    let mut out: Vec<Covered> = verses
        .iter()
        .filter_map(|v| {
            let content = v.source.iter().filter(|w| w.content).count();
            if content < opts.min_content || v.words.is_empty() {
                return None;
            }
            let (m, n) = (v.source.len() as u32, v.words.len() as u32);
            let mut hit = vec![false; v.source.len()];
            let mut any_link = false;
            for l in v.links.iter().filter(|l| l.source < m && l.target < n) {
                any_link = true;
                hit[l.source as usize] |= l.conf >= opts.min_conf;
            }
            let linked = v.source.iter().zip(&hit).filter(|(w, h)| w.content && **h).count();
            Some(Covered { key: v.key, linked: linked as u32, content: content as u32, any_link })
        })
        .collect();
    // exact: a/b < c/d as a·d < c·b; the sort is stable
    out.sort_by(|a, b| {
        a.any_link
            .cmp(&b.any_link)
            .then((u64::from(a.linked) * u64::from(b.content)).cmp(&(u64::from(b.linked) * u64::from(a.content))))
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fastloop::{Link, Origin, SourceWord};

    fn link(source: u32, target: u32, conf: f32) -> Link {
        Link { source, target, conf, origin: Origin::Cold }
    }

    #[test]
    fn unlinked_verses_lead_then_ascending_share_with_ties_in_order() {
        let c = SourceWord { id: 1, lemma: 1, content: true };
        let f = SourceWord { id: 2, lemma: 2, content: false };
        let (s4, s3, s2) = ([c, c, c, f], [c, c, c], [c, c, f]);
        let half = [link(0, 0, 0.9), link(1, 1, 0.4), link(3, 2, 1.0)]; // 1 of 3
        let full = [link(0, 0, 0.5), link(1, 1, 0.6), link(2, 2, 0.7)]; // 3 of 3
        let weak = [link(0, 0, 0.1)]; // 0 of 3, but linked
        let out = [link(0, 9, 1.0), link(7, 0, 1.0)]; // out of range: no link
        let two = [link(0, 0, 1.0), link(2, 1, 1.0)]; // 2 of 3
        fn v<'a>(key: u32, source: &'a [SourceWord], links: &'a [Link]) -> Verse<'a> {
            Verse { key, source, words: &[1, 2, 3, 4], links }
        }
        let verses = [
            v(0, &s4, &full),
            v(1, &s4, &half),
            v(2, &s3, &[]),
            v(3, &s3, &weak),
            v(4, &s2, &half), // two content words: left out
            v(5, &s3, &out),
            v(6, &s3, &two),
            v(7, &s4, &half),
            Verse { key: 8, source: &s3, words: &[], links: &[] }, // no words: left out
        ];
        let r = coverage(&verses, &CoverageOpts::default());
        let order: Vec<(u32, u32, u32, bool)> = r.iter().map(|c| (c.key, c.linked, c.content, c.any_link)).collect();
        assert_eq!(
            order,
            [
                (2, 0, 3, false),
                (5, 0, 3, false),
                (3, 0, 3, true),
                (1, 1, 3, true),
                (7, 1, 3, true),
                (6, 2, 3, true),
                (0, 3, 3, true),
            ]
        );
        assert_eq!(r[3].share(), 1.0 / 3.0);
    }

    #[test]
    fn min_conf_and_min_content_are_the_callers() {
        let c = SourceWord { id: 1, lemma: 1, content: true };
        let src = [c, c];
        let links = [link(0, 0, 0.3), link(1, 1, 0.8)];
        let verses = [Verse { key: 0, source: &src, words: &[1, 2], links: &links }];
        assert!(coverage(&verses, &CoverageOpts::default()).is_empty());
        let r = coverage(&verses, &CoverageOpts { min_conf: 0.2, min_content: 2 });
        assert_eq!((r[0].linked, r[0].content), (2, 2));
    }
}
