//! The resident Sous coordinator: one pass, one Pantry, one snapshot out.
//!
//! ```text
//! let mut sous = Expediter::new(Brigade::default(), 1 << 20);
//! sous.update("books/mrk.usfm", Role::Target, &text)?;
//! sous.publish()?          -> SOUS corpus buffer, raw-book UTF-16
//! sous.last_mapped()       -> 6      // six chapters mapped
//! sous.publish()?          -> the same bytes
//! sous.last_mapped()       -> 0      // nothing re-read, nothing re-mapped
//! ```
//!
//! Same projected chapter, same schema, same observation — so a hit skips the
//! map. A book that retains its text is keyed lazily at
//! [`Expediter::publish`]; one that does not is keyed at
//! [`update`](Expediter::update), while its text is still in hand. Every
//! publication sweeps what no retained generation names. Why the two hashes
//! divide the work this way: `expediter.md`.

#[cfg(feature = "parallel")]
use rayon::prelude::*;
use rustc_hash::{FxHashMap, FxHashSet};
use sous_core::{
    BookIndex, Channel, Chapter, ChapterObs, ChapterPass, CoordinateSpace, CorpusTotals,
    CorpusWireError, Findings, InputError, MovedWords, PackedFinding, PairedBook, Pattern,
    PatternIndex, ProjectSpread, ProjectedBook, PublicationBook, SnapshotId, Verse, WordVerdicts,
    encode_to_corpus_buffer, for_each_chapter,
};
#[cfg(feature = "parallel")]
use sous_core::{ChapterInput, ChapterKey};
use xxhash_rust::xxh3::Xxh3Default;

use mise::books::BookKey;

use crate::onion::{self, lint};
use crate::overlay;

use super::{OnionBook, PublishError, Published, PublishedBook, rebase_span, restate};
use crate::pantry::derived::Store;
use crate::pantry::{
    BookId, Entry, Markers, Pantry, PantryError, RawChecksum, Retain, Role, SourceLanes,
};
use crate::versification::{Declared, Registry, UnknownScheme};

/// The Sous coordinator over one [`ChapterPass`].
///
/// Holds the [`Pantry`] the host mutates it through, the observation cache
/// keyed by content, and one chapter table per retained book text.
pub struct Expediter<P: ChapterPass> {
    pantry: Pantry,
    /// The schemes the handle knows and what each book declares; see
    /// [`declare`](Self::declare).
    versification: Registry,
    pass: P,
    /// What judging may vary without touching a chapter or a book.
    config: P::Config,
    /// Content-addressed across books: two identical chapters are one entry,
    /// and a fold still counts both positions.
    observations: Store<ObservationKey, P::Observation>,
    /// Keyed by the book's raw checksum, so an unchanged book publishes
    /// without touching its text.
    chapter_tables: Store<RawChecksum, Vec<ChapterRow>>,
    /// One book's fold product, in book coordinates and free of a book index,
    /// so a later publication judges it under whatever index it has then.
    aggregates: Store<RawChecksum, P::Aggregate>,
    /// One book's located rows for the last firing set and terminal table
    /// seen, keyed by the same checksum: a replay needs all three, because the
    /// word walk reads the terminal table to PLACE its rows and a table that
    /// moved elsewhere in the corpus decides this book's occurrences
    /// differently while its own text and firing set stand still.
    sites: Store<RawChecksum, (FiringHash, EvidenceHash, Box<[SiteRow]>)>,
    /// One book's firing hash for the pattern table it was walked against:
    /// a table whose rows say the same thing fires the same set, whatever
    /// this publication's counts and numbering are. The book's index rides
    /// beside it while the table holds a `BookRate` row, which fires in the
    /// book it names alone.
    firing: Store<RawChecksum, (TableHash, EvidenceHash, Option<BookIndex>, FiringHash)>,
    /// One HOT book chapter's own rows, in chapter-relative coordinates and
    /// keyed by content: a keystroke walks the chapter it landed in and
    /// replays its neighbours rebased. Held for the hot set alone, and every
    /// publication keeps exactly the keys that set names.
    chapter_sites: Store<ChapterSiteKey, Box<[SiteRow]>>,
    /// One target book's ratios against its declared source, keyed by BOTH
    /// checksums: the pairing is a pure function of the two books' rows, so a
    /// publication re-pairs only the books whose side moved.
    paired: Store<PairKey, PairedBook>,
    /// The pooled statistics beside the keys that produced them. The same keys
    /// are the same sample, so a publication that re-paired nothing skips the
    /// project-scope order statistics too.
    project: Option<(Vec<PairKey>, ProjectSpread)>,
    /// References the last publication would have walked and could not,
    /// because they were registered while the lane was off.
    wordless: u64,
    /// Whether a reference registered now keeps the name lane.
    names_lane: bool,
    /// Target books the last publication left out because their projection is
    /// not an analyzable `sous-core` input, with why.
    skipped: Vec<(BookId, InputError)>,
    /// The last refresh's findings in raw-book bytes, what `published` lends
    /// and `publish` encodes.
    published: Option<Published>,
    /// The corpus counts judging reads, kept across publications: a book whose
    /// checksum moved is subtracted at its old one and added at its new, and
    /// the rest are never touched.
    totals: CorpusTotals,
    /// Which checksum each book contributes to [`Self::totals`] right now.
    tallied: FxHashMap<BookId, RawChecksum>,
    /// The word channels' last verdicts, so a publication that moved one
    /// book's words re-judges those keys and keeps the rest.
    verdicts: WordVerdicts,
    /// Per book, its current checksum ahead of the previous ones still kept —
    /// exactly the tables the sweep spares.
    generations: FxHashMap<BookId, Vec<RawChecksum>>,
    /// Ring depth behind the current checksum.
    kept: usize,
    /// The books whose chapter rows survive [`ChapterPass::release`], most
    /// recently edited first; never longer than `hot_ceiling`.
    hot: Vec<BookId>,
    /// How many books keep them; [`DEFAULT_HOT_BOOKS`] unless a host says.
    hot_ceiling: usize,
    /// Books that fell out of [`Self::hot`] and still owe their rows back;
    /// released at the end of the next publication, never before its folds.
    cooling: Vec<BookId>,
    /// Set when a table or a ring changed, so something may now be
    /// unreachable; a publication that finds it clear skips the sweep.
    dirty: bool,
    /// Chapters mapped since the last publication.
    pending: u64,
    /// How many of those were a re-walk of what `release` shed, in place.
    pending_remaps: u64,
    misses: u64,
    remaps: u64,
    folds: u64,
    located: u64,
    /// Books whose firing set was walked by the last publication.
    walked: u64,
    sited: u64,
    pairings: u64,
    /// Whether a book's missing chapters are mapped on rayon; the two
    /// settings publish the same bytes.
    #[cfg(feature = "parallel")]
    parallel: bool,
}

/// One missing chapter's map input as ranges: `for_each_chapter` lends its
/// `ChapterInput` for the callback only, and a parallel map outlives that.
///
/// Ranges, not copies — the projected text is the book's own, and the verse
/// rows are pooled into one allocation for the whole book.
#[cfg(feature = "parallel")]
struct Queued<O> {
    observation: ObservationKey,
    /// Into the projected book text.
    text: core::ops::Range<usize>,
    /// Into this book's verse pool.
    verses: core::ops::Range<usize>,
    key: ChapterKey,
    /// A shed observation lifted out of the cache, to be re-walked in place
    /// and put back; `None` maps from nothing.
    held: Option<O>,
}

/// What one chapter's cache entry owes this publication.
#[derive(Clone, Copy)]
enum Redo {
    /// No entry at all: every member maps.
    Whole,
    /// An entry a `release` emptied: only the shed members walk again.
    Shed,
}

mod keys;
mod names;
pub use names::NameReport;
mod pairing;
mod residency;
mod siting;

#[cfg(test)]
mod tests;

pub use keys::ObservationKey;

use keys::{ChapterRow, ChapterSiteKey, EvidenceHash, FiringHash, PairKey, PatternRef, TableHash};
use pairing::pair_and_judge;
use residency::{DEFAULT_GENERATIONS, DEFAULT_HOT_BOOKS};
use siting::{SiteRow, projection, replay, site_by_chapter};

/// `Sync` unconditionally, so the `parallel` feature adds no bound the serial
/// build does not already carry: a pass is a stateless rule, not a session.
impl<P: ChapterPass + Sync> Expediter<P> {
    /// `budget_bytes` is the Pantry's ceiling on rebuildable products.
    pub fn new(pass: P, budget_bytes: usize) -> Self {
        Self {
            pantry: Pantry::new(budget_bytes),
            versification: Registry::default(),
            pass,
            config: P::Config::default(),
            observations: Store::default(),
            chapter_tables: Store::default(),
            aggregates: Store::default(),
            sites: Store::default(),
            firing: Store::default(),
            chapter_sites: Store::default(),
            paired: Store::default(),
            project: None,
            wordless: 0,
            names_lane: false,
            skipped: Vec::new(),
            published: None,
            totals: CorpusTotals::default(),
            tallied: FxHashMap::default(),
            verdicts: WordVerdicts::default(),
            generations: FxHashMap::default(),
            kept: DEFAULT_GENERATIONS,
            hot: Vec::new(),
            hot_ceiling: DEFAULT_HOT_BOOKS,
            cooling: Vec::new(),
            dirty: false,
            pending: 0,
            pending_remaps: 0,
            misses: 0,
            remaps: 0,
            folds: 0,
            located: 0,
            walked: 0,
            sited: 0,
            pairings: 0,
            #[cfg(feature = "parallel")]
            parallel: true,
        }
    }

    /// Test-only: the serial map inside a build that would take the parallel
    /// one, so one binary can compare the two publications.
    #[cfg(all(test, feature = "parallel"))]
    fn serial(mut self) -> Self {
        self.parallel = false;
        self
    }

    /// Derive and retain this book's products under the role's own retention:
    /// a target keeps its text, a reference keeps none. A target's chapters
    /// are keyed at the next [`publish`](Self::publish).
    pub fn update(
        &mut self,
        id: impl Into<BookId>,
        role: Role,
        text: &str,
    ) -> Result<BookKey, PublishError> {
        let retain = match role {
            Role::Target => Retain::Text,
            Role::Reference => Retain::ProductsOnly,
        };
        self.update_with(id, role, retain, text)
    }

    /// Derive and retain this book's products, keeping or dropping its text.
    ///
    /// The Pantry refuses a `Target` that keeps no text: placing its findings
    /// rescans that text, so publication would have nothing to read.
    pub fn update_with(
        &mut self,
        id: impl Into<BookId>,
        role: Role,
        retain: Retain,
        text: &str,
    ) -> Result<BookKey, PublishError> {
        self.update_with_markers(id, role, retain, Markers::Global, text)
    }

    /// The same, lexed by `markers`.
    pub fn update_with_markers(
        &mut self,
        id: impl Into<BookId>,
        role: Role,
        retain: Retain,
        markers: Markers,
        text: &str,
    ) -> Result<BookKey, PublishError> {
        let id = id.into();
        // A book that stops being a Target stops being cached as one: its ring
        // and its hot slot go here, and the publication that no longer lists it
        // untallies the aggregate the ring still named — the path `remove`
        // already takes.
        if role != Role::Target && self.pantry.role(&id) == Some(Role::Target) {
            self.forget_target(&id);
        }
        Ok(self
            .pantry
            .update_with_markers(id, role, retain, self.source_lanes(), markers, text)
            .map_err(PublishError::Pantry)?
            .key())
    }

    /// Which lanes a Reference registered RIGHT NOW keeps: the word lane only
    /// while the current config would judge with it.
    ///
    /// A host that turns `source_copy` on after its references are loaded has
    /// to re-send their text; `last_wordless_references` is how a publication
    /// says so out loud instead of publishing nothing.
    fn source_lanes(&self) -> SourceLanes {
        SourceLanes {
            words: self
                .pass
                .length_config(&self.config)
                .is_some_and(|lengths| lengths.source_copy.enabled),
            names: self.names_lane,
        }
    }

    /// Whether a reference registered from now on keeps the name lane
    /// [`names`](Self::names) reads. One registered before keeps what it had
    /// until the host re-sends its text.
    pub fn keep_reference_names(&mut self, on: bool) {
        self.names_lane = on;
    }

    /// Drop a book's products, its text, and its retained generations; the
    /// tables and observations go at the next [`publish`](Self::publish).
    ///
    /// `false` when the id was not registered.
    pub fn remove(&mut self, id: &BookId) -> bool {
        self.forget_target(id);
        let _ = self.versification.declare(id.clone(), None);
        self.pantry.remove(id)
    }

    // ── Versification ──────────────────────────────────────────────────

    /// Adds a project's own scheme (a reviewed `.vrs` import), replacing one
    /// of the same name. Built-in schemes are always there.
    pub fn define_scheme(&mut self, scheme: canon::Scheme) {
        self.versification.define(scheme);
    }

    /// What a book says about its numbering, or `None` to clear it. The id
    /// need not be registered yet: a host declares at registration, and the
    /// declaration outlives a re-registration of the same id.
    pub fn declare(
        &mut self,
        id: impl Into<BookId>,
        declared: Option<Declared>,
    ) -> Result<(), UnknownScheme> {
        self.versification.declare(id.into(), declared)
    }

    /// The schemes and declarations, read-only.
    pub fn versification(&self) -> &Registry {
        &self.versification
    }

    /// The scheme a registered book follows: the one it names, or for
    /// `FollowSource` the one its source names. `None` when it declares
    /// nothing, or follows a source that isn't there or declares nothing.
    pub fn scheme_of(&self, id: &BookId) -> Option<&canon::Scheme> {
        match self.versification.declared(id)? {
            Declared::Scheme(_) => self.versification.named(id),
            Declared::FollowSource => self.versification.named(self.source_of(id)?),
        }
    }

    /// The reference a target pairs with: the one registered under the same
    /// book code, as publication pairs them.
    pub fn source_of(&self, id: &BookId) -> Option<&BookId> {
        let (_, key) = self
            .pantry
            .books(Role::Target)
            .iter()
            .find(|(target, _)| target == id)?;
        self.pantry
            .books(Role::Reference)
            .iter()
            .find(|(_, reference)| reference == key)
            .map(|(reference, _)| reference)
    }

    /// A target's `chapter-ends-early` and `verse-beyond-scheme`, against
    /// the scheme it follows. None when it follows none, and none when a
    /// source pairs with it: presence then owns "missing" and "extra", and
    /// one gap isn't reported twice.
    pub fn versification_findings(&self, id: &BookId) -> Vec<lint::Observation> {
        if self.pantry.role(id) != Some(Role::Target) || self.source_of(id).is_some() {
            return Vec::new();
        }
        let (Some(scheme), Some((toc, _))) = (self.scheme_of(id), self.pantry.census(id)) else {
            return Vec::new();
        };
        crate::versification::lint_against(toc, scheme)
    }

    /// A registered book's whole lint report, the versification findings
    /// included. `None` for an unknown id.
    pub fn book_lint(&mut self, id: &BookId) -> Option<Result<lint::LintReport, PantryError>> {
        let extra = self.versification_findings(id);
        Some(self.pantry.book(id)?.lint_with(extra))
    }

    /// A registered book plated, its diagnostics including the versification
    /// findings. `None` for an unknown id.
    pub fn book_parse(
        &mut self,
        id: &BookId,
        opts: onion::wire::ParseOptions,
    ) -> Option<Result<Vec<u8>, PantryError>> {
        let extra = self.versification_findings(id);
        Some(self.pantry.book(id)?.parse_with(opts, extra))
    }

    /// Drops this id's ring and its claim on a hot slot.
    ///
    /// The tables, observations and rows keyed by its checksums go with the
    /// ring at the next sweep, and its aggregate is still resident when the
    /// same publication untallies it — so a book leaving the Target set owes
    /// nothing back and leaves no slot warm.
    fn forget_target(&mut self, id: &BookId) {
        self.dirty |= self.generations.remove(id).is_some();
        self.hot.retain(|seen| seen != id);
        self.cooling.retain(|seen| seen != id);
    }

    /// The registry, read-only: books are registered through
    /// [`update`](Self::update) so their chapters cannot go unkeyed.
    pub fn pantry(&self) -> &Pantry {
        &self.pantry
    }

    /// One registered book's retained products and the doors over them —
    /// [`Entry::lint`], [`Entry::parse`], [`Entry::mask`]. `None` when the id
    /// is unknown.
    ///
    /// `&mut` because those doors run the chunk cache. An `Entry` neither
    /// registers nor removes, so the registry is still entered only through
    /// [`update`](Self::update).
    pub fn book(&mut self, id: &BookId) -> Option<Entry<'_>> {
        self.pantry.book(id)
    }

    /// The Pantry's whole-book lint over loose text the host holds. One of
    /// the four free-text doors the coordinator forwards: a derivation over
    /// text that is not a registered book takes `&mut` and touches no book,
    /// so the registry stays read-only from outside.
    pub fn lint(&mut self, text: &str, markers: &Markers) -> lint::LintReport {
        self.pantry.lint(text, markers)
    }

    /// The book, plated, off the same chunk cache. See [`lint`](Self::lint).
    pub fn parse(
        &mut self,
        text: &str,
        opts: onion::wire::ParseOptions,
        markers: &Markers,
    ) -> Vec<u8> {
        self.pantry.parse(text, opts, markers)
    }

    /// The same ingredients as engine types. See [`lint`](Self::lint).
    pub fn parsed<'a>(
        &mut self,
        text: &'a str,
        opts: onion::wire::ParseOptions,
        markers: &Markers,
    ) -> onion::wire::Parsed<'a> {
        self.pantry.parsed(text, opts, markers)
    }

    /// One recipe's mask over loose text. See [`lint`](Self::lint).
    pub fn masked(
        &mut self,
        text: &str,
        filter: &onion::mask::Filter,
        markers: &Markers,
    ) -> onion::mask::Mask {
        self.pantry.masked(text, filter, markers)
    }

    /// A literal find over the REGISTERED books' retained projections, as the
    /// host buffer ([`find::wire`](crate::find::wire) states the layout).
    ///
    /// The one door here that reads books rather than loose text, and a
    /// pass-through for the same reason the others are: the search wants the
    /// Pantry's retained masks and touches nothing else. `ids` is both what is
    /// searched and the buffer's `bookIndex` space — take it from
    /// [`Pantry::books`] for canonical order.
    pub fn find(&mut self, find: &crate::find::Find<'_>, ids: &[BookId], limit: u32) -> Vec<u8> {
        crate::find::wire::encode(&mut self.pantry, ids, find, limit)
    }

    /// One registered book's block skeleton. See [`find`](Self::find): another
    /// door that reads the registry's retained products and registers nothing.
    pub fn skeleton(
        &mut self,
        id: &BookId,
        opts: &overlay::OverlayOptions,
    ) -> Result<overlay::Skeleton, overlay::OverlayError> {
        overlay::skeleton_with(&mut self.pantry, id, opts)
    }

    /// The edits that make a target's skeleton a declared source's.
    pub fn overlay(
        &mut self,
        target: &BookId,
        source: &BookId,
        opts: &overlay::OverlayOptions,
    ) -> Result<overlay::Overlay, overlay::OverlayError> {
        overlay::overlay(&mut self.pantry, target, source, opts)
    }

    /// The same, applied.
    pub fn overlay_text(
        &mut self,
        target: &BookId,
        source: &BookId,
        opts: &overlay::OverlayOptions,
    ) -> Result<String, overlay::OverlayError> {
        overlay::overlay_text(&mut self.pantry, target, source, opts)
    }

    /// Where one side's block sits on the other. `want` is the side asked
    /// ABOUT: [`Side::Target`](overlay::Side::Target) answers a source
    /// address in the target's coordinates.
    pub fn node_for(
        &mut self,
        target: &BookId,
        source: &BookId,
        address: &overlay::BlockAddress,
        opts: &overlay::OverlayOptions,
        want: overlay::Side,
    ) -> Result<overlay::Equivalent, overlay::OverlayError> {
        match want {
            overlay::Side::Target => {
                overlay::target_node_for(&mut self.pantry, target, source, address, opts)
            }
            overlay::Side::Source => {
                overlay::source_node_for(&mut self.pantry, target, source, address, opts)
            }
        }
    }

    /// The pass this coordinator maps, folds, and judges with.
    pub fn pass(&self) -> &P {
        &self.pass
    }

    /// The judging config the next [`publish`](Self::publish) uses.
    pub fn config(&self) -> &P::Config {
        &self.config
    }

    /// Replaces the judging config; no chapter is remapped and no book
    /// refolded, because neither reads it.
    pub fn set_config(&mut self, config: P::Config) {
        self.config = config;
    }

    /// Chapters mapped for the last [`publish`](Self::publish).
    ///
    /// A chapter whose retained observation was only partly re-walked counts
    /// here too — a remap is a map of that chapter, honestly.
    /// [`last_remapped`](Self::last_remapped) says how many of these were.
    pub fn last_mapped(&self) -> u64 {
        self.misses
    }

    /// Chapters of [`last_mapped`](Self::last_mapped) that kept an observation
    /// and re-walked only the members [`ChapterPass::release`] had shed.
    pub fn last_remapped(&self) -> u64 {
        self.remaps
    }

    /// Books folded for the last [`publish`](Self::publish); the rest judged
    /// their cached aggregate.
    pub fn last_folded(&self) -> u64 {
        self.folds
    }

    /// Books rescanned for sites by the last [`publish`](Self::publish); the
    /// rest replayed the rows their cache already held.
    pub fn last_located(&self) -> u64 {
        self.located
    }

    /// Chapters of [`last_located`](Self::last_located)'s books whose word
    /// rows were walked; the rest replayed the rows their chapter cache held.
    ///
    /// Zero for a book outside the hot set, which is sited whole or not at
    /// all. A keystroke into a hot book answers one.
    pub fn last_sited_chapters(&self) -> u64 {
        self.sited
    }

    /// Declared sources the last [`publish`](Self::publish) would have walked
    /// for source-copy runs and could not, because they were registered while
    /// `LengthConfig::source_copy` was off and so kept no word lane.
    ///
    /// Nonzero means those books published no code-3 row for a reason that is
    /// not "no run was found": the host re-sends their text to fix it.
    pub fn last_wordless_references(&self) -> u64 {
        self.wordless
    }

    /// Target books the last [`publish`](Self::publish) left out, each with
    /// the reason its text is not analyzable (a chapter repeated by a merge, a
    /// verse before any chapter). The rest of the corpus published without
    /// them: one broken book does not blank the project.
    pub fn last_skipped_books(&self) -> &[(BookId, InputError)] {
        &self.skipped
    }

    /// Target books re-paired against their declared source by the last
    /// [`publish`](Self::publish); the rest judged the ratios their cache
    /// already held.
    pub fn last_paired(&self) -> u64 {
        self.pairings
    }

    /// Books whose firing set the last [`publish`](Self::publish) walked; the
    /// rest replayed the hash they were walked under.
    ///
    /// All of them whenever the pattern table's rows say something new, none
    /// when a keystroke moved only counts, one when a book's own text moved.
    pub fn last_firing_walks(&self) -> u64 {
        self.walked
    }

    /// Corpus word-tally keys the last [`publish`](Self::publish) judged: the
    /// whole tally when it judged everything, the delta's keys when it kept
    /// the previous publication's verdicts and merged.
    ///
    /// A keystroke answers one book's keys; a moved terminal table, a moved
    /// config, or a corpus-wide doubling recusal that crossed the bar answers
    /// the whole tally.
    pub fn last_words_judged(&self) -> usize {
        self.verdicts.last_judged()
    }

    /// Keys this book's chapters under the Pantry's current checksum and maps
    /// the ones the cache is missing; a checksum already keyed only ages.
    ///
    /// `fresh` names the observations this publication has already found whole
    /// and has not shed yet. A pass retained at book grain
    /// ([`ChapterPass::RETAIN_CHAPTERS`]) empties a member's chapter rows once
    /// the fold has read them, so a book whose aggregate is gone may only fold
    /// from those: it re-maps every chapter of its own that is not in the set.
    /// A chapter that kept its [`ObservationKey`] re-maps through
    /// [`ChapterPass::remap`], which walks only the members that were shed —
    /// so a keystroke rewalks the edited book's words and nothing else's
    /// glyphs.
    fn index_book(
        &mut self,
        id: &BookId,
        fresh: &mut FxHashSet<ObservationKey>,
    ) -> Result<(), PublishError> {
        #[cfg(feature = "parallel")]
        let parallel = self.parallel;
        let Self {
            pantry,
            pass,
            observations,
            chapter_tables,
            aggregates,
            generations,
            kept,
            hot,
            hot_ceiling,
            cooling,
            dirty,
            pending,
            pending_remaps,
            ..
        } = self;
        let products = pantry.products(id).expect("the caller named a live book");
        let checksum = products.checksum;
        let ring = generations.entry(id.clone()).or_default();
        if ring.first() != Some(&checksum) {
            ring.retain(|seen| *seen != checksum);
            ring.insert(0, checksum);
            ring.truncate(*kept + 1);
            *dirty = true;
            // The book's text moved, so it goes to the front of the hot set
            // and whatever that pushes off owes its rows back.
            if hot.first() != Some(id) {
                hot.retain(|seen| seen != id);
                hot.insert(0, id.clone());
                while hot.len() > *hot_ceiling {
                    cooling.push(hot.pop().expect("longer than the ceiling"));
                }
                // A book that came back owes nothing back, and a cooling list
                // that keeps naming it grows across publications.
                cooling.retain(|seen| !hot.contains(seen));
            }
        }
        let regrain = !P::RETAIN_CHAPTERS && !aggregates.contains_key(&checksum);
        // A row a hot book kept is as good as one mapped this publication:
        // `release` is what a fold may not read, and it never ran on these.
        if let Some(table) = chapter_tables.get(&checksum)
            && (!regrain
                || table.iter().all(|row| {
                    fresh.contains(&row.observation)
                        || observations
                            .get(&row.observation)
                            .is_some_and(|held| !pass.is_released(held))
                }))
        {
            return Ok(());
        }

        let text = products
            .text
            .ok_or_else(|| PublishError::NoText { id: id.clone() })?;
        // The one place projected text exists, and only for a book whose
        // chapters are not already keyed.
        let book = OnionBook::from_parts(text, products.mask.clone(), products.toc.clone())
            .map_err(|error| PublishError::InvalidBook {
                id: id.clone(),
                error,
            })?;
        let mut table = Vec::new();
        #[cfg(feature = "parallel")]
        let (mut queued, mut pool) = (Vec::<Queued<P::Observation>>::new(), Vec::<Verse>::new());
        for_each_chapter(&book, |start, chapter| {
            let observation = ObservationKey::of::<P>(&chapter);
            table.push(ChapterRow { observation, start });
            // Both settings visit a repeated chapter once and count it once.
            if fresh.contains(&observation) {
                return;
            }
            // A shed observation is not a hit: a re-grained book walks again
            // whatever `release` emptied, and only that.
            let redo = match observations.get(&observation) {
                None => Some(Redo::Whole),
                Some(held) if regrain && pass.is_released(held) => Some(Redo::Shed),
                Some(_) => None,
            };
            fresh.insert(observation);
            let Some(redo) = redo else { return };
            #[cfg(feature = "parallel")]
            if parallel {
                let text = start as usize..start as usize + chapter.text.len();
                debug_assert_eq!(&book.text()[text.clone()], chapter.text);
                let from = pool.len();
                pool.extend_from_slice(chapter.verses);
                queued.push(Queued {
                    observation,
                    text,
                    verses: from..pool.len(),
                    key: chapter.key,
                    held: match redo {
                        Redo::Whole => None,
                        Redo::Shed => observations.remove(&observation),
                    },
                });
                return;
            }
            match redo {
                Redo::Whole => {
                    let mapped = pass.map(chapter);
                    observations.insert(observation, mapped);
                }
                Redo::Shed => {
                    let held = observations
                        .get_mut(&observation)
                        .expect("the entry this arm just read");
                    pass.remap(chapter, held);
                    *pending_remaps += 1;
                }
            }
            *pending += 1;
        });
        // Collected in chapter order and inserted in it: the map is content
        // keyed, so the table it feeds is the same either way.
        #[cfg(feature = "parallel")]
        if parallel {
            let text = book.text();
            *pending_remaps += queued.iter().filter(|row| row.held.is_some()).count() as u64;
            let mapped: Vec<P::Observation> = queued
                .par_iter_mut()
                .map(|chapter| {
                    let input = ChapterInput {
                        text: &text[chapter.text.clone()],
                        verses: &pool[chapter.verses.clone()],
                        key: chapter.key,
                    };
                    match chapter.held.take() {
                        Some(mut held) => {
                            pass.remap(input, &mut held);
                            held
                        }
                        None => pass.map(input),
                    }
                })
                .collect();
            *pending += mapped.len() as u64;
            for (chapter, observation) in queued.iter().zip(mapped) {
                observations.insert(chapter.observation, observation);
            }
        }
        chapter_tables.insert(checksum, table);
        *dirty = true;
        Ok(())
    }

    /// One complete corpus publication over every `Target` book, in canonical
    /// order, in raw-book UTF-16: [`refresh`](Self::refresh), then the wire
    /// encoding of what it holds.
    pub fn publish(&mut self) -> Result<Vec<u8>, PublishError> {
        self.refresh()?;
        let published = self.published.as_ref().expect("refresh just held one");
        let mut lens = Vec::with_capacity(published.books.len());
        let mut tables = Vec::with_capacity(published.books.len());
        for book in &published.books {
            let products = self
                .pantry
                .products(&book.id)
                .expect("refresh listed this id");
            lens.push(products.published_len);
            tables.push(products.utf16);
        }
        let mut row = 0;
        let mut rebased: Vec<Vec<PackedFinding>> = Vec::with_capacity(published.books.len());
        for (book, utf16) in published.books.iter().zip(&tables) {
            let mut rows = Vec::with_capacity(book.findings.len());
            for finding in &book.findings {
                let (from, to) = (utf16.to_utf16(finding.from()), utf16.to_utf16(finding.to()));
                rows.push(
                    PackedFinding::new(from, to, finding.book_idx(), finding.kind(), &lens)
                        .map_err(|error| PublishError::Rebase { row, error })?,
                );
                row += 1;
            }
            rebased.push(rows);
        }
        let sections: Vec<PublicationBook<'_>> = published
            .books
            .iter()
            .zip(&rebased)
            .zip(&lens)
            .map(|((book, findings), &len)| {
                PublicationBook::new(book.key, book.id.as_str(), len, findings)
            })
            .collect();
        encode_to_corpus_buffer(
            published.snapshot,
            CoordinateSpace::Utf16,
            &sections,
            &published.patterns,
            &published.clusters,
            &published.terminals,
            &published.projects,
        )
        .map_err(PublishError::Wire)
    }

    /// What the last [`refresh`](Self::refresh) or [`publish`](Self::publish)
    /// found, borrowed, with spans in raw-book bytes. `None` before the first.
    pub fn published(&self) -> Option<&Published> {
        self.published.as_ref()
    }

    /// One complete corpus publication over every `Target` book, held in
    /// raw-book bytes and lent: what a Rust host reads instead of decoding
    /// [`publish`](Self::publish)'s buffer.
    ///
    /// ```text
    /// sous.update("books/mrk.usfm", Role::Target, &text)?
    /// let published = sous.refresh()?;
    /// published.book_by_id("books/mrk.usfm")?.findings()  -> [PackedFinding { from: 812, to: 813, .. }]
    /// &text[812..813]                                     -> the site, no UTF-16 walk
    /// ```
    ///
    /// Maps only chapters whose [`ObservationKey`] is absent, folds only a
    /// book whose aggregate is missing, judges every Target book, and sweeps.
    pub fn refresh(&mut self) -> Result<&Published, PublishError> {
        let listed: Vec<(BookId, BookKey)> = self.pantry.books(Role::Target).to_vec();
        let references: Vec<(BookId, BookKey)> = self.pantry.books(Role::Reference).to_vec();
        if listed.len() > usize::from(u16::MAX) + 1 {
            return Err(PublishError::Wire(CorpusWireError::BookCountOverflow {
                count: listed.len(),
            }));
        }

        // Cleared per publication: what it names is what a book-grain pass may
        // still fold from.
        let mut fresh: FxHashSet<ObservationKey> = FxHashSet::default();
        let mut books = Vec::with_capacity(listed.len());
        self.skipped.clear();
        for (id, key) in listed {
            match self.index_book(&id, &mut fresh) {
                Ok(()) => books.push((id, key)),
                Err(PublishError::InvalidBook { id, error }) => self.skipped.push((id, error)),
                Err(error) => return Err(error),
            }
        }
        self.misses = core::mem::take(&mut self.pending);
        self.remaps = core::mem::take(&mut self.pending_remaps);

        let mut projected_lens = Vec::with_capacity(books.len());
        let mut published_lens = Vec::with_capacity(books.len());
        for (id, _) in &books {
            let products = self.pantry.products(id).expect("the pantry listed this id");
            projected_lens.push(products.mask.len());
            published_lens.push(products.published_len);
        }

        // Scoped so the borrowed observations are released before the sweep.
        let (mut folds, mut located, mut sited) = (0, 0, 0);
        let (pairings, wordless);
        let mut walked = 0u64;
        let (projected, patterns, clusters, terminals, projects) = {
            let Self {
                pantry,
                versification,
                pass,
                config,
                observations,
                chapter_tables,
                aggregates,
                sites,
                firing: firing_sets,
                chapter_sites,
                paired,
                project,
                totals,
                tallied,
                verdicts,
                generations,
                hot,
                cooling,
                ..
            } = &mut *self;
            let checksums: Vec<RawChecksum> = books
                .iter()
                .map(|(id, _)| {
                    pantry
                        .products(id)
                        .expect("the pantry listed this id")
                        .checksum
                })
                .collect();
            let mut folded: Vec<RawChecksum> = Vec::new();
            for checksum in &checksums {
                if aggregates.contains_key(checksum) {
                    continue;
                }
                let chapters: Vec<ChapterObs<&P::Observation>> = chapter_tables[checksum]
                    .iter()
                    .map(|row| ChapterObs {
                        start: row.start,
                        obs: &observations[&row.observation],
                    })
                    .collect();
                aggregates.insert(*checksum, pass.fold(&chapters));
                folds += 1;
                folded.push(*checksum);
            }
            // Book grain: every fold this publication needed has run, so the
            // rows it read are dropped — except the hot set's, which are the
            // point of keeping one. The aggregate is what survives either way.
            let cooled = core::mem::take(cooling);
            if !P::RETAIN_CHAPTERS {
                let warm: FxHashSet<RawChecksum> = hot
                    .iter()
                    .filter_map(|id| generations.get(id)?.first().copied())
                    .collect();
                let mut shed = |checksum: &RawChecksum| {
                    if warm.contains(checksum) {
                        return;
                    }
                    for row in &chapter_tables[checksum] {
                        if let Some(obs) = observations.get_mut(&row.observation) {
                            pass.release(obs);
                        }
                    }
                };
                for checksum in &folded {
                    shed(checksum);
                }
                // A book that fell out of the hot set gives back every
                // generation's rows, this publication's folds all done.
                for id in &cooled {
                    for checksum in generations.get(id).into_iter().flatten() {
                        if chapter_tables.contains_key(checksum) {
                            shed(checksum);
                        }
                    }
                }
            }

            // The resident corpus totals: only a book whose checksum moved is
            // subtracted at its old one and added at its new.
            let mut stale: Vec<&P::Aggregate> = Vec::new();
            let mut added: Vec<&P::Aggregate> = Vec::new();
            let live: FxHashSet<&BookId> = books.iter().map(|(id, _)| id).collect();
            for (index, (id, _)) in books.iter().enumerate() {
                match tallied.get(id) {
                    Some(seen) if *seen == checksums[index] => {}
                    seen => {
                        if let Some(seen) = seen {
                            stale.push(&aggregates[seen]);
                        }
                        added.push(&aggregates[&checksums[index]]);
                    }
                }
            }
            for (id, seen) in tallied.iter() {
                if !live.contains(id) {
                    stale.push(&aggregates[seen]);
                }
            }
            // The keys those two moves touch, named before either runs: a
            // judge re-decides exactly these and keeps every other verdict.
            let mut moved = MovedWords::default();
            if !stale.is_empty() {
                pass.moved_keys(&stale, &mut moved);
                pass.untally(totals, &stale);
            }
            if !added.is_empty() {
                pass.moved_keys(&added, &mut moved);
                pass.tally(totals, &added);
            }
            tallied.retain(|id, _| live.contains(id));
            for (index, (id, _)) in books.iter().enumerate() {
                match tallied.get_mut(id) {
                    Some(seen) => *seen = checksums[index],
                    None => {
                        tallied.insert(id.clone(), checksums[index]);
                    }
                }
            }

            // One projection per book per publication at most, shared by the
            // two steps that read text: the source-copy walk fills a slot on a
            // pair miss and the site rescan takes it. Empty unless the
            // source-copy lane is on, which is what keeps a cold publication
            // from holding a whole corpus of projected text at once.
            let mut views: Vec<Option<OnionBook>> = (0..books.len()).map(|_| None).collect();
            let mut findings = Findings::new(projected_lens);
            {
                // Judging is corpus-level: every Target book, changed or not.
                let corpus: Vec<&P::Aggregate> = checksums
                    .iter()
                    .map(|checksum| &aggregates[checksum])
                    .collect();
                pass.judge_kept(&corpus, totals, config, &moved, verdicts, &mut findings);

                (pairings, wordless) = pair_and_judge(
                    pass,
                    config,
                    pantry,
                    versification,
                    &books,
                    &references,
                    &checksums,
                    &corpus,
                    paired,
                    project,
                    &mut views,
                    &mut findings,
                )?;
            }

            // Then place what judging decided, per book, from the current text.
            let table: Vec<Pattern> = findings.patterns().to_vec();
            let resolver: FxHashMap<PatternRef, PatternIndex> = table
                .iter()
                .enumerate()
                .map(|(at, pattern)| (PatternRef::of(pattern), PatternIndex::at(at)))
                .collect();
            // A duplicate `(glyph, channel, key)` would collapse two rows to
            // one here and replay every cached row for the first under the
            // second's index, silently.
            debug_assert_eq!(
                resolver.len(),
                table.len(),
                "the judge names each pattern once"
            );
            let evidence = EvidenceHash::of(findings.terminals(), findings.explained());
            let identity = TableHash::of(&table);
            let rated = table
                .iter()
                .any(|pattern| pattern.channel == Channel::BookRate);
            let hot_ids: FxHashSet<&BookId> = hot.iter().collect();
            // Every key this publication's hot books name, hit or miss: what
            // the chapter cache keeps once the loop is done, so a book that
            // left the hot set takes its chapters with it.
            let mut named: FxHashSet<ChapterSiteKey> = FxHashSet::default();
            let mut firing: Vec<PatternIndex> = Vec::new();
            for (index, (id, _)) in books.iter().enumerate() {
                let book = BookIndex::new(index).expect("a corpus indexes every book");
                let checksum = checksums[index];
                let aggregate = &aggregates[&checksum];
                let at = rated.then_some(book);
                let hash = match firing_sets.get(&checksum) {
                    Some((seen, read, held, hash))
                        if *seen == identity && *read == evidence && *held == at =>
                    {
                        *hash
                    }
                    _ => {
                        pass.firing(book, aggregate, &findings, &mut firing);
                        let hash = FiringHash::of(&firing, &table);
                        firing_sets.insert(checksum, (identity, evidence, at, hash));
                        walked += 1;
                        hash
                    }
                };
                let keys: Vec<ChapterSiteKey> = match P::CHAPTER_SITES && hot_ids.contains(id) {
                    true => chapter_tables[&checksum]
                        .iter()
                        .map(|row| ChapterSiteKey {
                            chapter: row.observation,
                            firing: hash,
                            evidence,
                        })
                        .collect(),
                    false => Vec::new(),
                };
                named.extend(keys.iter().copied());
                if let Some((seen, table, rows)) = sites.get(&checksum)
                    && *seen == hash
                    && *table == evidence
                {
                    replay(book, rows, 0, &resolver, &mut findings);
                    // The pair step's projection, if it made one: this book is
                    // done, so nothing is held to the end of the publication.
                    views[index] = None;
                    continue;
                }
                // The pair step's projection where it made one, and one of its
                // own otherwise; taken, so it is released as this book is
                // located rather than held to the end of the publication.
                let view = match views[index].take() {
                    Some(view) => view,
                    None => projection(pantry, id)?,
                };
                let rows: Vec<Chapter> = view.chapters().collect();
                let before = findings.len();
                let verses: Vec<Verse> = view.verses().collect();
                if keys.is_empty() {
                    pass.locate(book, view.text(), &rows, &verses, aggregate, &mut findings);
                } else {
                    sited += site_by_chapter(
                        pass,
                        book,
                        view.text(),
                        &rows,
                        &verses,
                        aggregate,
                        &keys,
                        chapter_sites,
                        &table,
                        &resolver,
                        &mut findings,
                    );
                }
                let cached: Box<[SiteRow]> = findings.rows()[before..]
                    .iter()
                    .map(|row| SiteRow::of(row, &table))
                    .collect();
                sites.insert(checksum, (hash, evidence, cached));
                located += 1;
            }
            chapter_sites.keep_live(|key| named.contains(key));
            findings.finish();
            findings.into_parts()
        };
        self.folds = folds;
        self.walked = walked;
        self.located = located;
        self.sited = sited;
        self.pairings = pairings;
        self.wordless = wordless;
        self.sweep();

        let mut per_book: Vec<Vec<PackedFinding>> = (0..books.len()).map(|_| Vec::new()).collect();
        let source_lens: Vec<u32> = books
            .iter()
            .map(|(id, _)| {
                let products = self.pantry.products(id).expect("the pantry listed this id");
                products.utf16.source_len()
            })
            .collect();
        for (row, finding) in projected.iter().enumerate() {
            let index = usize::from(finding.book_idx().get());
            let products = self
                .pantry
                .products(&books[index].0)
                .expect("judge named an open book");
            let Some(kind) = restate(products.mask, finding.from()..finding.to(), finding.kind())
            else {
                continue;
            };
            let (from, to) = rebase_span(products.mask, |byte| byte, finding.from()..finding.to());
            per_book[index].push(
                PackedFinding::new(from, to, finding.book_idx(), kind, &source_lens)
                    .map_err(|error| PublishError::Rebase { row, error })?,
            );
        }
        let snapshot = snapshot_id(
            &self.pass,
            &self.config,
            &self.pantry,
            &self.versification,
            &books,
            &references,
        );
        let books = books
            .into_iter()
            .zip(per_book)
            .zip(source_lens)
            .map(|(((id, key), findings), len)| PublishedBook {
                id,
                key,
                len,
                findings,
            })
            .collect();
        Ok(self.published.insert(Published {
            snapshot,
            books,
            patterns,
            clusters,
            terminals,
            projects,
        }))
    }
}

/// xxh3-128 over the canonical (`BookKey`, id, `RawChecksum`) table plus the
/// pass schema and its config stamp: what the publication is OF, not what it
/// says.
///
/// The config is in it because a `FindingHandle` is a snapshot plus a row:
/// two publications differing only by a knob name different rows, so they may
/// not share an identity. Each book's versification declaration, and the
/// registry's definitions, are in it for the same reason: a declaration
/// re-pairs a target against its source, so it moves presence rows.
fn snapshot_id<P: ChapterPass>(
    pass: &P,
    config: &P::Config,
    pantry: &Pantry,
    registry: &Registry,
    books: &[(BookId, BookKey)],
    references: &[(BookId, BookKey)],
) -> SnapshotId {
    let mut hasher = Xxh3Default::new();
    // References ride the identity too: swapping the declared source changes
    // what the publication is OF, not only what it says.
    for (role, rows) in [(0u8, books), (1, references)] {
        hasher.update(&[role]);
        for (id, key) in rows {
            hasher.update(&key.as_bytes());
            hasher.update(&(id.as_str().len() as u32).to_le_bytes());
            hasher.update(id.as_str().as_bytes());
            hasher.update(
                &pantry
                    .checksum(id)
                    .expect("the pantry listed this id")
                    .as_bytes(),
            );
            // Nothing for an undeclared book, so a project that declares
            // nothing keeps the identity it always had.
            match registry.declared(id) {
                None => {}
                Some(Declared::FollowSource) => hasher.update(b"\xffversification:follow"),
                Some(Declared::Scheme(name)) => {
                    hasher.update(b"\xffversification:");
                    hasher.update(&(name.len() as u32).to_le_bytes());
                    hasher.update(name.as_bytes());
                }
            }
        }
    }
    if registry.generation() != 0 {
        hasher.update(b"\xffdefined:");
        hasher.update(&registry.generation().to_le_bytes());
    }
    hasher.update(&P::SCHEMA.get().to_le_bytes());
    hasher.update(&pass.config_stamp(config).to_le_bytes());
    SnapshotId::new(hasher.digest128().to_be_bytes())
}
