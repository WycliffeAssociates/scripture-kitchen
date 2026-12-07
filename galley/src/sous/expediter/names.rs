//! Spellings of one name across the targets, answered on request from the
//! pantry and never published.
//!
//! ```text
//! sous.keep_reference_names(true);
//! sous.update("ref/EXO.usfm", Role::Reference, &ulb)?;
//! sous.names(&NameConfig::default())?.groups   -> Aaroni 207 · Aroni 139 confirmed
//! ```

use sous_core::names::{NameConfig, NameGroup, NameSource, TargetNames, name_groups};
use sous_core::{Crosswalk, ProjectedBook, VerseKey};

use sous_core::ChapterPass;

use super::siting::projection;
use super::{Expediter, PublishError};
use crate::pantry::{BookId, Role};

/// What [`Expediter::names`] found, and which sources it could not read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameReport {
    pub groups: Vec<NameGroup>,
    /// References a target pairs with that were registered without the name
    /// lane; re-send their text after [`Expediter::keep_reference_names`].
    pub nameless: Vec<BookId>,
}

impl<P: ChapterPass> Expediter<P> {
    /// Every target's likely names, grouped by spelling and judged against
    /// the reference of the same book where one kept the name lane.
    pub fn names(&self, config: &NameConfig) -> Result<NameReport, PublishError> {
        let pantry = &self.pantry;
        let targets = pantry.books(Role::Target).to_vec();
        let views = targets
            .iter()
            .map(|(id, _)| projection(pantry, id))
            .collect::<Result<Vec<_>, _>>()?;
        let names = TargetNames::of(&views, config);
        let references = pantry.books(Role::Reference);
        let mut nameless = Vec::new();
        let mut found = Vec::new();
        for (target, view) in targets.iter().zip(&views) {
            let key = ProjectedBook::key(view);
            let Some((source, _)) = references.iter().find(|(_, book)| *book == key) else {
                continue;
            };
            match (
                pantry.reference_names(source),
                pantry.reference_lengths(source),
            ) {
                (Some(lane), Some(verses)) => found.push((
                    key,
                    verses
                        .iter()
                        .map(|verse| verse.key())
                        .collect::<Vec<VerseKey>>(),
                    lane,
                    self.versification.crosswalk(&target.0, source, key),
                )),
                _ if !nameless.contains(source) => nameless.push(source.clone()),
                _ => {}
            }
        }
        let sources: Vec<NameSource<'_>> = found
            .iter()
            .map(|(book, verses, names, walk)| NameSource {
                book: *book,
                verses,
                names,
                crosswalk: walk.as_ref().map(|(walk, _)| walk as &dyn Crosswalk),
            })
            .collect();
        Ok(NameReport {
            groups: name_groups(&names, &sources, config),
            nameless,
        })
    }
}
