//! The Addons window (beyond IDM; this build only): the addons added by link or from a file, what
//! is in their catalogues, and subtitles for a video that is here ([`crate::addons`]).
//!
//! The window fetches nothing itself: it leaves what it wants in [`AddonsWindow::asks`], the app
//! fetches it ([`crate::addonnet`]) and hands it back ([`AddonsWindow::came`]). What several
//! addons have is asked of all of them at once, and listed as each answers: their order in the
//! list says whose comes first, and one that fails is only named in the note.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Ui};

use crate::addonnet;
use crate::addons::{self, Addon, Catalog, Entry, Link, Subtitle, Video};
use crate::addonstreams::{self, Source, Stream, StreamSort};
use crate::dialogs::{Outcome, sizable_window};
use crate::winui::{self, ButtonKind, r};

/// What the window asks of the app beside what it wants fetched.
pub enum Act {
    /// Download video from this page, or Add torrent on this magnet link (a free film's).
    Download(String, Vec<Subtitle>),
    /// This page in the browser, or the film of this magnet link: downloaded, and opened once
    /// enough of it is there.
    Play(String, Vec<Subtitle>),
    /// A stream on the web.
    Stream(Box<Chosen>),
}

/// A stream chosen, with what it is of and the subtitles to go with it.
pub struct Chosen {
    pub stream: Stream,
    pub title: String,
    pub subtitles: Vec<Subtitle>,
    /// Played, not downloaded.
    pub play: bool,
    /// The other streams listed, played when its own can't be.
    pub others: Vec<Stream>,
}

/// What an answer is for. The first number is the view's it was asked by: an answer that comes
/// after the user moved on is dropped. The second is the addon's place in the list.
#[derive(Clone, Debug, PartialEq)]
pub enum Want {
    /// An addon's page on a list of addons.
    Page,
    /// The manifest of the addon at this address.
    Manifest(String),
    /// The same of an addon that is in the list: it may have changed since.
    Refresh(String),
    /// A catalogue's entries, after those listed; of which genre, if of one.
    Entries(u64, usize, String),
    /// All there is to say of an entry ([`Info`]).
    Info(u64, usize),
    /// What a search left out of the entry of this number: its genres, rating and actors.
    About(String),
    /// What is in an entry; whether from the addon whose catalogue listed it.
    Meta(u64, usize, bool),
    Streams(u64, usize),
    /// The titles a video may be.
    Titles(u64),
    Subtitles(u64, usize),
    /// A subtitle itself, to save.
    File(u64, Subtitle),
    /// A subtitle itself, to look at.
    Look(u64, Subtitle),
    /// Where a photo of the actor of this name is, or the poster of the title of this number: at
    /// IMDb, or (an actor's) by a search of Wikipedia, which refuses many requests at once.
    Photo(String, bool),
    /// The same of who an addon for adults names, at ThePornDB, asked first with the user's key.
    Performer(String),
    /// Whether ThePornDB takes the key just given.
    Key,
    /// Everyone who is in the title of this number.
    Cast(String),
    /// Which anime MyAnimeList knows the open entry as, its page, and its voices there.
    MalFind(u64),
    Mal(u64),
    MalCast(u64),
    /// A picture, by its address.
    Picture,
    /// More of the Board's row of this key ([`Row::key`]).
    Row(String),
}

pub struct Ask {
    pub want: Want,
    url: String,
    /// The answer keeps this long ([`addonnet::get`]).
    pub keep: Option<Duration>,
    /// The video here that subtitles are asked for.
    file: Option<PathBuf>,
}

impl Ask {
    /// The address asked: for a video's subtitles with what its file is known by, which is read
    /// from the disk (never on the window's thread).
    pub fn address(&self) -> String {
        let Some(file) = &self.file else {
            return self.url.clone();
        };
        let known = addons::video_hash(file).unwrap_or_else(|e| {
            tracing::warn!("addons: the video can't be read for its hash: {e}");
            None
        });
        let (hash, size) = known.unzip();
        let name = file.file_name().unwrap_or_default().to_string_lossy();
        let extra = addons::subtitle_extra(&name, size, &hash.unwrap_or_default());
        let base = self.url.strip_suffix(".json").unwrap_or(&self.url);
        format!("{base}/{extra}.json")
    }
}

/// The least size of the window, and the one it opens with.
const W: f32 = 820.0;
const H: f32 = 500.0;
const START: [f32; 2] = [1160.0, 760.0];
const ROW_H: f32 = 20.0;
/// An entry's card: its poster (2:3), its name on two lines, and what is between two of them.
const CARD_W: f32 = 124.0;
const POSTER_H: f32 = CARD_W * 1.5;
const CARD_H: f32 = POSTER_H + 56.0;
const GAP: f32 = 14.0;
/// Room for the scroll bar beside them.
const BAR: f32 = crate::scrollbar::THICK;
/// A row of the Board, and what of it is above its cards.
const HEAD_H: f32 = 34.0;
const BOARD_ROW_H: f32 = HEAD_H + CARD_H + 12.0;
/// A row's line where the Board is arranged.
const LINE_H: f32 = 30.0;
/// Where the Board, or what a search found, starts: under the search box and the types.
const UNDER_BAR: f32 = 80.0;
/// Typing rests this long (seconds) before what is typed is searched for by itself, and it is
/// this many letters then.
const REST: f64 = 0.6;
/// The wait before a picture that couldn't be had is asked for again, longer each time.
const AGAIN: Duration = Duration::from_secs(15);
const LETTERS: usize = 3;
/// A click so soon (seconds) after one on a card is its double click's.
const DOUBLE: f64 = 0.5;
/// The titles of a search whose genres and rating are asked for, at most.
const ABOUT: usize = 40;
/// Of several genres chosen, so many are asked of an addon: what it gives must be of them all,
/// and the rest only leave some of it out.
const ASKED_GENRES: usize = 3;
/// The genres of the titles' catalogue ([`addons::TITLES`]), and those of series alone.
const GENRES: [&str; 19] = [
    "Action",
    "Adventure",
    "Animation",
    "Biography",
    "Comedy",
    "Crime",
    "Documentary",
    "Drama",
    "Family",
    "Fantasy",
    "History",
    "Horror",
    "Mystery",
    "Romance",
    "Sci-Fi",
    "Sport",
    "Thriller",
    "War",
    "Western",
];
const SERIES_GENRES: [&str; 3] = ["Game-Show", "Reality-TV", "Talk-Show"];
/// What is beside a list with a picture; without one it takes the window's width.
const BESIDE: f32 = 260.0;
/// Lines of a subtitle shown before it is saved.
const LOOK: usize = 30;
/// With no more actors than this, the addons gave the first few: the others are looked for.
const FEW_ACTORS: usize = 4;
/// Pictures kept (a long look through a catalogue doesn't fill the memory).
const PICTURES: usize = 200;

/// The places of those asked beside the addons, after all of them: [`addons::TITLES`],
/// [`addons::ANIME`] and [`addons::MAL`].
const TITLES: usize = usize::MAX;
const ANIME: usize = usize::MAX - 1;
const MAL: usize = usize::MAX - 2;

/// The address and name of the one at place `n`.
fn source(all: &[Addon], n: usize) -> Option<(&str, &str)> {
    match n {
        TITLES => Some((addons::TITLES, "Cinemeta")),
        ANIME => Some((addons::ANIME, "Anime Kitsu")),
        n => all.get(n).map(|a| (a.url.as_str(), a.name.as_str())),
    }
}

/// The titles' own catalogue as an addon, for those who have none that lists titles.
fn titles_addon() -> Addon {
    let of = |(kind, more): (&str, &[&str])| {
        let mut genres = [&GENRES[..], more].concat();
        genres.sort_unstable();
        Catalog {
            kind: kind.to_owned(),
            id: "top".to_owned(),
            // i18n: Addons: the name of a list of titles: those most watched now
            name: t("Popular").to_owned(),
            search: true,
            genres: genres.into_iter().map(str::to_owned).collect(),
            pages: true,
            ..Catalog::default()
        }
    };
    Addon {
        url: addons::TITLES.to_owned(),
        name: "Cinemeta".to_owned(),
        catalogs: [("movie", &[][..]), ("series", &SERIES_GENRES[..])]
            .into_iter()
            .map(of)
            .collect(),
        ..Addon::default()
    }
}

enum Picture {
    Asked,
    Came(egui::ColorImage),
    /// And the pass it was drawn in last.
    Shown(egui::TextureHandle, u64),
    /// It couldn't be had: when it is asked for again, and how many times it was.
    None(Instant, u32),
}

/// A list's place: its first row shown and the chosen one.
#[derive(Default)]
struct Place {
    first: usize,
    /// The same of a list of cards, in points.
    scroll: f32,
    chosen: Option<usize>,
}

/// An entry that is open: what is in it.
#[derive(Default)]
struct Opened {
    entry: Option<Entry>,
    about: String,
    videos: Vec<Video>,
    /// Whose answer is shown: the least is the best.
    rank: Option<usize>,
    place: Place,
}

/// All there is to say of an entry: what the list has of it, and what an addon adds.
struct Info {
    entry: Entry,
    meta: Option<addons::Meta>,
    /// The actors' list.
    place: Place,
}

impl Info {
    /// What it is about; an anime isn't said to be for children.
    fn tags(&self) -> Vec<String> {
        let mut all = addons::tags(&self.entry.genres);
        if addons::is_anime(&self.entry) {
            all.retain(|g| !g.eq_ignore_ascii_case(addons::KIDS));
        }
        all
    }

    /// What the list had stays; what it left out is filled in.
    fn add(&mut self, more: &Entry, got: addons::Meta) {
        let e = &mut self.entry;
        // One opened by its number alone.
        if e.name == e.id && !more.name.is_empty() {
            e.name.clone_from(&more.name);
        }
        for (to, from) in [
            (&mut e.year, &more.year),
            (&mut e.rating, &got.rating),
            (&mut e.about, &more.about),
        ] {
            if to.is_empty() {
                to.clone_from(from);
            }
        }
        if e.genres.is_empty() {
            e.genres.clone_from(&got.genres);
        }
        e.picture = e.picture.take().or_else(|| more.picture.clone());
        // One that names the actors is best; the others may name more.
        match &mut self.meta {
            Some(m) if !m.cast.is_empty() || got.cast.is_empty() => {
                addons::add_cast(&mut m.cast, got.cast);
                if m.runtime.is_empty() {
                    m.runtime = got.runtime;
                }
            }
            m => *m = Some(got),
        }
    }
}

/// A video's streams, and the subtitles that may go with one.
#[derive(Default)]
struct Streams {
    title: String,
    kind: String,
    id: String,
    picture: Option<String>,
    /// Each addon's, by its place.
    got: BTreeMap<usize, Vec<Stream>>,
    list: Vec<Stream>,
    left_out: usize,
    sort: StreamSort,
    /// Torrents said to have 0 peers are listed too.
    without_peers: bool,
    /// How many of those are left out of the list.
    hidden: usize,
    place: Place,
    /// The stream chosen, while it is hidden.
    lost: Option<Source>,
    /// The stream `subs` are ranked for.
    of: Option<Source>,
    found: Vec<(Subtitle, String)>,
    subs: Vec<(Subtitle, String)>,
    /// What subtitles were asked with ([`addons::subtitle_extra`]).
    asked: HashSet<String>,
    /// Those that go with the stream, in the order they were added.
    chosen: Vec<Subtitle>,
    /// The one the drop-downs show, to look at and add; the first when it isn't there.
    shown: Option<Subtitle>,
    look: Option<(Subtitle, String)>,
}

impl Streams {
    fn stream(&self) -> Option<&Stream> {
        self.list.get(self.place.chosen?)
    }

    /// The other streams on the web, as they are listed.
    fn others(&self) -> Vec<Stream> {
        let web = |s: &&Stream| matches!(s.source, Source::Web(..));
        let all = self.list.iter().enumerate();
        let all = all.filter(|(n, _)| Some(*n) != self.place.chosen);
        all.map(|(_, s)| s).filter(web).take(4).cloned().collect()
    }

    /// The list again: an addon answered, or it is sorted or filtered otherwise. The row chosen
    /// stays the same one, and is chosen again when it comes back.
    fn rank(&mut self) {
        let was = self.stream().map(|s| s.source.clone());
        let was = was.or_else(|| self.lost.take());
        self.list = addonstreams::ranked(self.got.values().flatten());
        let all = self.list.len();
        if !self.without_peers {
            self.list.retain(|s| !s.no_peers());
        }
        self.hidden = all - self.list.len();
        self.sort.sort(&mut self.list);
        let at = |w: &Source| self.list.iter().position(|s| s.source == *w);
        self.place.chosen = was.as_ref().and_then(at);
        self.lost = was.filter(|_| self.place.chosen.is_none());
    }

    /// The subtitles for the stream chosen: its own and the addons', those named like it first.
    fn rank_subtitles(&mut self) {
        let stream = self.stream().cloned();
        let own = stream.iter().flat_map(|s| {
            let from = s.from.clone();
            s.subtitles.iter().map(move |x| (x.clone(), from.clone()))
        });
        let mut all: Vec<_> = own.chain(self.found.iter().cloned()).collect();
        let file = stream.as_ref().map_or("", |s| s.file.as_str());
        addons::ranked_subtitles(&mut all, file);
        self.of = stream.map(|s| s.source);
        self.subs = all;
        let there = |c: &Subtitle| self.subs.iter().any(|(s, _)| s == c);
        self.chosen.retain(there);
        self.shown = self.shown.take().filter(there);
    }

    fn shown(&self) -> Option<&Subtitle> {
        let first = self.subs.first().map(|(s, _)| s);
        self.shown.as_ref().or(first)
    }

    /// Adds `s` to those that go with the stream, or takes it out.
    fn toggle(&mut self, s: &Subtitle) {
        let had = self.chosen.len();
        self.chosen.retain(|c| c != s);
        if self.chosen.len() == had {
            self.chosen.push(s.clone());
        }
    }

    /// "2 subtitles: English, Arabic".
    fn chosen_said(&self) -> String {
        if self.chosen.is_empty() {
            // i18n: Addons: beside a stream: no subtitle goes with it
            return t("No subtitles").to_owned();
        }
        let mut langs: Vec<String> = Vec::new();
        for l in self.chosen.iter().map(|c| language_name(&c.lang)) {
            if !langs.contains(&l) {
                langs.push(l);
            }
        }
        let said = crate::i18n::tn(
            self.chosen.len() as u64,
            // i18n: Addons: beside a stream: how many subtitles go with it, and their languages ("2 subtitles: English, Arabic")
            "{n} subtitle: {languages}",
            "{n} subtitles: {languages}",
        );
        crate::i18n::fmt(&said, &[("languages", &langs.join(", "))])
    }
}

/// An addon's catalogues (every addon's, when it has no address), and one entry when it is open.
#[derive(Default)]
struct Browse {
    addon: Addon,
    catalog: usize,
    /// Those chosen, as the catalogue has them; none: every genre.
    genres: BTreeSet<String>,
    search: String,
    /// The words the entries listed were searched with.
    asked: String,
    /// The entries whose genres and rating were asked for ([`Want::About`]).
    looked_up: HashSet<String>,
    /// Each addon's, by its place and the genre asked for.
    got: BTreeMap<(usize, String), Vec<Entry>>,
    entries: Vec<Entry>,
    place: Place,
    /// The last page gave nothing more.
    end: bool,
    info: Option<Info>,
    /// MyAnimeList was asked about the entry that is open.
    mal_asked: bool,
    /// Whose films and series are listed, from the information of a title in `behind`.
    actor: String,
    sort: FilmSort,
    behind: Option<Box<Browse>>,
    /// Of one entry, opened from the Board: once nothing of it is open, `behind` is shown.
    direct: bool,
    /// Without what addons for adults have: what has a tag of a title that isn't theirs.
    plain: bool,
    /// How many entries there were when the list's end asked for more by itself.
    grew: usize,
    open: Option<Opened>,
    streams: Option<Streams>,
}

/// The order of an actor's films and series.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum FilmSort {
    #[default]
    Default,
    Rating,
    Newest,
    Oldest,
    Genres,
}

impl FilmSort {
    const ALL: [FilmSort; 5] = [
        FilmSort::Default,
        FilmSort::Rating,
        FilmSort::Newest,
        FilmSort::Oldest,
        FilmSort::Genres,
    ];

    /// Those that don't say it come last; the same ones stay as they were.
    fn sort(self, all: &mut [Entry]) {
        // "IMDb 7.8"
        let rating = |e: &Entry| e.rating.rsplit(' ').next()?.parse::<f32>().ok();
        match self {
            FilmSort::Default => {}
            FilmSort::Rating => all.sort_by(|a, b| {
                let of = |e| rating(e).unwrap_or(-1.0);
                of(b).total_cmp(&of(a))
            }),
            FilmSort::Newest => all.sort_by_key(|e| std::cmp::Reverse(first_year(&e.year))),
            FilmSort::Oldest => all.sort_by_key(|e| first_year(&e.year).unwrap_or(u32::MAX)),
            FilmSort::Genres => all.sort_by_cached_key(|e| {
                let genres = e.genres.join(", ").to_lowercase();
                (genres.is_empty(), genres, e.name.to_lowercase())
            }),
        }
    }
}

/// 1995 of "1995-1999".
fn first_year(s: &str) -> Option<u32> {
    let digits = s.split(|c: char| !c.is_ascii_digit());
    digits.filter(|d| d.len() == 4).find_map(|d| d.parse().ok())
}

impl Browse {
    /// The Board is shown: every addon's, and nothing is searched for or chosen.
    fn on_board(&self) -> bool {
        self.of_all() && self.asked.is_empty() && self.genres.is_empty() && self.entries.is_empty()
    }

    /// Of every addon, not one's catalogue or an actor's films.
    fn of_all(&self) -> bool {
        self.addon.url.is_empty() && self.actor.is_empty() && !self.direct
    }

    /// The entries again, each once in the addons' order: an addon answered, or other genres are
    /// chosen, all of which an entry must be of. An addon asked for one says its answers are of
    /// it, and one that says no genres of its entries is believed; a search's say their own. The
    /// entry chosen stays the same.
    fn list(&mut self) {
        let was = self.place.chosen.and_then(|i| self.entries.get(i));
        let was = was.map(|e| e.id.clone());
        let searched = !self.asked.is_empty();
        let mut given = HashSet::new();
        for ((_, genre), all) in &self.got {
            given.extend(all.iter().map(|e| (e.id.as_str(), genre.as_str())));
        }
        let fits = |e: &&Entry| {
            let is = |g: &String| {
                e.is_of(g) || (!searched && given.contains(&(e.id.as_str(), g.as_str())))
            };
            (!searched && e.genres.is_empty()) || self.genres.iter().all(is)
        };
        let mut seen = HashSet::new();
        let mut named = HashSet::new();
        let mut all: Vec<Entry> = Vec::new();
        for ((n, _), some) in &self.got {
            // MyAnimeList was asked for just what is chosen. An addon's of the same name is it.
            let mal = *n == MAL;
            for e in some.iter().filter(|e| mal || fits(e)) {
                let new = named.insert(e.name.to_lowercase());
                if (new || !mal) && seen.insert(&e.id) {
                    all.push(e.clone());
                }
            }
        }
        if !self.actor.is_empty() {
            // A search for a name finds what is about them too: what says they are in it leads.
            // An addon says the first few actors, so the others stay.
            let is = |c: &String| c.eq_ignore_ascii_case(&self.actor);
            all.sort_by_key(|e| !e.cast.iter().any(is));
            self.sort.sort(&mut all);
        }
        self.entries = all;
        self.place.chosen = was.and_then(|w| self.entries.iter().position(|e| e.id == w));
    }

    /// The entry of that number has a picture after all.
    fn pictured(&mut self, id: &str, at: &Option<String>) {
        let all = self.got.values_mut().flatten().chain(&mut self.entries);
        for e in all.filter(|e| e.id == id && e.picture.is_none()) {
            e.picture.clone_from(at);
        }
    }

    /// Everyone who is in the title of that number, after those its addons named, also where Back
    /// goes to. Whether they are the first named in the information shown.
    fn cast_came(&mut self, id: &str, all: Vec<addons::CastMember>) -> bool {
        if let Some(i) = self.info.as_mut().filter(|i| i.entry.id == id) {
            let cast = &mut i.meta.get_or_insert_default().cast;
            let first = cast.is_empty() && !all.is_empty();
            addons::add_cast(cast, all);
            return first;
        }
        if let Some(b) = &mut self.behind {
            b.cast_came(id, all);
        }
        false
    }

    /// The genre of that row of the drop-down is chosen, or no longer; row 0 is every genre.
    /// Whether they are to be asked for.
    fn press_genre(&mut self, row: usize) -> bool {
        let c = self.addon.catalogs.get(self.catalog);
        match row.checked_sub(1).and_then(|n| c?.genres.get(n)) {
            Some(g) => {
                if !self.genres.remove(g) {
                    self.genres.insert(g.clone());
                }
            }
            None => self.genres.clear(),
        }
        self.genres_changed()
    }

    /// Whether the genres now chosen are to be asked for: a search's results are here already,
    /// but MyAnimeList's don't say theirs.
    fn genres_changed(&mut self) -> bool {
        let c = self.addon.catalogs.get(self.catalog);
        let anime =
            c.is_some_and(|c| c.kind == "anime" || (c.kind.is_empty() && self.actor.is_empty()));
        let here = !anime && !self.asked.is_empty() && self.asked == self.search.trim();
        if here {
            self.place.scroll = 0.0;
            self.list();
        }
        !here
    }
}

/// The catalogue of the row of what was played last.
const WATCHED: &str = "watched";

/// A row of the Board: a catalogue of an addon, a list of MyAnimeList (no address), or what was
/// played last.
#[derive(Clone, Default)]
struct Row {
    url: String,
    /// The addon's name.
    by: String,
    catalog: Catalog,
    /// Of this genre alone, as the user added it; empty for all of it.
    genre: String,
    /// Tells it from one of the same name before it.
    twin: String,
    title: String,
    /// Of an addon for adults.
    adult: bool,
    entries: Vec<Entry>,
    asked: bool,
    failed: bool,
    end: bool,
    /// The user doesn't want it on the Board.
    hidden: bool,
    scroll: Glide,
}

impl Row {
    fn new(url: &str, by: &str, catalog: &Catalog) -> Row {
        Row {
            url: url.to_owned(),
            by: by.to_owned(),
            title: catalog_title(catalog),
            catalog: catalog.clone(),
            ..Row::default()
        }
    }

    fn is_watched(&self) -> bool {
        self.catalog.id == WATCHED && self.catalog.kind.is_empty()
    }

    fn key(&self) -> String {
        let (c, genre) = (&self.catalog, &self.genre);
        format!("{}|{}|{}|{genre}", self.url, c.kind, c.id)
    }

    /// What its place on the Board is kept by: not the addon's address, which may hold what a
    /// private one was configured with.
    fn name(&self) -> String {
        let mut name = format!("{}|{}|{}", self.by, self.catalog.kind, self.catalog.id);
        for more in [&self.twin, &self.genre] {
            if !more.is_empty() {
                name = format!("{name}|{more}");
            }
        }
        name
    }

    /// Can be added to the Board: a genre is chosen of a whole list.
    fn offered(&self) -> bool {
        self.genre.is_empty() && (self.hidden || !self.is_watched())
    }

    /// Its title and whose it is.
    fn said(&self) -> String {
        if self.is_watched() {
            return self.title.clone();
        }
        format!("{} ({})", self.title, self.by)
    }

    /// On the Board filtered to `kind` ("" for all): neither hidden nor empty.
    fn on(&self, kind: &str) -> bool {
        self.of(kind) && !self.hidden && !(self.entries.is_empty() && self.end)
    }

    fn of(&self, kind: &str) -> bool {
        let played = || self.is_watched() && self.entries.iter().any(|e| e.kind == kind);
        let adult = kind == addons::ADULT && self.adult;
        kind.is_empty() || self.catalog.kind == kind || adult || played()
    }

    /// Its next entries are asked for, unless they are already or there are none.
    fn ask(&mut self, asks: &mut Vec<Ask>) {
        let more = self.entries.is_empty() || self.catalog.pages;
        if self.asked || self.failed || self.end || !more {
            return;
        }
        let skip = self.entries.len();
        let url = if self.url.is_empty() {
            let mut of = vec![self.catalog.name.as_str(), &self.genre];
            of.retain(|g| !g.is_empty());
            addons::mal_url(&of, "", skip)
        } else {
            let url = addons::catalog_url(&self.url, &self.catalog, "", &self.genre, skip);
            Some(url)
        };
        let Some(url) = url else {
            self.end = true;
            return;
        };
        self.asked = true;
        asks.push(Ask {
            want: Want::Row(self.key()),
            url,
            keep: Some(addonnet::CATALOG),
            file: None,
        });
    }

    fn came(&mut self, res: Result<Vec<u8>, String>) {
        self.asked = false;
        let read = res.and_then(|b| {
            let said = String::from_utf8_lossy(&b);
            if self.url.is_empty() {
                Ok(addons::mal_entries(&said))
            } else {
                addons::entries(&said)
            }
        });
        match read {
            Ok(new) => {
                let had = self.entries.len();
                for e in new {
                    if self.entries.iter().all(|o| o.id != e.id) {
                        self.entries.push(e);
                    }
                }
                self.end = self.entries.len() == had;
            }
            Err(e) => {
                tracing::debug!("addons: a row of the Board isn't here: {e}");
                self.failed = true;
            }
        }
    }
}

/// How far something is scrolled, in points, and where it is on its way to.
#[derive(Clone, Default)]
struct Glide {
    at: f32,
    to: f32,
}

impl Glide {
    /// Under the hand: at once.
    fn by(&mut self, d: f32) {
        self.at += d;
        self.to = self.at;
    }

    /// This frame's place, from 0 to `most`.
    fn step(&mut self, ctx: &egui::Context, most: f32) -> f32 {
        let most = most.max(0.0);
        self.to = self.to.clamp(0.0, most);
        self.at = self.at.clamp(0.0, most);
        let left = self.to - self.at;
        if left.abs() < 1.0 {
            self.at = self.to;
        } else {
            let dt = ctx.input(|i| i.stable_dt).min(0.05);
            self.at += left * (1.0 - (-14.0 * dt).exp());
            ctx.request_repaint();
        }
        self.at.round()
    }
}

/// The rows of what every addon has, where the browsing starts.
#[derive(Default)]
struct Board {
    rows: Vec<Row>,
    scroll: Glide,
    /// The entry whose menu is open, its addon's address, and whether it is of what was played
    /// last.
    chosen: Option<(Entry, String, bool)>,
    /// The open menu of a row, by its name, and where it is.
    menu: Option<(String, Pos2)>,
    /// The rows are being arranged.
    edit: Option<Edit>,
}

/// The page that arranges the Board's rows.
#[derive(Default)]
struct Edit {
    /// The list chosen to add, among those there are, and its genre.
    from: usize,
    genre: usize,
    scroll: Glide,
    /// The row under the hand, by its name.
    drag: Option<String>,
}

/// What was done to a row's heading.
enum Head {
    All,
    Menu(Pos2),
}

/// What was chosen in a row's menu.
#[derive(Clone, Copy)]
enum Arrange {
    Top,
    Up,
    Down,
    Remove,
}

/// What was chosen in a card's menu.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Picked {
    Info,
    Videos,
    /// It is no longer in the row of what was played last.
    Forget,
}

/// What was done to a card.
#[derive(Clone, Copy, PartialEq)]
enum Press {
    /// A right button's press: the menu comes with its release.
    Choose,
    Open,
    Play,
    Info,
    Menu(Pos2),
}

/// Subtitles for one video.
#[derive(Default)]
struct Finding {
    video: PathBuf,
    title: String,
    series: bool,
    season: String,
    episode: String,
    titles: Vec<Entry>,
    found: Vec<(Subtitle, String)>,
    /// The title chosen: the list is of its subtitles.
    of: Option<Entry>,
    /// 0: every language.
    lang: usize,
    place: Place,
    look: Option<(Subtitle, String)>,
}

enum View {
    List,
    Browse(Box<Browse>),
    Finding(Box<Finding>),
}

pub struct AddonsWindow {
    pub asks: Vec<Ask>,
    addons: Vec<Addon>,
    link: String,
    link_last: String,
    private_link: bool,
    /// Read and shown, not added until the user says so.
    offered: Vec<Addon>,
    place: Place,
    view: View,
    /// The view's number ([`Want`]).
    turn: u64,
    waiting: usize,
    /// Several addons are asked: what came of it is said once all have answered.
    listing: bool,
    /// Those that failed meanwhile, and why.
    failed: Vec<String>,
    note: String,
    pictures: HashMap<String, Picture>,
    /// The photos of actors no addon gave one of, by name, and the posters of titles that have none
    /// that can be had, by number: each is looked for once.
    photos: HashMap<String, Option<String>>,
    /// Who the addons for adults named: only they are looked for at ThePornDB.
    performers: HashSet<String>,
    /// The user's key of ThePornDB, and what is typed in its box.
    key: String,
    key_typed: String,
    /// When one of those looked for had no answer.
    unanswered: Option<Instant>,
    /// Where the menu of the chosen entry is open.
    menu: Option<Pos2>,
    /// The size of the window's inside.
    size: [f32; 2],
    board: Board,
    watched: Vec<addons::Watched>,
    laid: addons::Rows,
    /// When the search was typed in last, until it is searched for.
    typed: Option<f64>,
    /// When a card was clicked: the click after it, on what opened, is still the card's.
    card_at: f64,
    /// What the films being played wait for, by their torrents' hashes (the app says).
    pub films: Vec<(String, String)>,
    /// A button of the streams' view pressed by name ([`Self::told`]).
    pressed: String,
}

fn t(s: &'static str) -> &'static str {
    crate::i18n::t(s)
}

/// The genres of these catalogues, each once, sorted. A year is none (a catalogue of new films
/// gives them so).
fn genres_in<'a>(all: impl Iterator<Item = &'a Catalog>) -> Vec<String> {
    let mut all: Vec<String> = all.flat_map(|c| c.genres.iter().cloned()).collect();
    all.retain(|g| !g.trim().is_empty() && !g.bytes().all(|b| b.is_ascii_digit()));
    all.sort_by_key(|g| g.to_lowercase());
    all.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    all
}

/// A type as people say it.
fn type_name(kind: &str) -> String {
    match kind {
        // i18n: Addons: the type of what a list has: films
        "movie" => t("Movie").to_owned(),
        // i18n: Addons: the type of what a list has: series of episodes
        "series" => t("Series").to_owned(),
        // i18n: Addons: the type of what a list has
        "anime" => t("Anime").to_owned(),
        // i18n: Addons: the type of what a list has: video channels
        "channel" => t("Channel").to_owned(),
        // i18n: Addons: the type of what a list has: television channels
        "tv" => t("TV").to_owned(),
        other => capital(other),
    }
}

/// "Top" of "top".
fn capital(s: &str) -> String {
    let mut all = s.chars();
    let first = all.next().into_iter().flat_map(char::to_uppercase);
    first.chain(all).collect()
}

/// "Popular - Movie".
fn catalog_title(c: &Catalog) -> String {
    let name = if c.name.trim().is_empty() {
        capital(&c.id)
    } else {
        c.name.trim().to_owned()
    };
    format!("{name} - {}", type_name(&c.kind))
}

/// The addon as it is browsed: an anime's catalogue has MyAnimeList's genres too.
fn browsed(a: &Addon) -> Addon {
    let mut a = a.clone();
    for c in a.catalogs.iter_mut().filter(|c| c.kind == "anime") {
        c.genres = addons::anime_genres(&c.genres);
    }
    a
}

/// What an addon is for, in words.
fn uses(a: &Addon) -> String {
    let mut all = Vec::new();
    if a.catalogs.iter().any(|c| c.kind == "channel") {
        // i18n: Addons: what an addon has: video channels
        all.push(t("Channels"));
    }
    if a.catalogs.iter().any(|c| c.kind != "channel") {
        // i18n: Addons: what an addon has: lists of titles
        all.push(t("Catalogues"));
    }
    let gives = |what: &str| a.resources.iter().any(|r| r.name == what);
    if gives("stream") {
        // i18n: Addons: what an addon has: where a film or an episode can be played or downloaded from
        all.push(t("Streams"));
    }
    if gives("subtitles") {
        // i18n: Addons: what an addon has
        all.push(t("Subtitles"));
    }
    if a.private {
        // i18n: Addons: an addon whose link contains private configuration or tokens (stored sealed)
        all.push(t("Private"));
    }
    let mut said = all.join(", ");
    if a.off {
        // i18n: Addons: an addon that is turned off
        said = format!("{said} - {}", t("off"));
    }
    said
}

fn language_name(code: &str) -> String {
    if code.is_empty() {
        // i18n: Addons: a subtitle whose language isn't said
        return t("Unknown").to_owned();
    }
    addons::language(code).to_owned()
}

/// The languages found, each once, A to Z.
fn languages(found: &[(Subtitle, String)]) -> Vec<String> {
    let mut all: Vec<String> = found.iter().map(|(s, _)| language_name(&s.lang)).collect();
    all.sort();
    all.dedup();
    all
}

/// A subtitle's first lines, each with its time.
fn first_lines(s: &mdm_tools::subtext::Subtitle) -> String {
    let line = |c: &mdm_tools::subtext::Cue| {
        let s = c.from / 1000;
        let text = c.text.replace('\n', " / ");
        format!("{}:{:02}:{:02}  {text}", s / 3600, s / 60 % 60, s % 60)
    };
    let all: Vec<String> = s.cues.iter().take(LOOK).map(line).collect();
    all.join("\n")
}

/// The name a film or an episode is saved under.
fn full_title(e: &Entry, v: &Video) -> String {
    let said = if v.title != e.name {
        format!("{} - {}", e.name, v.title)
    } else if e.year.is_empty() {
        e.name.clone()
    } else {
        format!("{} ({})", e.name, e.year)
    };
    said.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl AddonsWindow {
    pub fn new() -> Self {
        let addons = addons::load();
        let key = addons::load_key();
        let refresh = addons.iter().map(|a| Ask {
            want: Want::Refresh(a.url.clone()),
            url: addons::manifest_url(&a.url),
            keep: Some(addonnet::MANIFEST),
            file: None,
        });
        AddonsWindow {
            asks: refresh.collect(),
            addons,
            link: String::new(),
            link_last: String::new(),
            private_link: false,
            offered: Vec::new(),
            place: Place::default(),
            view: View::List,
            turn: 0,
            waiting: 0,
            listing: false,
            failed: Vec::new(),
            note: String::new(),
            pictures: HashMap::new(),
            photos: HashMap::new(),
            performers: HashSet::new(),
            key_typed: key.clone(),
            key,
            unanswered: None,
            menu: None,
            size: [W, H],
            board: Board::default(),
            watched: addons::load_watched(),
            laid: addons::Rows::load(),
            typed: None,
            card_at: f64::NEG_INFINITY,
            films: Vec::new(),
            pressed: String::new(),
        }
    }

    /// The window as Tasks opens it: on the Board, or the addons' list when it would have none.
    pub fn on_board() -> Self {
        let mut w = Self::new();
        if w.addons.iter().any(|a| !a.off) {
            w.open_board();
        }
        w
    }

    /// The window on `video`: its title and episode guessed from its name.
    pub fn find_subtitles(&mut self, video: PathBuf) {
        let name = video
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let (title, episode) = addons::guess(&name);
        self.go(View::Finding(Box::new(Finding {
            video,
            title,
            series: episode.is_some(),
            season: episode.map(|e| e.0.to_string()).unwrap_or_default(),
            episode: episode.map(|e| e.1.to_string()).unwrap_or_default(),
            ..Finding::default()
        })));
        // One in a list saved by an earlier version says what it has once it is read again.
        let some = |a: &Addon| a.gives("subtitles") || a.resources.is_empty();
        if !self.addons.iter().any(some) {
            // i18n: Addons: Find subtitles with no addon that has any
            self.note =
                t("Add an addon that has subtitles first (Back, then paste its link).").to_owned();
        }
    }

    /// A link to add, as if typed (checks).
    pub fn add_link(&mut self, link: &str) {
        self.go(View::List);
        self.link = link.to_owned();
        self.add_typed();
    }

    /// Opens the addon of that place in the list (checks).
    pub fn open_nth(&mut self, n: usize) {
        self.place.chosen = Some(n);
        self.open_addon();
    }

    /// Agrees to what is offered (checks).
    pub fn accept(&mut self) {
        for a in std::mem::take(&mut self.offered) {
            match self.addons.iter_mut().find(|b| b.url == a.url) {
                Some(b) => *b = a,
                None => self.addons.push(a),
            }
        }
        self.keep();
        self.note.clear();
        self.place = Place::default();
    }

    /// Does as a click would (off-screen checks): `search=<text>` in every addon, `genre=<name>,<name>`
    /// of the catalogue shown, `choose=<row>`, `info=<row>` or `menu=<row>` in the list
    /// shown, `board`, `scroll=<points>` of it, `all=<row>` of it, `arrange=<row>` (its menu), `hide=<row>`, `edit` (its rows), `actor=<n>` of the information, `films=<n>` (their order), `subtitle=<n>` (added or taken out), `look`, `play`, `download`.
    pub fn told(&mut self, what: &str) {
        let (what, with) = what.split_once('=').unwrap_or((what, ""));
        let n = with.parse().unwrap_or(0);
        match what {
            "search" => self.open_all(),
            "board" => self.open_board(),
            "scroll" => self.board.scroll.to = n as f32,
            "all" => self.see_all(n),
            "arrange" => {
                let row = self.board.rows.get(n).map(Row::name);
                self.board.menu = row.map(|name| (name, egui::pos2(700.0, 120.0)));
            }
            "edit" => self.board.edit = Some(Edit::default()),
            "hide" => {
                if let Some(name) = self.board.rows.get(n).map(Row::name) {
                    self.arrange(&name, Arrange::Remove, "");
                }
            }
            _ => {}
        }
        let View::Browse(b) = &mut self.view else {
            return;
        };
        match (what, &mut b.streams, &mut b.open) {
            ("search", ..) => {
                b.search = with.to_owned();
                self.ask_entries(false);
            }
            ("genre", ..) => {
                let c = b.addon.catalogs.get(b.catalog);
                let all = c.iter().flat_map(|c| &c.genres);
                // `/show` comes in lower case.
                let named = |g: &&String| with.split(',').any(|w| g.eq_ignore_ascii_case(w));
                b.genres = all.filter(named).cloned().collect();
                if b.genres_changed() {
                    self.ask_entries(false);
                }
            }
            ("catalog", ..) => {
                b.catalog = n;
                b.genres.clear();
                self.ask_entries(false);
            }
            ("choose", Some(s), _) => {
                s.place.chosen = Some(n);
                self.stream_chosen();
            }
            ("choose", None, Some(o)) => {
                o.place.chosen = Some(n);
                self.ask_streams();
            }
            ("info", ..) => {
                b.place.chosen = Some(n);
                self.ask_info();
            }
            ("actor", ..) => self.open_actor(n),
            ("tag", ..) => {
                let all = b.info.as_ref().map(Info::tags);
                if let Some(tag) = all.and_then(|all| all.into_iter().nth(n)) {
                    self.open_tag(&tag);
                }
            }
            ("films", ..) => {
                b.sort = FilmSort::ALL.get(n).copied().unwrap_or_default();
                b.list();
            }
            ("menu", ..) => {
                b.place.chosen = Some(n);
                self.menu = Some(egui::pos2(200.0, 120.0));
            }
            ("choose", None, None) => {
                b.place.chosen = Some(n);
                self.ask_videos();
            }
            ("subtitle", Some(s), _) => {
                if let Some(x) = s.subs.get(n).map(|(x, _)| x.clone()) {
                    s.toggle(&x);
                    s.shown = Some(x);
                }
            }
            ("look", Some(s), _) => {
                if let Some(x) = s.shown().cloned() {
                    self.look_at(x);
                }
            }
            _ => self.pressed = what.to_owned(),
        }
    }

    fn go(&mut self, view: View) {
        self.board.menu = None;
        self.board.edit = None;
        self.view = view;
        self.fresh();
        self.note.clear();
    }

    /// Answers still to come are no longer wanted.
    fn fresh(&mut self) -> u64 {
        self.turn += 1;
        self.waiting = 0;
        self.listing = false;
        self.failed.clear();
        // What couldn't be had is looked for again.
        self.pictures.retain(|_, p| !matches!(p, Picture::None(..)));
        self.photos.retain(|_, at| at.is_some());
        self.turn
    }

    fn ask(&mut self, want: Want, url: String, keep: Option<Duration>) {
        self.waiting += 1;
        self.asks.push(Ask {
            want,
            url,
            keep,
            file: None,
        });
    }

    /// The addons that have `what` for that video: their places, and where each is asked.
    fn having(&self, what: &str, kind: &str, id: &str, extra: &str) -> Vec<(usize, String)> {
        self.addons
            .iter()
            .enumerate()
            .filter(|(_, a)| a.has(what, kind, id))
            .map(|(n, a)| (n, addons::asked(&a.url, what, kind, id, extra)))
            .collect()
    }

    fn keep(&mut self) {
        if let Err(e) = addons::save(&self.addons) {
            self.note = e;
        }
    }

    fn add_typed(&mut self) {
        self.note.clear();
        match addons::link(&self.link) {
            Ok(link) => self.ask_link(link),
            Err(e) => self.note = e,
        }
    }

    fn ask_link(&mut self, link: Link) {
        match link {
            Link::Addon(base) => {
                let url = addons::manifest_url(&base);
                self.ask(Want::Manifest(base), url, None);
            }
            Link::Page(url) => self.ask(Want::Page, url, None),
        }
    }

    fn add_file(&mut self, file: &std::path::Path) {
        self.note.clear();
        let read = match std::fs::metadata(file) {
            Ok(m) if m.len() > addons::MAX_FILE => {
                // i18n: Addons: the file chosen is too large to be a list of addons
                Err(t("That file is too large to be a list of addons.").to_owned())
            }
            _ => std::fs::read(file)
                .map_err(|e| e.to_string())
                .and_then(|b| addons::links_in_file(&String::from_utf8_lossy(&b))),
        };
        match read {
            Ok(links) => {
                for link in links.iter().filter_map(|l| addons::link(l).ok()) {
                    self.ask_link(link);
                }
            }
            Err(e) => self.note = e,
        }
    }

    fn open_addon(&mut self) {
        let Some(a) = self.place.chosen.and_then(|i| self.addons.get(i)) else {
            return;
        };
        let a = browsed(a);
        if a.off {
            return;
        }
        // Stream-only addons (such as Torrentio) have no catalogues of their own: open Search
        // across titles so their streams can be used immediately.
        if a.catalogs.is_empty() {
            if a.gives("stream") {
                self.open_board();
            }
            return;
        }
        let first = a.catalogs.iter().position(|c| !c.search_only).unwrap_or(0);
        self.go(View::Browse(Box::new(Browse {
            addon: a,
            catalog: first,
            ..Browse::default()
        })));
        self.ask_entries(false);
    }

    /// The genres of every addon's catalogues of `kind` ([`genres_in`]).
    fn genres_of(&self, kind: &str) -> Vec<String> {
        let on = self.addons.iter().filter(|a| !a.off);
        genres_in(on.flat_map(|a| a.catalogs.iter().filter(|c| c.kind == kind)))
    }

    /// Every addon's catalogues that can be searched, as one. When only stream/subtitle addons
    /// are installed (no catalogue addon yet), falls back to Cinemeta so movies and series can
    /// still be searched right away.
    fn open_all(&mut self) {
        self.go(View::Browse(Box::new(Browse {
            addon: Addon {
                catalogs: self.all_types(),
                ..Addon::default()
            },
            ..Browse::default()
        })));
        self.ask_entries(false);
    }

    /// [`Self::open_all`]'s catalogues: one of each type, and last one of every type.
    fn all_types(&self) -> Vec<Catalog> {
        let mut catalogs: Vec<Catalog> = Vec::new();
        for a in self.addons.iter().filter(|a| !a.off) {
            for c in &a.catalogs {
                if catalogs.iter().all(|k| k.kind != c.kind) {
                    catalogs.push(Catalog {
                        kind: c.kind.clone(),
                        // i18n: Addons: in the list of catalogues: a search of every addon's
                        name: t("Every addon").to_owned(),
                        search: true,
                        search_only: true,
                        genres: self.genres_of(&c.kind),
                        pages: true,
                        ..Catalog::default()
                    });
                }
            }
        }
        if catalogs.is_empty()
            && self
                .addons
                .iter()
                .any(|a| !a.off && (a.gives("stream") || a.gives("subtitles")))
        {
            catalogs.extend(titles_addon().catalogs.into_iter().map(|c| Catalog {
                id: String::new(),
                name: t("Every addon").to_owned(),
                search_only: true,
                ..c
            }));
        }
        // MyAnimeList lists anime whatever the addons have.
        let genres = addons::anime_genres(&self.genres_of("anime"));
        match catalogs.iter_mut().find(|c| c.kind == "anime") {
            Some(c) => c.genres = genres,
            None => catalogs.push(Catalog {
                kind: "anime".to_owned(),
                name: t("Every addon").to_owned(),
                search: true,
                search_only: true,
                genres,
                pages: true,
                ..Catalog::default()
            }),
        }
        // And of every type, by the genres of all but anime (MyAnimeList's lists are no genres).
        let of = catalogs.iter().filter(|c| c.kind != "anime");
        let mut genres: Vec<String> = of.flat_map(|c| c.genres.iter().cloned()).collect();
        genres.sort_by_key(|g| g.to_lowercase());
        genres.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let on = self.addons.iter().filter(|a| !a.off);
        if on.clone().any(|a| a.for_adults() && !a.catalogs.is_empty()) {
            catalogs.push(Catalog {
                kind: addons::ADULT.to_owned(),
                name: t("Every addon").to_owned(),
                search: true,
                search_only: true,
                genres: genres_in(on.filter(|a| a.for_adults()).flat_map(|a| &a.catalogs)),
                pages: true,
                ..Catalog::default()
            });
        }
        catalogs.push(Catalog {
            search: true,
            search_only: true,
            genres,
            pages: true,
            ..Catalog::default()
        });
        catalogs
    }

    /// The Board: every type, nothing searched for.
    fn open_board(&mut self) {
        self.open_all();
        if let View::Browse(b) = &mut self.view {
            b.catalog = b.addon.catalogs.len().saturating_sub(1);
        }
        self.note.clear();
        self.lay_rows();
        self.ask_watched();
    }

    /// The pictures of what was played that weren't had then.
    fn ask_watched(&mut self) {
        let bare = self.watched.iter().map(|w| &w.entry);
        let bare = bare.filter(|e| e.picture.is_none() && !addons::is_imdb(&e.id));
        let asks: Vec<Ask> = bare
            .filter_map(|e| {
                let (_, url) = self.having("meta", &e.kind, &e.id, "").into_iter().next()?;
                Some(Ask {
                    want: Want::About(e.id.clone()),
                    url,
                    keep: Some(addonnet::META),
                    file: None,
                })
            })
            .collect();
        self.asks.extend(asks);
    }

    /// The Board's rows by the addons there are now; those that were there keep what they have.
    fn lay_rows(&mut self) {
        let mut old = std::mem::take(&mut self.board.rows);
        let mut rows = Vec::new();
        for a in self.addons.iter().filter(|a| !a.off) {
            let listed = a.catalogs.iter().filter(|c| !c.search_only);
            rows.extend(listed.map(|c| Row {
                adult: a.for_adults(),
                ..Row::new(&a.url, &a.name, c)
            }));
        }
        // Addons that have streams alone: the titles' own catalogue, as in a search.
        if rows.is_empty() && self.addons.iter().any(|a| !a.off && a.gives("stream")) {
            let titles = titles_addon();
            let all = titles.catalogs.iter();
            rows.extend(all.map(|c| Row::new(&titles.url, &titles.name, c)));
        }
        let genres = addons::anime_genres(&[]);
        let genres = genres[addons::anime_lists().count()..].to_vec();
        rows.extend(addons::anime_lists().map(|name| {
            let list = Catalog {
                kind: "anime".to_owned(),
                id: name.to_owned(),
                name: name.to_owned(),
                genres: genres.clone(),
                pages: true,
                ..Catalog::default()
            };
            Row::new("", "MyAnimeList", &list)
        }));
        rows.push(Row {
            // i18n: Addons: a row of posters: what was played last, to go on with
            title: t("Continue Watching").to_owned(),
            catalog: Catalog {
                id: WATCHED.to_owned(),
                ..Catalog::default()
            },
            ..Row::default()
        });
        let mut names = HashSet::new();
        for row in &mut rows {
            if !names.insert(row.name()) {
                use md5::Digest;
                let sum = md5::Md5::digest(row.url.as_bytes());
                row.twin = sum[..4].iter().map(|b| format!("{b:02x}")).collect();
            }
        }
        let of_genre = |a: &addons::Added| {
            let row = rows.iter().find(|x| x.name() == a.row)?;
            Some(Row {
                title: format!("{} - {}", row.title, a.genre),
                genre: a.genre.clone(),
                ..row.clone()
            })
        };
        let added: Vec<Row> = self.laid.added.iter().filter_map(of_genre).collect();
        rows.extend(added);
        for row in &mut rows {
            if let Some(at) = old.iter().position(|o| o.key() == row.key()) {
                let was = old.swap_remove(at);
                *row = Row {
                    failed: false,
                    twin: std::mem::take(&mut row.twin),
                    ..was
                };
            }
            if row.is_watched() {
                row.entries = self.watched.iter().map(|x| x.entry.clone()).collect();
                row.end = true;
            }
        }
        for row in &mut rows {
            row.hidden = self.laid.hidden.contains(&row.name());
        }
        // As the user put them; else what was played last, then the anime: what airs now leads
        // them, and the best of all time is their last.
        rows.sort_by_key(|row| {
            let of = match row.catalog.id.as_str() {
                _ if row.is_watched() => 0,
                addons::AIRING if row.url.is_empty() => 1,
                "Top Anime" if row.url.is_empty() => 3,
                _ if row.catalog.kind == "anime" => 2,
                _ => 4,
            };
            (self.laid.place(&row.name()), of)
        });
        self.board.rows = rows;
    }

    /// Moves the Board's row of that name among those of `kind`, or takes it off.
    fn arrange(&mut self, name: &str, what: Arrange, kind: &str) {
        let rows = &self.board.rows;
        let all: Vec<String> = rows.iter().map(Row::name).collect();
        let on: Vec<String> = rows.iter().filter(|x| x.on(kind)).map(Row::name).collect();
        let at = on.iter().position(|n| n == name);
        let to = match what {
            Arrange::Top => all.first(),
            Arrange::Up => at.and_then(|n| on.get(n.checked_sub(1)?)),
            Arrange::Down => at.and_then(|n| on.get(n + 1)),
            Arrange::Remove => {
                let had = self.laid.added.len();
                self.laid.added.retain(|a| a.name() != name);
                if self.laid.added.len() == had {
                    self.laid.hidden.push(name.to_owned());
                }
                None
            }
        };
        if let Some(to) = to {
            let after = matches!(what, Arrange::Down);
            self.laid.shift(&all, name, to, after);
        }
        self.laid.save();
        self.lay_rows();
    }

    /// Puts the list of that name on the Board, as its first row: all of it, or `genre` alone.
    fn add_row(&mut self, row: String, genre: &str) {
        let mut name = row.clone();
        if !genre.is_empty() {
            let one = addons::Added {
                row,
                genre: genre.to_owned(),
            };
            name = one.name();
            if !self.laid.added.contains(&one) {
                self.laid.added.push(one);
            }
        }
        self.laid.hidden.retain(|n| *n != name);
        self.lay_rows();
        self.arrange(&name, Arrange::Top, "");
    }

    /// The row of that name dropped before the one of number `slot` of those on the Board, or
    /// after the last.
    fn drop_row(&mut self, name: &str, slot: usize) {
        let rows = &self.board.rows;
        let all: Vec<String> = rows.iter().map(Row::name).collect();
        let on = rows.iter().filter(|x| !x.hidden).map(Row::name);
        let on: Vec<String> = on.collect();
        let to = on.get(slot).or(on.last());
        if let Some(to) = to {
            self.laid.shift(&all, name, to, slot >= on.len());
            self.laid.save();
            self.lay_rows();
        }
    }

    /// The menu of a row of the Board, while it is open.
    fn row_menu(&mut self, ui: &Ui, kind: &str) {
        use crate::chrome::{self, MenuEntry, PopupResult};
        let Some((name, at)) = self.board.menu.clone() else {
            return;
        };
        let rows = &self.board.rows;
        let on: Vec<String> = rows.iter().filter(|x| x.on(kind)).map(Row::name).collect();
        let (up, down) = (on.first() != Some(&name), on.last() != Some(&name));
        let entries = vec![
            // i18n: Addons: menu of a row of posters: makes it the first row
            MenuEntry::Item("Move to top", Arrange::Top, up, false),
            // i18n: Addons: menu of a row of posters: puts it before the row above it
            MenuEntry::Item("Move up", Arrange::Up, up, false),
            // i18n: Addons: menu of a row of posters: puts it after the row under it
            MenuEntry::Item("Move down", Arrange::Down, down, false),
            MenuEntry::Sep,
            // i18n: Addons: menu of a row of posters: takes the row off the page; "Edit Board..." can add it again
            MenuEntry::Item("Remove this row", Arrange::Remove, true, false),
        ];
        let menu = chrome::MenuKind::Context;
        let got = chrome::popup(ui.ctx(), menu, "addons-row", at, &entries, &|_| None);
        // The keys were the menu's: Escape doesn't close the window too.
        winui::take_key(ui, egui::Key::Escape);
        if !matches!(got, PopupResult::Open) {
            self.board.menu = None;
        }
        if let PopupResult::Chosen(what) = got {
            self.arrange(&name, what, kind);
        }
    }

    /// All of that row of the Board, page after page.
    fn see_all(&mut self, n: usize) {
        let (Some(row), View::Browse(b)) = (self.board.rows.get(n), &mut self.view) else {
            return;
        };
        let mut now = Browse::default();
        if row.url.is_empty() {
            now.addon = b.addon.clone();
            now.genres.insert(row.catalog.name.clone());
            let mut all = now.addon.catalogs.iter();
            now.catalog = all.position(|c| c.kind == "anime").unwrap_or(0);
        } else {
            let own = self.addons.iter().find(|a| a.url == row.url);
            now.addon = own.map_or_else(titles_addon, browsed);
            let same = |c: &Catalog| c.id == row.catalog.id && c.kind == row.catalog.kind;
            now.catalog = now.addon.catalogs.iter().position(same).unwrap_or(0);
        }
        if !row.genre.is_empty() {
            now.genres.insert(row.genre.clone());
        }
        now.behind = Some(std::mem::take(b));
        self.go(View::Browse(Box::new(now)));
        self.ask_entries(false);
    }

    /// That entry alone, chosen; Back from what is opened of it goes to the Board.
    fn step_in(&mut self, e: Entry, url: &str) {
        if let View::Browse(b) = &mut self.view {
            let behind = std::mem::take(b);
            self.go(View::Browse(Box::new(Browse {
                // Whose it is: what that addon says of it comes first.
                addon: Addon {
                    url: url.to_owned(),
                    ..Addon::default()
                },
                entries: vec![e],
                place: Place {
                    chosen: Some(0),
                    ..Place::default()
                },
                direct: true,
                behind: Some(behind),
                ..Browse::default()
            })));
        }
    }

    /// The streams of what was played last of the entry of that number.
    fn go_on(&mut self, id: &str) {
        let Some(w) = self.watched.iter().find(|w| w.entry.id == id).cloned() else {
            return;
        };
        self.step_in(w.entry.clone(), "");
        let paged = w.page.is_some();
        if let View::Browse(b) = &mut self.view {
            b.open = Some(Opened {
                about: w.entry.said(),
                entry: Some(w.entry),
                videos: vec![Video {
                    id: w.video,
                    title: w.title,
                    page: w.page,
                    ..Video::default()
                }],
                place: Place {
                    chosen: Some(0),
                    ..Place::default()
                },
                ..Opened::default()
            });
        }
        if !paged {
            self.ask_streams();
        }
    }

    /// The chosen video is played: the Board goes on from it.
    fn played(&mut self) {
        let Some(v) = self.chosen_video() else { return };
        let View::Browse(b) = &self.view else { return };
        let Some(o) = &b.open else { return };
        let Some(e) = o.entry.clone() else { return };
        let all = o.videos.len();
        let at = o.place.chosen.unwrap_or(0) + 1;
        let part = (e.kind != "channel" && all > 1).then(|| at as f32 / all as f32);
        let now = addons::Watched {
            entry: e,
            video: v.id,
            title: v.title,
            page: v.page,
            part,
        };
        addons::watch(&mut self.watched, now);
        addons::save_watched(&self.watched);
        self.lay_rows();
    }

    fn ask_entries(&mut self, more: bool) {
        let turn = self.fresh();
        self.note.clear();
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(c) = b.addon.catalogs.get(b.catalog).cloned() else {
            return;
        };
        if !more {
            b.got.clear();
            b.entries.clear();
            b.asked.clear();
            b.looked_up.clear();
            b.place = Place::default();
            b.end = false;
            b.grew = 0;
        }
        let search = if c.search {
            b.search.trim().to_owned()
        } else {
            String::new()
        };
        // Every addon's: those with that genre list it without a search.
        let every = b.addon.url.is_empty();
        let anime = c.kind == "anime";
        // Of every type, or the one chosen.
        let mut kinds: Vec<String> = vec![c.kind.clone()];
        if every && c.kind.is_empty() {
            let all = b.addon.catalogs.iter().map(|c| c.kind.clone());
            kinds = all
                .filter(|k| !k.is_empty() && k != addons::ADULT)
                .collect();
        }
        // Whatever type the addons for adults give it, and theirs alone.
        let adult = every && c.kind == addons::ADULT;
        if adult {
            let theirs = self.addons.iter().filter(|a| !a.off && a.for_adults());
            kinds.clear();
            for x in theirs.flat_map(|a| &a.catalogs) {
                if !kinds.contains(&x.kind) {
                    kinds.push(x.kind.clone());
                }
            }
        }
        if c.search_only && search.is_empty() && (!(every || anime) || b.genres.is_empty()) {
            // i18n: Addons: a catalogue that only answers a search
            self.note = t("Type what to look for and press Search.").to_owned();
            return;
        }
        // Direct IMDb / Kitsu / TMDB ID typed in Search (e.g. tt0133093 or tt0903747:1:1).
        if !more && let Some((direct_id, inferred)) = addons::parse_direct_id(&search) {
            let kind = inferred.or(kinds.first().map(String::as_str));
            let kind = kind.unwrap_or_default().to_owned();
            let entry = Entry {
                id: direct_id.clone(),
                kind: kind.clone(),
                name: direct_id.clone(),
                year: String::new(),
                genres: Vec::new(),
                rating: String::new(),
                cast: Vec::new(),
                about: String::new(),
                picture: None,
            };
            b.entries = vec![entry.clone()];
            b.place.chosen = Some(0);
            b.end = true;
            if inferred == Some("series") && direct_id.contains(':') {
                b.open = Some(Opened {
                    entry: Some(entry.clone()),
                    videos: vec![addons::itself(&entry)],
                    place: Place {
                        chosen: Some(0),
                        ..Place::default()
                    },
                    ..Opened::default()
                });
                self.ask_streams();
            } else {
                self.ask_videos();
            }
            return;
        }
        b.asked.clone_from(&search);
        // How many of each addon's are here already.
        let skip = |n: usize, genre: &str| match b.got.get(&(n, genre.to_owned())) {
            Some(got) if more => got.len(),
            _ => 0,
        };
        // The same of a kind, when they are of several.
        let skip_of = |n: usize, genre: &str, kind: &str| match b.got.get(&(n, genre.to_owned())) {
            Some(got) if more && kinds.len() > 1 => got.iter().filter(|e| e.kind == kind).count(),
            _ => skip(n, genre),
        };
        // A search is of every genre, and its results are chosen from.
        let mut genres: Vec<&str> = b.genres.iter().map(String::as_str).collect();
        if genres.is_empty() || !search.is_empty() {
            genres = vec![""];
        }
        let mut from: Vec<(usize, String, String)> = Vec::new();
        let mut mal = every && !adult && kinds.iter().any(|k| k == "anime");
        // The titles' own catalogue, opened from the Board without being one of the addons.
        let titles = (b.addon.url == addons::TITLES).then_some((TITLES, &b.addon));
        let titles = titles.filter(|_| self.addons.iter().all(|a| a.url != addons::TITLES));
        let asked_of = self.addons.iter().enumerate().chain(titles);
        let plain = b.plain && !adult;
        let fits = |a: &Addon| !(adult || plain) || a.for_adults() == adult;
        for (n, a) in asked_of.filter(|(_, a)| fits(a)) {
            if every && !search.is_empty() {
                let same = |x: &&Catalog| x.search && kinds.contains(&x.kind);
                for x in a.catalogs.iter().filter(|x| !a.off && same(x)) {
                    from.push((
                        n,
                        String::new(),
                        addons::catalog_url(&a.url, x, &search, "", 0),
                    ));
                }
                // The words may be a tag it has a list of.
                let of_tag = |x: &Catalog| {
                    let mut all = x.genres.iter();
                    let own = all.find(|g| addons::tag_of(g).eq_ignore_ascii_case(&search))?;
                    Some((own.clone(), addons::catalog_url(&a.url, x, "", own, 0)))
                };
                let mut listed = a.catalogs.iter().filter(|x| !a.off && !x.search_only);
                if adult && let Some((own, url)) = listed.find_map(of_tag) {
                    from.push((n, own, url));
                }
            } else if every {
                // The first of its catalogues with each genre, as it writes it.
                let of = |kind: &str, genre: &str| {
                    let mut all = a.catalogs.iter().filter(|x| !a.off && (!more || x.pages));
                    all.find_map(|x| {
                        let own = x.genres.iter().find(|g| g.eq_ignore_ascii_case(genre));
                        let own = own.filter(|_| x.kind == kind && !x.search_only)?;
                        let at = skip_of(n, genre, kind);
                        let url = addons::catalog_url(&a.url, x, "", own, at);
                        Some((n, genre.to_owned(), url))
                    })
                };
                for kind in &kinds {
                    let all = genres.iter().filter_map(|g| of(kind, g));
                    from.extend(all.take(ASKED_GENRES));
                }
            } else if a.url == b.addon.url {
                // As the addon has it: an anime's was given MyAnimeList's genres too.
                let mut all = a.catalogs.iter();
                let own = all.find(|x| x.id == c.id && x.kind == c.kind);
                let own = own.unwrap_or(&c);
                let has = |g: &&&str| g.is_empty() || own.genres.iter().any(|x| x == **g);
                let answers = !own.search_only || !search.is_empty();
                mal = anime && !(answers && genres.iter().all(|g| has(&g)));
                let asked = genres.iter().filter(has).filter(|_| answers);
                from.extend(asked.take(ASKED_GENRES).map(|genre| {
                    let url = addons::catalog_url(&a.url, own, &search, genre, skip(n, genre));
                    (n, (*genre).to_owned(), url)
                }));
            }
        }
        // Fallback to Cinemeta's catalogue when Search all has only stream/subtitle addons.
        let none = || {
            let mut all = self.addons.iter().filter(|a| !a.off);
            !all.any(|a| a.catalogs.iter().any(|x| x.search))
        };
        if from.is_empty() && every && !adult && none() {
            let n = TITLES;
            let titles = titles_addon();
            for x in titles.catalogs.iter().filter(|x| kinds.contains(&x.kind)) {
                from.extend(genres.iter().take(ASKED_GENRES).map(|genre| {
                    let at = skip_of(n, genre, &x.kind);
                    let url = addons::catalog_url(addons::TITLES, x, &search, genre, at);
                    (n, (*genre).to_owned(), url)
                }));
            }
        }
        if mal {
            let chosen: Vec<&str> = b.genres.iter().map(String::as_str).collect();
            let url = addons::mal_url(&chosen, &search, skip(MAL, ""));
            from.extend(url.map(|url| (MAL, String::new(), url)));
        }
        // Until an answer has something new.
        b.end = true;
        self.listing = !from.is_empty();
        if from.is_empty() {
            self.note = t("Nothing found.").to_owned();
        }
        for (n, genre, url) in from {
            self.ask(Want::Entries(turn, n, genre), url, Some(addonnet::CATALOG));
        }
    }

    /// The entries of a search that came without genres and rating: an addon that knows them is
    /// asked, beside what the window waits for.
    fn ask_about(&mut self) {
        let View::Browse(b) = &mut self.view else {
            return;
        };
        if b.asked.is_empty() {
            return;
        }
        let room = ABOUT.saturating_sub(b.looked_up.len());
        let bare = b.got.values().flatten().filter(|e| {
            let title = e.id.starts_with("tt") && matches!(e.kind.as_str(), "movie" | "series");
            let bare = e.genres.is_empty() || (!b.actor.is_empty() && e.cast.is_empty());
            title && bare && !b.looked_up.contains(&e.id)
        });
        let bare: Vec<(String, String)> = bare
            .map(|e| (e.kind.clone(), e.id.clone()))
            .take(room)
            .collect();
        b.looked_up.extend(bare.iter().map(|(_, id)| id.clone()));
        for (kind, id) in bare {
            let knows = self.having("meta", &kind, &id, "").into_iter().next();
            let url = knows.map_or_else(
                || addons::asked(addons::TITLES, "meta", &kind, &id, ""),
                |(_, url)| url,
            );
            self.asks.push(Ask {
                want: Want::About(id),
                url,
                keep: Some(addonnet::META),
                file: None,
            });
        }
    }

    /// All there is to say of the chosen entry: the addons that know it are asked, and the titles'
    /// own catalogue, which names the actors when they don't.
    fn ask_info(&mut self) {
        let turn = self.fresh();
        self.note.clear();
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(e) = b.place.chosen.and_then(|i| b.entries.get(i)).cloned() else {
            return;
        };
        b.open = None;
        b.mal_asked = false;
        b.info = Some(Info {
            entry: e.clone(),
            meta: None,
            place: Place::default(),
        });
        let mut from = self.having("meta", &e.kind, &e.id, "");
        let title = e.id.starts_with("tt") && matches!(e.kind.as_str(), "movie" | "series");
        let at = addons::asked(addons::TITLES, "meta", &e.kind, &e.id, "");
        if title && from.iter().all(|(_, url)| *url != at) {
            from.push((TITLES, at));
        }
        if from.is_empty() && addons::is_anime_id(&e.id) {
            from.push((
                ANIME,
                addons::asked(addons::ANIME, "meta", "anime", &e.id, ""),
            ));
        }
        self.listing = true;
        if from.is_empty() && !self.ask_mal() {
            self.settled();
        }
        for (n, url) in from {
            self.ask(Want::Info(turn, n), url, Some(addonnet::META));
        }
    }

    /// What has that tag of the title whose information is shown: with an addon for adults' all
    /// those addons find by it, else every other addon's and MyAnimeList's of that genre.
    fn open_tag(&mut self, tag: &str) {
        let View::Browse(b) = &self.view else { return };
        let Some(e) = b.info.as_ref().map(|i| &i.entry) else {
            return;
        };
        let anime = addons::is_anime(e);
        let knows = |a: &Addon| ["meta", "stream"].iter().any(|w| a.has(w, &e.kind, &e.id));
        let mut all = self.addons.iter();
        let adult =
            !anime && !addons::is_imdb(&e.id) && all.any(|a| !a.off && a.for_adults() && knows(a));
        let kind = match (adult, anime) {
            (true, _) => addons::ADULT,
            (_, true) => "anime",
            _ => "",
        };
        let catalogs = self.all_types();
        let at = catalogs.iter().position(|c| c.kind == kind);
        let at = at.unwrap_or(catalogs.len() - 1);
        let same = |g: &&String| g.eq_ignore_ascii_case(tag);
        let listed = catalogs[at].genres.iter().find(same).cloned();
        // MyAnimeList has lists of more than the genres to choose from.
        let known = || anime && addons::mal_url(&[tag], "", 0).is_some();
        let genre = listed.or_else(|| known().then(|| tag.to_owned()));
        let genre = genre.filter(|_| !adult);
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let now = Browse {
            addon: Addon {
                catalogs,
                ..Addon::default()
            },
            catalog: at,
            search: if genre.is_some() { "" } else { tag }.to_owned(),
            genres: genre.into_iter().collect(),
            plain: !adult,
            behind: Some(std::mem::take(b)),
            ..Browse::default()
        };
        self.go(View::Browse(Box::new(now)));
        self.ask_entries(false);
    }

    /// The films and series of that actor of the information shown: their name is searched for in
    /// every catalogue of either that can be, and in the titles' own, which knows actors.
    fn open_actor(&mut self, n: usize) {
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let cast = b.info.as_ref().and_then(|i| i.meta.as_ref());
        let Some(name) = cast.and_then(|m| m.cast.get(n)).map(|c| c.name.clone()) else {
            return;
        };
        let behind = std::mem::take(b);
        let mut genres = self.genres_of("movie");
        genres.extend(self.genres_of("series"));
        genres.extend(GENRES.iter().chain(&SERIES_GENRES).map(|g| (*g).to_owned()));
        genres.sort_by_key(|g| g.to_lowercase());
        genres.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        let catalog = Catalog {
            search: true,
            genres,
            ..Catalog::default()
        };
        self.go(View::Browse(Box::new(Browse {
            addon: Addon {
                catalogs: vec![catalog],
                ..Addon::default()
            },
            search: name.clone(),
            asked: name.clone(),
            actor: name.clone(),
            behind: Some(behind),
            end: true,
            ..Browse::default()
        })));
        let turn = self.turn;
        let mut from: Vec<(usize, &str, String)> = Vec::new();
        for kind in ["movie", "series"] {
            for (n, a) in self.addons.iter().enumerate().filter(|(_, a)| !a.off) {
                for c in a.catalogs.iter().filter(|c| c.search && c.kind == kind) {
                    from.push((n, kind, addons::catalog_url(&a.url, c, &name, "", 0)));
                }
            }
            let titles = Catalog {
                kind: kind.to_owned(),
                id: "top".to_owned(),
                search: true,
                ..Catalog::default()
            };
            let at = addons::catalog_url(addons::TITLES, &titles, &name, "", 0);
            if from.iter().all(|(.., url)| *url != at) {
                from.push((TITLES, kind, at));
            }
        }
        self.listing = true;
        for (n, kind, url) in from {
            let want = Want::Entries(turn, n, kind.to_owned());
            self.ask(want, url, Some(addonnet::CATALOG));
        }
    }

    /// Opens the chosen entry: every addon that knows it is asked what is in it.
    fn ask_videos(&mut self) {
        let turn = self.fresh();
        self.note.clear();
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(e) = b.place.chosen.and_then(|i| b.entries.get(i)).cloned() else {
            return;
        };
        let own = b.addon.url.clone();
        b.streams = None;
        b.mal_asked = false;
        b.open = Some(Opened {
            entry: Some(e.clone()),
            about: e.said(),
            ..Opened::default()
        });
        let mut from = self.having("meta", &e.kind, &e.id, "");
        // For series with no meta addon installed, ask Cinemeta so episodes are listed.
        if from.is_empty() && e.kind == "series" && e.id.starts_with("tt") {
            from.push((
                TITLES,
                addons::asked(addons::TITLES, "meta", &e.kind, &e.id, ""),
            ));
        }
        // An anime's episodes by the numbers stream addons know.
        if from.is_empty() && addons::is_anime_id(&e.id) {
            from.push((
                ANIME,
                addons::asked(addons::ANIME, "meta", "anime", &e.id, ""),
            ));
        }
        self.listing = true;
        if from.is_empty() && !self.ask_mal() {
            self.settled();
        }
        for (n, url) in from {
            let own = self.addons.get(n).is_some_and(|a| a.url == own);
            self.ask(Want::Meta(turn, n, own), url, Some(addonnet::META));
        }
    }

    /// MyAnimeList is asked about the anime that is open, once the addons have answered: always
    /// for its information, and for its episodes when they list none. Whether it is.
    fn ask_mal(&mut self) -> bool {
        let View::Browse(b) = &mut self.view else {
            return false;
        };
        let e = match (&b.streams, &b.open, &b.info) {
            (None, Some(o), _) if o.videos.is_empty() => o.entry.clone(),
            (None, None, Some(i)) => Some(i.entry.clone()),
            _ => None,
        };
        // Its types say that what the addon has is drawn: MyAnimeList knows who speaks in it.
        let drawn = |e: &Entry| {
            let mut all = self.addons.iter();
            all.any(|a| a.types.iter().any(|t| t == "hentai") && a.has("meta", &e.kind, &e.id))
        };
        let known = |e: &Entry| {
            let drawn = || b.open.is_none() && !addons::is_imdb(&e.id) && drawn(e);
            addons::is_anime(e) || drawn()
        };
        let Some(e) = e.filter(|e| !b.mal_asked && known(e)) else {
            return false;
        };
        b.mal_asked = true;
        if let Some(id) = addons::mal_id(&e.id) {
            self.ask_mal_page(id);
        } else if e.name == e.id {
            return false;
        } else {
            let url = addons::mal_find_url(&e.name);
            self.ask(Want::MalFind(self.turn), url, Some(addonnet::META));
        }
        true
    }

    fn ask_mal_page(&mut self, id: u32) {
        let keep = Some(addonnet::META);
        self.ask(Want::Mal(self.turn), addons::mal_page_url(id), keep);
        if matches!(&self.view, View::Browse(b) if b.open.is_none()) {
            self.ask(Want::MalCast(self.turn), addons::mal_cast_url(id), keep);
        }
    }

    /// [`Self::having`] for the video `id`: by the number its entry's own makes for it, and by
    /// `id` where the addon doesn't take that.
    fn having_either(&self, what: &str, e: &Entry, id: &str) -> Vec<(usize, String)> {
        let own = addons::own_number(&e.id, id);
        let mut all = own.map_or_else(Vec::new, |own| self.having(what, &e.kind, &own, ""));
        for (n, url) in self.having(what, &e.kind, id, "") {
            if all.iter().all(|(m, _)| *m != n) {
                all.push((n, url));
            }
        }
        all
    }

    /// The streams of the chosen video, and the subtitles for it, from every addon that has any.
    fn ask_streams(&mut self) {
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(o) = &b.open else { return };
        let Some((e, v)) = o.entry.clone().zip(self.chosen_video()) else {
            return;
        };
        let shown = v.picture.clone().filter(|url| !failed(&self.pictures, url));
        let shown = shown.or_else(|| poster_at(&self.pictures, &self.photos, &e));
        let turn = self.fresh();
        self.note.clear();
        let mut from = Vec::new();
        if v.streams.is_empty() {
            from = self.having_either("stream", &e, &v.id);
        }
        if from.is_empty() && v.streams.is_empty() {
            // i18n: Addons: the chosen film or episode: none of the addons added supplies streams for it
            self.note = t("No addon here has streams for it. Add one that does.").to_owned();
            return;
        }
        let subs = self.having_either("subtitles", &e, &v.id);
        let mut s = Streams {
            title: full_title(&e, &v),
            kind: e.kind,
            id: v.id,
            picture: shown,
            got: BTreeMap::from([(0, v.streams)]),
            ..Streams::default()
        };
        s.rank();
        if let View::Browse(b) = &mut self.view {
            b.streams = Some(s);
        }
        self.listing = true;
        for (n, url) in from {
            self.ask(Want::Streams(turn, n), url, None);
        }
        for (n, url) in subs {
            self.ask(Want::Subtitles(turn, n), url, None);
        }
    }

    /// Another stream was chosen: its subtitles, asked for again by its file when it says it.
    fn stream_chosen(&mut self) {
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(s) = &mut b.streams else { return };
        s.rank_subtitles();
        let Some(x) = s.stream() else { return };
        if x.file.is_empty() && x.hash.is_empty() {
            return;
        }
        let extra = addons::subtitle_extra(&x.file, x.size, &x.hash);
        if !s.asked.insert(extra.clone()) {
            return;
        }
        let (kind, id) = (s.kind.clone(), s.id.clone());
        for (n, url) in self.having("subtitles", &kind, &id, &extra) {
            self.ask(Want::Subtitles(self.turn, n), url, None);
        }
    }

    fn chosen_video(&self) -> Option<Video> {
        let View::Browse(b) = &self.view else {
            return None;
        };
        let o = b.open.as_ref()?;
        o.videos.get(o.place.chosen?).cloned()
    }

    /// Every addon asked has answered: what came of it, and who failed.
    fn settled(&mut self) {
        self.listing = false;
        let mut straight_on = false;
        let nothing = || t("Nothing found.").to_owned();
        let said = match &mut self.view {
            View::List => None,
            View::Finding(f) => (f.of.is_some() && f.found.is_empty()).then(nothing),
            View::Browse(b) => {
                if let Some(s) = &b.streams {
                    if s.list.is_empty() && s.left_out > 0 {
                        Some(crate::i18n::tn(
                            s.left_out as u64,
                            // i18n: Addons: torrent streams with an unreadable or missing infoHash were skipped
                            "{n} unreadable torrent stream was skipped.",
                            "{n} unreadable torrent streams were skipped.",
                        ))
                    } else {
                        // i18n: Addons: the addons asked gave no stream for the film or episode
                        (s.list.is_empty() && s.hidden == 0)
                            .then(|| t("No streams were found for it.").to_owned())
                    }
                } else if let Some(o) = &mut b.open {
                    let e = o.entry.clone();
                    let one = e.filter(|e| !["channel", "series"].contains(&e.kind.as_str()));
                    if let Some(e) = &one {
                        if o.videos.is_empty() {
                            o.videos.push(addons::itself(e));
                        }
                        o.place.chosen.get_or_insert(0);
                        straight_on = o.videos.len() == 1 && o.videos[0].page.is_none();
                    }
                    // i18n: Addons: a series or a channel, and no addon lists what is in it; Cinemeta is an addon's name
                    o.videos.is_empty().then(|| {
                        t("No addon here lists its videos. For films and series, add Cinemeta: v3-cinemeta.strem.io")
                            .to_owned()
                    })
                } else if let Some(i) = &b.info {
                    i.meta.is_none().then(nothing)
                } else {
                    b.got.values().all(Vec::is_empty).then(nothing)
                }
            }
        };
        let mut all: Vec<String> = said.into_iter().collect();
        all.append(&mut self.failed);
        if !all.is_empty() {
            self.note = all.join("  ");
        }
        if straight_on {
            self.ask_streams();
        }
    }

    /// An addon of the list, read again.
    fn refreshed(&mut self, base: &str, res: Result<Vec<u8>, String>) {
        let read = res.and_then(|b| addons::read(base, &String::from_utf8_lossy(&b)));
        let new = match read {
            Ok(a) => a,
            Err(e) => {
                tracing::warn!("addons: one isn't read again, kept as it was: {e}");
                return;
            }
        };
        if let Some(a) = self.addons.iter_mut().find(|a| a.url == base) {
            let new = Addon {
                off: a.off,
                private: a.private || new.private,
                ..new
            };
            if *a != new {
                *a = new;
                self.keep();
                if !self.board.rows.is_empty() {
                    self.lay_rows();
                }
            }
        }
    }

    fn ask_titles(&mut self) {
        let turn = self.fresh();
        self.note.clear();
        let View::Finding(f) = &mut self.view else {
            return;
        };
        f.of = None;
        f.titles.clear();
        f.found.clear();
        f.place = Place::default();
        if f.title.trim().is_empty() {
            return;
        }
        let c = addons::Catalog {
            kind: if f.series { "series" } else { "movie" }.to_owned(),
            id: "top".to_owned(),
            ..addons::Catalog::default()
        };
        let url = addons::catalog_url(addons::TITLES, &c, &f.title, "", 0);
        self.ask(Want::Titles(turn), url, Some(addonnet::CATALOG));
    }

    fn ask_subtitles(&mut self) {
        let View::Finding(f) = &mut self.view else {
            return;
        };
        let Some(title) = f.place.chosen.and_then(|i| f.titles.get(i)).cloned() else {
            return;
        };
        let episode = if f.series {
            let n = |s: &str| s.trim().parse::<u32>().ok();
            let Some(e) = n(&f.season).zip(n(&f.episode)) else {
                // i18n: Addons: Find subtitles for a series without its season and episode
                self.note = t("Type the season and the episode.").to_owned();
                return;
            };
            Some(e)
        } else {
            None
        };
        f.of = Some(title.clone());
        f.found.clear();
        f.look = None;
        f.lang = 0;
        f.place = Place::default();
        let video = f.video.clone();
        let turn = self.fresh();
        self.note.clear();
        let id = match episode {
            Some((s, e)) => format!("{}:{s}:{e}", title.id),
            None => title.id.clone(),
        };
        let from = self.having("subtitles", &title.kind, &id, "");
        if from.is_empty() {
            self.note =
                t("Add an addon that has subtitles first (Back, then paste its link).").to_owned();
        }
        self.listing = !from.is_empty();
        for (n, url) in from {
            self.waiting += 1;
            self.asks.push(Ask {
                want: Want::Subtitles(turn, n),
                url,
                keep: None,
                file: Some(video.clone()),
            });
        }
    }

    /// The subtitles listed: those of the language chosen.
    fn listed(f: &Finding) -> Vec<(Subtitle, String)> {
        let all = languages(&f.found);
        let lang = f.lang.checked_sub(1).and_then(|n| all.get(n));
        f.found
            .iter()
            .filter(|(s, _)| lang.is_none_or(|l| *l == language_name(&s.lang)))
            .cloned()
            .collect()
    }

    /// The subtitle chosen beside a video that is here.
    fn chosen_subtitle(f: &Finding) -> Option<Subtitle> {
        let at = f.place.chosen?;
        Self::listed(f).into_iter().nth(at).map(|(s, _)| s)
    }

    fn save_chosen(&mut self) {
        let View::Finding(f) = &self.view else {
            return;
        };
        if let Some(s) = Self::chosen_subtitle(f) {
            let url = s.url.clone();
            self.note.clear();
            self.ask(Want::File(self.turn, s), url, None);
        }
    }

    fn look_at(&mut self, s: Subtitle) {
        let url = s.url.clone();
        self.note.clear();
        self.ask(Want::Look(self.turn, s), url, None);
    }

    /// An answer the app fetched, or why it couldn't.
    pub fn came(&mut self, want: Want, res: Result<Vec<u8>, String>) {
        let (turn, from) = match &want {
            Want::Performer(name) => {
                let at = res.ok().and_then(|b| {
                    let said = String::from_utf8_lossy(&b);
                    addons::performer_photo(&said, name)
                });
                match at {
                    Some(at) => _ = self.photos.insert(name.clone(), Some(at)),
                    None => self.asks.push(imdb_ask(name)),
                }
                return;
            }
            Want::Key => {
                self.note = match res {
                    // i18n: Addons: ThePornDB (a site) accepted the user's key
                    Ok(_) => t("ThePornDB takes this key.").to_owned(),
                    // i18n: Addons: ThePornDB (a site) didn't accept the user's key, or didn't answer
                    Err(e) => crate::i18n::fmt(
                        t("This key can't be used. ThePornDB: {why}"),
                        &[("why", &e)],
                    ),
                };
                return;
            }
            Want::Photo(name, searched) => {
                if res.is_err() {
                    self.unanswered.get_or_insert_with(Instant::now);
                }
                let at = res.ok().and_then(|b| {
                    let said = String::from_utf8_lossy(&b);
                    if *searched {
                        addons::photo_found(&said, name)
                    } else {
                        addons::imdb_picture(&said, name)
                    }
                });
                if at.is_none() && !searched && !addons::is_imdb(name) {
                    self.asks.push(Ask {
                        want: Want::Photo(name.clone(), true),
                        url: addons::person_search_url(name),
                        keep: Some(addonnet::META),
                        file: None,
                    });
                } else {
                    self.photos.insert(name.clone(), at);
                }
                return;
            }
            // Without an answer, those the addons named are all there is.
            Want::Cast(id) => {
                let all = res.and_then(|b| addons::cast_of(&String::from_utf8_lossy(&b)));
                if let Ok(all) = &all
                    && !addons::is_imdb(id)
                {
                    self.performers.extend(all.iter().map(|c| c.name.clone()));
                }
                if let (View::Browse(b), Ok(all)) = (&mut self.view, all)
                    && b.cast_came(id, all)
                {
                    self.note.clear();
                }
                return;
            }
            Want::Refresh(base) => {
                let base = base.clone();
                return self.refreshed(&base, res);
            }
            Want::Row(key) => {
                if let Some(row) = self.board.rows.iter_mut().find(|r| r.key() == *key) {
                    row.came(res);
                }
                return;
            }
            // Of the same title whatever is shown now; without an answer its row says less.
            Want::About(id) => {
                let said = res.map(|b| addons::entry_of(&String::from_utf8_lossy(&b)));
                if let Ok(Ok(more)) = &said
                    && more.picture.is_some()
                    && let Some(w) = self.watched.iter_mut().find(|w| w.entry.id == *id)
                    && w.entry.picture.is_none()
                {
                    w.entry.picture.clone_from(&more.picture);
                    addons::save_watched(&self.watched);
                    self.lay_rows();
                }
                if let (View::Browse(b), Ok(Ok(more))) = (&mut self.view, said) {
                    let all = b.got.values_mut().flatten();
                    for e in all.filter(|e| e.id == *id) {
                        e.genres.clone_from(&more.genres);
                        e.rating.clone_from(&more.rating);
                        e.cast.clone_from(&more.cast);
                        if e.about.is_empty() {
                            e.about.clone_from(&more.about);
                        }
                        e.picture = e.picture.take().or_else(|| more.picture.clone());
                    }
                    b.list();
                }
                return;
            }
            Want::Page | Want::Manifest(_) | Want::Picture => (None, None),
            Want::MalFind(n) | Want::Mal(n) | Want::MalCast(n) => (Some(*n), Some(MAL)),
            Want::Titles(n) | Want::File(n, _) | Want::Look(n, _) => (Some(*n), None),
            Want::Entries(n, at, _)
            | Want::Info(n, at)
            | Want::Meta(n, at, _)
            | Want::Streams(n, at)
            | Want::Subtitles(n, at) => (Some(*n), Some(*at)),
        };
        if turn.is_some_and(|n| n != self.turn) {
            return;
        }
        self.waiting = self.waiting.saturating_sub(1);
        let info = matches!(
            want,
            Want::Info(..) | Want::MalFind(_) | Want::Mal(_) | Want::MalCast(_)
        );
        if let Err(e) = res.and_then(|body| self.take(want, &body)) {
            // More can be asked for again.
            if let View::Browse(b) = &mut self.view {
                b.end = false;
            }
            match from.and_then(|n| self.addons.get(n)) {
                Some(a) => self.failed.push(format!("{}: {e}", a.name)),
                None if from == Some(MAL) => self.failed.push(format!("MyAnimeList: {e}")),
                None => self.note = e,
            }
        }
        if self.waiting == 0 && self.listing && !self.ask_mal() {
            self.settled();
        }
        if self.waiting == 0 && info {
            self.ask_cast();
        }
    }

    /// Everyone who is in the title of the information shown, when the addons named few. Not
    /// waited for: those named are there to click meanwhile.
    fn ask_cast(&mut self) {
        let View::Browse(b) = &self.view else { return };
        let Some(i) = &b.info else { return };
        let named = i.meta.as_ref().map_or(0, |m| m.cast.len());
        let e = &i.entry;
        // An addon for adults that names nobody: its titles often do.
        let in_title = || {
            let mut all = self.addons.iter();
            let unnamed = named == 0 && !b.mal_asked;
            let theirs = unnamed && all.any(|a| a.for_adults() && a.has("meta", &e.kind, &e.id));
            theirs.then(|| addons::named_url(&e.name)).flatten()
        };
        if named <= FEW_ACTORS
            && let Some(url) = addons::cast_url(&e.id).or_else(in_title)
        {
            self.asks.push(Ask {
                want: Want::Cast(i.entry.id.clone()),
                url,
                keep: Some(addonnet::META),
                file: None,
            });
        }
    }

    fn take(&mut self, want: Want, body: &[u8]) -> Result<(), String> {
        let said = String::from_utf8_lossy(body);
        let said = said.as_ref();
        match want {
            Want::Picture
            | Want::Photo(..)
            | Want::Performer(_)
            | Want::Key
            | Want::Cast(_)
            | Want::Refresh(_)
            | Want::About(_)
            | Want::Row(_) => {}
            Want::Page => match addons::link_on_page(said) {
                Some(base) => self.ask_link(Link::Addon(base)),
                // i18n: Addons: the page given doesn't name its addon's address
                None => return Err(t("That page doesn't give the addon's link.").to_owned()),
            },
            Want::Manifest(base) => {
                let mut a = addons::read(&base, said).map_err(|e| {
                    let shown = if addons::looks_private(&base) || self.private_link {
                        addons::redact_url(&base)
                    } else {
                        base.trim_start_matches("https://").to_owned()
                    };
                    format!("{shown}: {e}")
                })?;
                if self.private_link {
                    a.private = true;
                }
                self.offered.retain(|b| b.url != a.url);
                self.offered.push(a);
            }
            Want::Entries(_, n, genre) => {
                let new = if n == MAL {
                    addons::mal_entries(said)
                } else {
                    addons::entries(said)?
                };
                if let View::Browse(b) = &mut self.view {
                    let here = |e: &Entry| b.got.values().flatten().any(|o| o.id == e.id);
                    if !new.iter().all(here) {
                        b.end = false;
                    }
                    b.got.entry((n, genre)).or_default().extend(new);
                    b.list();
                }
                self.ask_about();
            }
            Want::Info(_, n) => {
                let Some((url, name)) = source(&self.addons, n) else {
                    return Ok(());
                };
                let adult = self.addons.get(n).is_some_and(addons::Addon::for_adults);
                if let View::Browse(b) = &mut self.view
                    && let Some(i) = &mut b.info
                {
                    let got = addons::meta(said, url, name, &i.entry)?;
                    // One of a film's number is an ordinary film, whoever else lists it.
                    if adult && !addons::is_imdb(&i.entry.id) {
                        let named = got.cast.iter().map(|c| c.name.clone());
                        self.performers.extend(named);
                    }
                    let more = addons::entry_of(said)?;
                    i.add(&more, got);
                    let id = i.entry.id.clone();
                    b.pictured(&id, &more.picture);
                }
            }
            Want::MalFind(_) => {
                let View::Browse(b) = &self.view else {
                    return Ok(());
                };
                let open = b.open.as_ref().and_then(|o| o.entry.as_ref());
                if let Some(e) = open.or(b.info.as_ref().map(|i| &i.entry))
                    && let Some(id) = addons::mal_found(said, e)?
                {
                    self.ask_mal_page(id);
                }
            }
            Want::Mal(_) => {
                let View::Browse(b) = &mut self.view else {
                    return Ok(());
                };
                if let Some(o) = &mut b.open {
                    let Some(e) = &o.entry else { return Ok(()) };
                    let (_, got) = addons::mal_info(said, e)?;
                    if o.videos.is_empty() {
                        (o.videos, o.about) = (got.videos, got.about);
                    }
                } else if let Some(i) = &mut b.info {
                    let (more, got) = addons::mal_info(said, &i.entry)?;
                    // Its own score and genres, not another site's.
                    if !more.rating.is_empty() {
                        i.entry.rating.clone_from(&more.rating);
                    }
                    if !more.genres.is_empty() {
                        i.entry.genres.clone_from(&more.genres);
                    }
                    i.add(&more, got);
                    let id = i.entry.id.clone();
                    b.pictured(&id, &more.picture);
                }
            }
            Want::MalCast(_) => {
                if let View::Browse(b) = &mut self.view
                    && let Some(id) = b.info.as_ref().map(|i| i.entry.id.clone())
                {
                    b.cast_came(&id, addons::mal_cast(said));
                }
            }
            Want::Meta(_, n, own) => {
                let Some((url, name)) = source(&self.addons, n) else {
                    return Ok(());
                };
                if let View::Browse(b) = &mut self.view
                    && let Some(o) = &mut b.open
                    && let Some(e) = &mut o.entry
                {
                    let got = addons::meta(said, url, name, e)?;
                    let poster = addons::entry_of(said)?.picture;
                    e.picture = e.picture.take().or_else(|| poster.clone());
                    let id = e.id.clone();
                    let rank = if own { 0 } else { n.saturating_add(1) };
                    // Not in place of one the user is choosing from.
                    let better = o.rank.is_none_or(|r| rank < r) && o.place.chosen.is_none();
                    if better && !got.videos.is_empty() {
                        o.rank = Some(rank);
                        o.videos = got.videos;
                        if !got.about.is_empty() {
                            o.about = got.about;
                        }
                    }
                    b.pictured(&id, &poster);
                }
            }
            Want::Streams(_, n) => {
                let Some(a) = self.addons.get(n) else {
                    return Ok(());
                };
                if let View::Browse(b) = &mut self.view
                    && let Some(s) = &mut b.streams
                {
                    let got = addonstreams::read(said, &a.url, &a.name, &s.kind, &s.title)?;
                    s.left_out += got.left_out;
                    s.got.insert(n, got.streams);
                    s.rank();
                }
            }
            Want::Titles(_) => {
                let got = addons::entries(said)?;
                if got.is_empty() {
                    // i18n: Addons: a catalogue or a search that gave nothing
                    return Err(t("Nothing found.").to_owned());
                }
                if let View::Finding(f) = &mut self.view {
                    f.titles = got;
                    f.place.chosen = Some(0);
                }
            }
            Want::Subtitles(_, n) => {
                let Some(a) = self.addons.get(n) else {
                    return Ok(());
                };
                let got = addons::subtitles(said, &a.url)?;
                let got = got.into_iter().map(|s| (s, a.name.clone()));
                match &mut self.view {
                    View::Browse(b) => {
                        if let Some(s) = &mut b.streams {
                            s.found.extend(got);
                            s.rank_subtitles();
                        }
                    }
                    View::Finding(f) => {
                        // The row chosen stays the same one as another addon's come in.
                        let was = Self::chosen_subtitle(f);
                        let lang = f
                            .lang
                            .checked_sub(1)
                            .map(|n| languages(&f.found)[n].clone());
                        f.found.extend(got);
                        let file = f.video.file_name().unwrap_or_default().to_string_lossy();
                        addons::ranked_subtitles(&mut f.found, &file);
                        let all = languages(&f.found);
                        f.lang = lang
                            .and_then(|l| all.iter().position(|x| *x == l))
                            .map_or(0, |n| n + 1);
                        f.place.chosen =
                            was.and_then(|w| Self::listed(f).iter().position(|(s, _)| *s == w));
                    }
                    View::List => {}
                }
            }
            Want::File(_, sub) => {
                if let View::Finding(f) = &self.view {
                    let to = addons::save_subtitle(&f.video, &sub, body)?;
                    let name = to.file_name().map(|n| n.to_string_lossy().into_owned());
                    // i18n: Addons: a subtitle was saved ("Saved: Film.eng.srt")
                    self.note = format!("{}: {}", t("Saved"), name.unwrap_or_default());
                }
            }
            Want::Look(_, sub) => {
                let lines = first_lines(&addons::read_subtitle(&sub, body)?);
                match &mut self.view {
                    View::Browse(b) => {
                        if let Some(s) = &mut b.streams {
                            s.look = Some((sub, lines));
                        }
                    }
                    View::Finding(f) => f.look = Some((sub, lines)),
                    View::List => {}
                }
            }
        }
        Ok(())
    }

    pub fn picture_came(&mut self, url: String, res: Result<egui::ColorImage, String>) {
        let p = match res {
            Ok(img) => Picture::Came(img),
            Err(e) => {
                tracing::debug!(host = addonnet::host(&url), "addons: no picture: {e}");
                let times = match self.pictures.get(&url) {
                    Some(Picture::None(_, times)) => times + 1,
                    _ => 0,
                };
                Picture::None(Instant::now() + AGAIN * 2u32.pow(times.min(4)), times)
            }
        };
        self.pictures.insert(url, p);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Act> {
        if let Some(file) = winui::picked(ctx, "addons-file") {
            self.add_file(&file);
        }
        // Who had no answer is looked for again.
        if self.unanswered.is_some_and(|at| at.elapsed() > 4 * AGAIN) {
            self.unanswered = None;
            self.photos.retain(|_, at| at.is_some());
        }
        let missing = |p: &Picture| matches!(p, Picture::None(..));
        if self.unanswered.is_some() || self.pictures.values().any(missing) {
            ctx.request_repaint_after(AGAIN);
        }
        // Nothing of the entry opened from the Board is open anymore.
        if let View::Browse(b) = &mut self.view
            && b.direct
            && b.open.is_none()
            && b.info.is_none()
        {
            let behind = b.behind.take();
            self.go(behind.map_or(View::List, View::Browse));
        }
        let colors = *crate::theme::colors();
        sizable_window(
            ctx,
            "addons",
            // i18n: the Addons window's title
            "Addons",
            [W, H],
            START,
            true,
            colors.window,
            |ui, o, size| {
                self.size = size;
                let [w, h] = size;
                let out = match &self.view {
                    View::Browse(b) if b.on_board() && self.board.edit.is_some() => {
                        self.show_rows(ui, o)
                    }
                    View::Browse(b) if b.on_board() => self.show_board(ui, o),
                    View::List => self.show_list(ui, o),
                    View::Browse(b) if b.streams.is_some() => self.show_streams(ui, o),
                    View::Browse(b) if b.open.is_some() => self.show_videos(ui, o),
                    View::Browse(b) if b.info.is_some() => self.show_info(ui, o),
                    View::Browse(_) => self.show_entries(ui, o),
                    View::Finding(_) => self.show_finding(ui, o),
                };
                let said = if self.waiting > 0 {
                    // i18n: Addons: an addon's server is being asked
                    format!("{}...", t("Asking the addon"))
                } else {
                    let all = [self.note.clone(), self.hidden_said()];
                    let all: Vec<String> = all.into_iter().filter(|s| !s.is_empty()).collect();
                    all.join("  ")
                };
                let at = r(o, 12.0, h - 52.0, w - 24.0, 16.0);
                winui::readable_live(ui, at, "addons-note", &said);
                let p = ui.painter();
                let said = winui::ellipsize(p, &winui::tahoma(), &said, w - 24.0);
                winui::text(p, o.x + 12.0, o.y + h - 44.0, &said, colors.muted);
                let close = bottom_button(ui, o, h, w - 92.0, 80.0, "Close", true);
                if close || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                out
            },
        )
    }

    /// How many torrents the streams' list leaves out, in words; empty for none.
    fn hidden_said(&self) -> String {
        match &self.view {
            View::Browse(b) => match &b.streams {
                Some(s) if s.hidden > 0 => crate::i18n::tn(
                    s.hidden as u64,
                    // i18n: Addons: torrent streams that nobody shares now are left out of the list ("Hide 0 peers" is ticked)
                    "{n} torrent with 0 peers is hidden.",
                    "{n} torrents with 0 peers are hidden.",
                ),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }

    /// Under the list, with an addon for adults in it: the key their performers' photos need.
    fn show_key(&mut self, ui: &mut Ui, o: Pos2) {
        let [w, h] = self.size;
        let y = h - 98.0;
        let rc = r(o, 130.0, y, 260.0, 22.0);
        // i18n: Addons: the label of the box for the user's own key of the site ThePornDB
        label(ui, o, rc, "ThePornDB key:");
        let edit = winui::edit(ui, rc, &mut self.key_typed, true, true);
        let typed = self.key_typed.trim().to_owned();
        let changed = typed != self.key;
        let kind = if changed {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        let save = winui::button(ui, r(o, 398.0, y, 70.0, 22.0), "Save", kind, false, None);
        let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let said = winui::ellipsize(
            ui.painter(),
            &winui::tahoma(),
            // i18n: Addons: beside the box for the user's own key of the site ThePornDB
            t("For photos of adult addons' actors"),
            w - 490.0,
        );
        let muted = crate::theme::colors().muted;
        winui::text(ui.painter(), o.x + 478.0, o.y + y + 12.0, &said, muted);
        if changed && (save.clicked() || enter) {
            addons::save_key(&typed);
            self.key = typed;
            self.note.clear();
            // Those not found without it are looked for again.
            self.photos.retain(|_, at| at.is_some());
            if !self.key.is_empty() {
                self.asks.push(Ask {
                    want: Want::Key,
                    url: addons::performer_url("a"),
                    keep: None,
                    file: None,
                });
            }
        }
    }

    fn show_list(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let [w, h] = self.size;
        let rc = r(o, 60.0, 14.0, w - 60.0 - 100.0 - 12.0, 22.0);
        // i18n: Addons: the label of the box an addon's link is pasted in
        label(ui, o, rc, "Link:");
        let edit = winui::edit(ui, rc, &mut self.link, true, self.private_link);
        if self.link != self.link_last {
            self.link_last.clone_from(&self.link);
            if let Ok(Link::Addon(base)) = addons::link(&self.link) {
                self.private_link = addons::looks_private(&base);
            }
        }
        // i18n: Addons: the button that adds the addon whose link is in the box
        let add = winui::button(
            ui,
            r(o, w - 92.0, 14.0, 80.0, 22.0),
            "Add",
            ButtonKind::Default,
            true,
            None,
        )
        .clicked();
        let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let _ = winui::checkbox(
            ui,
            egui::pos2(o.x + 60.0, o.y + 42.0),
            &mut self.private_link,
            // i18n: Addons: hides a private/configured addon link in the box and seals it on disk
            "Private",
            true,
        );
        winui::text(
            ui.painter(),
            o.x + 146.0,
            o.y + 54.0,
            // i18n: Addons: what may be pasted as an addon's link
            t("The addon's link, or its page on stremio-addons.net. Add only addons you trust."),
            colors.muted,
        );
        if (add || enter) && !self.link.trim().is_empty() {
            self.add_typed();
        }
        let offering = !self.offered.is_empty();
        let keyed = !offering && self.addons.iter().any(|a| a.for_adults() && !a.off);
        let low = if keyed { 30.0 } else { 0.0 };
        let area = r(o, 12.0, 66.0, w - 24.0, h - 140.0 - low);
        if keyed {
            self.show_key(ui, o);
        }
        let shown = if offering {
            &self.offered
        } else {
            &self.addons
        };
        let rows: Vec<(String, String)> = shown
            .iter()
            .map(|a| {
                let about = a.about.lines().next().unwrap_or_default();
                let name = format!("{} {}", a.name, a.version);
                let name = if about.is_empty() || !offering {
                    name.trim_end().to_owned()
                } else {
                    format!("{name} - {about}")
                };
                (name, uses(a))
            })
            .collect();
        // i18n: Addons: the list before any addon was added
        let empty = t("No addons yet. Paste an addon's link above and press Add.");
        let opened = if offering {
            rows_in(
                ui,
                area,
                "addons-offered",
                &rows,
                &mut Place::default(),
                empty,
            )
        } else {
            rows_in(ui, area, "addons-list", &rows, &mut self.place, empty)
        };
        if offering {
            // i18n: Addons: asked before the addons read from a link or a file are added
            let said = t("Add what is listed here?");
            winui::text(ui.painter(), o.x + 12.0, o.y + h - 62.0, said, colors.text);
            // i18n: Addons: agrees to add the addons listed
            if bottom_button(ui, o, h, 12.0, 120.0, "Add these", true) {
                self.accept();
                self.link.clear();
                self.link_last.clear();
                self.private_link = false;
            } else if bottom_button(ui, o, h, 140.0, 80.0, "Cancel", true) {
                self.offered.clear();
            }
            return Outcome::Open;
        }
        let chosen = self.place.chosen.and_then(|i| self.addons.get(i)).cloned();
        let can_open = chosen
            .as_ref()
            .is_some_and(|a| !a.off && (!a.catalogs.is_empty() || a.gives("stream")));
        // i18n: Addons: opens the chosen addon's channels or titles
        let open = bottom_button(ui, o, h, 12.0, 80.0, "Open", can_open);
        let off = chosen.as_ref().is_some_and(|a| a.off);
        // i18n: Addons: turns the chosen addon on or off (off: kept, not used)
        let name = if off { "Turn on" } else { "Turn off" };
        let turn = bottom_button(ui, o, h, 98.0, 84.0, name, chosen.is_some());
        let remove = bottom_button(ui, o, h, 188.0, 80.0, "Remove", chosen.is_some());
        let at = self.place.chosen.filter(|_| chosen.is_some());
        let last = self.addons.len().saturating_sub(1);
        // i18n: Addons: moves the chosen addon up in the list: what it has comes before the others'
        let up = bottom_button(ui, o, h, 284.0, 60.0, "Up", at.is_some_and(|i| i > 0));
        // i18n: Addons: moves the chosen addon down in the list
        let down = bottom_button(ui, o, h, 350.0, 60.0, "Down", at.is_some_and(|i| i < last));
        // i18n: Addons: adds the addons a file lists
        let file = bottom_button(ui, o, h, 426.0, 140.0, "Add from a file...", true);
        // i18n: Addons: opens the rows of posters of what every addon has, where they are searched too
        let all = bottom_button(
            ui,
            o,
            h,
            572.0,
            120.0,
            "Board",
            self.addons.iter().any(|a| !a.off),
        );
        if open || opened {
            self.open_addon();
        } else if all {
            self.open_board();
        } else if turn && let Some(a) = at.and_then(|i| self.addons.get_mut(i)) {
            a.off = !a.off;
            self.keep();
        } else if remove && let Some(i) = at {
            self.place.chosen = None;
            self.addons.remove(i);
            self.keep();
        } else if (up || down)
            && let Some(i) = at
        {
            let to = if up { i - 1 } else { i + 1 };
            self.addons.swap(i, to);
            self.place.chosen = Some(to);
            self.keep();
        } else if file {
            winui::start_pick(ui.ctx(), "addons-file", || {
                // i18n: the title of the system's window that chooses a file of addons
                winui::file_dialog("Add addons from a file")
                    // i18n: Addons: the kinds of file that can be chosen
                    .add_filter(crate::i18n::t("List of addons"), &["json", "txt"])
                    .pick_file()
            });
        }
        Outcome::Open
    }

    /// The search box, the genres, the way to the addons, and the types under them: the same on
    /// the Board and over what a search of every addon found. Whether what is listed is to be
    /// asked for, and whether the addons' list is wanted.
    fn top_bar(&mut self, ui: &mut Ui, o: Pos2) -> (bool, bool) {
        let colors = *crate::theme::colors();
        let w = self.size[0];
        let View::Browse(b) = &mut self.view else {
            return (false, false);
        };
        let rc = r(o, 12.0, 14.0, w - 364.0, 22.0);
        let edit = winui::edit(ui, rc, &mut b.search, true, false);
        // i18n: Addons: the search box over the rows of posters, while it is empty
        let hint = t("Search every addon");
        winui::name(&edit, hint);
        if b.search.is_empty() && !edit.has_focus() {
            let y = winui::label_beside(rc);
            winui::text(ui.painter(), o.x + 18.0, y, hint, colors.muted);
        }
        let go = r(o, w - 344.0, 14.0, 76.0, 22.0);
        let go = winui::button(ui, go, "Search", ButtonKind::Default, true, None).clicked();
        let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let mut asked = go || enter;
        // Searched for by itself once the typing rests.
        let now = ui.input(|i| i.time);
        if edit.changed() {
            self.typed = Some(now);
        }
        if asked {
            self.typed = None;
        } else if let Some(at) = self.typed {
            if now - at >= REST {
                self.typed = None;
                let s = b.search.trim();
                let long = s.is_empty() || s.chars().count() >= LETTERS;
                // A number opens its title: only once it is typed whole.
                asked = long && s != b.asked && addons::parse_direct_id(s).is_none();
            } else {
                let left = Duration::from_secs_f64(REST - (now - at));
                ui.ctx().request_repaint_after(left);
            }
        }
        let rc = r(o, w - 260.0, 14.0, 140.0, 22.0);
        asked |= genres_combo(ui, rc, b);
        // i18n: Addons: over the rows of posters: opens the list of addons, to add or turn them off
        let list = winui::button(
            ui,
            r(o, w - 112.0, 14.0, 100.0, 22.0),
            "Addons...",
            ButtonKind::Normal,
            true,
            None,
        );

        // The type of every one of them is the last.
        let all = b.addon.catalogs.len();
        let order = (all.saturating_sub(1)..all).chain(0..all.saturating_sub(1));
        let mut x = 12.0;
        for n in order {
            let kind = &b.addon.catalogs[n].kind;
            let name = if kind.is_empty() {
                // i18n: Addons: films, series and everything else, not one type
                t("All").to_owned()
            } else {
                type_name(kind)
            };
            let wide = winui::text_width(ui.painter(), &name).ceil() + 26.0;
            if x + wide > w - 12.0 {
                break;
            }
            let rc = r(o, x, 46.0, wide, 24.0);
            x += wide + 6.0;
            let resp = ui.interact(rc, egui::Id::unique(("addons-kind", n)), Sense::click());
            let on = b.catalog == n;
            winui::expose(&resp, egui::Role::RadioButton, &name, true, Some(on));
            let (face, ink) = match (on, resp.hovered()) {
                (true, false) => (colors.button_accent, colors.button_accent_text),
                (true, true) => (colors.button_accent_hot, colors.button_accent_text),
                (false, true) => (colors.button_hot, colors.button_text),
                (false, false) => (colors.button, colors.button_text),
            };
            let p = ui.painter();
            p.rect_filled(rc, 12.0, face);
            if !on {
                let line = Stroke::new(1.0, colors.button_border);
                p.rect_stroke(rc, 12.0, line, egui::StrokeKind::Inside);
            }
            p.text(
                rc.center(),
                Align2::CENTER_CENTER,
                name,
                winui::tahoma(),
                ink,
            );
            if resp.has_focus() {
                winui::focus_ring_round(p, rc, 12.0);
            }
            if resp.clicked() && !on {
                let rows = b.on_board();
                b.catalog = n;
                let of = &b.addon.catalogs[n].genres;
                b.genres.retain(|g| of.contains(g));
                asked |= !rows;
                self.board.scroll = Glide::default();
            }
        }
        (asked, list.clicked())
    }

    /// Rows of posters to scroll through: what was played last, then every addon's catalogues.
    /// What is in one is asked for as it comes into sight.
    fn show_board(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let [w, h] = self.size;
        let (asked, list) = self.top_bar(ui, o);
        let kind = match &self.view {
            View::Browse(b) => b.addon.catalogs.get(b.catalog).map(|c| c.kind.clone()),
            _ => None,
        };
        let kind = kind.unwrap_or_default();
        let of_kind = |k: &str| kind.is_empty() || kind == k;

        let area = r(o, 0.0, UNDER_BAR, w, h - UNDER_BAR - 58.0);
        let window = ui.clip_rect();
        ui.set_clip_rect(area);
        let mut board = std::mem::take(&mut self.board);
        let shown = board.rows.iter().filter(|x| x.on(&kind)).count();
        let total = shown as f32 * BOARD_ROW_H;
        if ui.rect_contains_pointer(area) {
            board.scroll.by(-ui.input(|i| i.smooth_scroll_delta.y));
        }
        let at = board.scroll.step(ui.ctx(), total - area.height());
        // What Tab goes to comes into sight.
        let mut seen = None;
        let mut done: Option<(Press, Entry, String, bool)> = None;
        let mut whole = None;
        let mut y = UNDER_BAR - at;
        let near = |y: f32| y < h + BOARD_ROW_H && y + BOARD_ROW_H > UNDER_BAR;

        let titles: Vec<String> = board.rows.iter().map(|x| x.title.clone()).collect();
        for (n, row) in board.rows.iter_mut().enumerate() {
            if !row.on(&kind) {
                continue;
            }
            if near(y) {
                if row.entries.is_empty() {
                    row.ask(&mut self.asks);
                }
                // The addon's name tells two of one title apart.
                let twice = titles.iter().filter(|x| **x == row.title).count() > 1;
                let by = if twice { row.by.as_str() } else { "" };
                let head = egui::pos2(o.x, o.y + y);
                let played = row.is_watched();
                let of_it = row.entries.iter().filter(|e| of_kind(&e.kind));
                let some: Vec<Entry> = of_it.filter(|_| played).cloned().collect();
                let all = if played { &some } else { &row.entries };
                let most = strip_length(all.len()) - (w - 24.0 - BAR);
                let title = (row.title.as_str(), by);
                match row_head(ui, head, w, title, &mut row.scroll, most, !played) {
                    Some(Head::All) => whole = Some(n),
                    Some(Head::Menu(at)) => board.menu = Some((row.name(), at)),
                    None => {}
                }
                let key = row.key();
                if row.entries.is_empty() {
                    if row.failed {
                        // i18n: Addons: a row of posters: the addon's server didn't answer
                        let said = t("This list couldn't be loaded.");
                        let at = o.y + y + HEAD_H + 40.0;
                        winui::text(ui.painter(), o.x + 12.0, at, said, colors.muted);
                        let rc = r(o, 12.0, y + HEAD_H + 54.0, 100.0, 22.0);
                        let kind = ButtonKind::Normal;
                        if winui::button(ui, rc, "Try again", kind, true, None).clicked() {
                            row.failed = false;
                        }
                    } else {
                        let mut x = 12.0;
                        while x < w - BAR {
                            let at = r(o, x, y + HEAD_H, CARD_W, POSTER_H);
                            blank(ui.painter(), at, false);
                            x += CARD_W + GAP;
                        }
                    }
                } else {
                    let got = self.strip(ui, o, (y, &key), all, &mut row.scroll, played);
                    if got.1 {
                        seen = Some(y);
                    }
                    if let Some((press, n)) = got.0 {
                        done = Some((press, all[n].clone(), row.url.clone(), played));
                    }
                    // Two screens before its end.
                    if most - row.scroll.at < 2.0 * w {
                        row.ask(&mut self.asks);
                    }
                }
            }
            y += BOARD_ROW_H;
        }
        if let Some(y) = seen {
            let (top, end) = (y - UNDER_BAR, y + BOARD_ROW_H - (h - 58.0));
            if top < 0.0 || end > 0.0 {
                board.scroll.to = board.scroll.at + if top < 0.0 { top } else { end };
                ui.ctx().request_repaint();
            }
        }
        scroll_bar(ui, area, "addons-board", total, &mut board.scroll);
        ui.set_clip_rect(window);
        // i18n: Addons: under the rows of posters: opens the page that moves, adds and removes them
        if bottom_button(ui, o, h, 12.0, 120.0, "Edit Board...", true) {
            // One that was taken off is offered first.
            let mut of = board.rows.iter().filter(|x| x.offered());
            board.edit = Some(Edit {
                from: of.position(|x| x.hidden).unwrap_or(0),
                ..Edit::default()
            });
            ui.ctx().request_repaint();
        }
        self.board = board;

        self.row_menu(ui, &kind);
        let of = self.board.chosen.clone();
        let picked = self.card_menu(ui, of.as_ref().is_some_and(|(.., played)| *played));
        if list {
            self.go(View::List);
            return Outcome::Open;
        }
        if asked {
            self.ask_entries(false);
        } else if let Some(n) = whole {
            self.see_all(n);
        } else if let (Some(picked), Some((e, url, _))) = (picked, of) {
            match picked {
                Picked::Info => {
                    self.step_in(e, &url);
                    self.ask_info();
                }
                Picked::Videos => {
                    self.step_in(e, &url);
                    self.ask_videos();
                }
                Picked::Forget => {
                    self.watched.retain(|x| x.entry.id != e.id);
                    addons::save_watched(&self.watched);
                    self.lay_rows();
                }
            }
        } else if let Some((press, e, url, played)) = done {
            if press == Press::Open || press == Press::Play {
                self.card_at = ui.input(|i| i.time);
            }
            match press {
                Press::Choose => {}
                Press::Menu(at) => {
                    self.board.chosen = Some((e, url, played));
                    self.menu = Some(at);
                    ui.ctx().request_repaint();
                }
                Press::Open | Press::Play if played => self.go_on(&e.id),
                Press::Open | Press::Info => {
                    self.step_in(e, &url);
                    self.ask_info();
                }
                Press::Play => {
                    self.step_in(e, &url);
                    self.ask_videos();
                }
            }
        }
        Outcome::Open
    }

    /// The Board's rows by their titles, to drag into another order, take off or add to.
    fn show_rows(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let [w, h] = self.size;
        let mut edit = self.board.edit.take().unwrap_or_default();
        let rows = &self.board.rows;

        let from: Vec<&Row> = rows.iter().filter(|x| x.offered()).collect();
        let names: Vec<String> = from.iter().map(|x| x.said()).collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        edit.from = edit.from.min(from.len().saturating_sub(1));
        let rc = r(o, 60.0, 14.0, w - 60.0 - 292.0, 22.0);
        // i18n: Addons: the label of the list of what can be made a row of posters
        label(ui, o, rc, "Add:");
        if let Some(n) = winui::combo_light(ui, rc, &names, edit.from, true, "addons-add") {
            (edit.from, edit.genre) = (n, 0);
        }
        let mut add = None;
        if let Some(row) = from.get(edit.from) {
            let c = &row.catalog;
            // One that lists nothing without a genre has no row of all.
            let all = (!c.genre_only || c.genres.is_empty()).then(|| t("All genres"));
            let genres: Vec<&str> = all
                .into_iter()
                .chain(c.genres.iter().map(String::as_str))
                .collect();
            let rc = r(o, w - 284.0, 14.0, 170.0, 22.0);
            let some = genres.len() > 1;
            let id = "addons-add-genre";
            if let Some(n) = winui::combo_light(ui, rc, &genres, edit.genre, some, id) {
                edit.genre = n;
            }
            let rc = r(o, w - 106.0, 14.0, 94.0, 22.0);
            // i18n: Addons: makes the list chosen beside it a row of posters
            if winui::button(ui, rc, "Add row", ButtonKind::Default, true, None).clicked() {
                let one = all.is_none() || edit.genre > 0;
                let genre = genres.get(edit.genre).filter(|_| one);
                add = Some((row.name(), genre.map_or(String::new(), |g| (*g).to_owned())));
            }
        }
        // i18n: Addons: over the list of the rows of posters
        let said = t("Drag a row up or down to move it.");
        winui::text(ui.painter(), o.x + 12.0, o.y + 58.0, said, colors.muted);

        let on: Vec<(String, String)> = rows
            .iter()
            .filter(|x| !x.hidden)
            .map(|x| (x.name(), x.said()))
            .collect();
        let top = 68.0;
        let area = r(o, 12.0, top, w - 24.0, h - top - 58.0);
        let line = Stroke::new(1.0, colors.button_border);
        ui.painter()
            .rect_stroke(area, 0.0, line, egui::StrokeKind::Outside);
        let window = ui.clip_rect();
        ui.set_clip_rect(area);
        if ui.rect_contains_pointer(area) {
            edit.scroll.by(-ui.input(|i| i.smooth_scroll_delta.y));
        }
        let (hand, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        if edit.drag.is_some()
            && let Some(at) = hand
        {
            // Held at an edge, what is beyond it comes.
            let past =
                (at.y - area.bottom() + LINE_H).max(0.0) - (area.top() + LINE_H - at.y).max(0.0);
            edit.scroll.by(past.clamp(-LINE_H, LINE_H) * 0.3);
            ui.ctx().request_repaint();
        }
        let total = on.len() as f32 * LINE_H;
        let at = edit.scroll.step(ui.ctx(), total - area.height());
        let mut remove = None;
        for (n, (name, said)) in on.iter().enumerate() {
            let y = top + n as f32 * LINE_H - at;
            let rc = r(o, 12.0, y, w - 24.0 - BAR, LINE_H);
            let id = egui::Id::unique(("addons-line", name));
            let resp = ui.interact(rc, id, Sense::DRAG);
            winui::expose(&resp, egui::Role::Label, said, true, None);
            if resp.drag_started_by(egui::PointerButton::Primary) {
                edit.drag = Some(name.clone());
            }
            let held = edit.drag.as_ref() == Some(name);
            if held || (resp.hovered() && edit.drag.is_none()) {
                ui.painter().rect_filled(rc, 0.0, colors.button_hot);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            for (x, d) in [
                (0.0, -5.0),
                (0.0, 0.0),
                (0.0, 5.0),
                (5.0, -5.0),
                (5.0, 0.0),
                (5.0, 5.0),
            ] {
                let dot = r(o, 22.0 + x, y + LINE_H / 2.0 + d, 0.0, 0.0).min;
                ui.painter().circle_filled(dot, 1.2, colors.muted);
            }
            let said_short =
                winui::ellipsize(ui.painter(), &winui::tahoma(), said, w - 110.0 - BAR);
            winui::text(
                ui.painter(),
                o.x + 40.0,
                o.y + y + 19.0,
                &said_short,
                colors.text,
            );
            let rc = r(o, w - 12.0 - BAR - 32.0, y + 3.0, 24.0, 24.0);
            let id = egui::Id::unique(("addons-line-off", name));
            let (resp, ink) = round(ui, rc, id, &format!("{}: {said}", t("Remove")), true);
            for d in [-1.0, 1.0] {
                let ends = [-4.0, 4.0].map(|x| rc.center() + egui::vec2(x, x * d));
                ui.painter().line_segment(ends, Stroke::new(1.4, ink));
            }
            if resp.clicked() {
                remove = Some(name.clone());
            }
        }
        let mut dropped = None;
        if let (Some(name), Some(at_hand)) = (&edit.drag, hand) {
            let slot = ((at_hand.y - area.top() + at) / LINE_H).round();
            let slot = slot.clamp(0.0, on.len() as f32);
            if down {
                let y = (top + slot * LINE_H - at).clamp(top + 1.0, h - 59.0);
                let rc = r(o, 12.0, y - 1.0, w - 24.0 - BAR, 2.0);
                ui.painter().rect_filled(rc, 0.0, colors.button_accent);
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else {
                dropped = Some((name.clone(), slot as usize));
            }
        }
        if !down {
            edit.drag = None;
        }
        scroll_bar(ui, area, "addons-rows", total, &mut edit.scroll);
        ui.set_clip_rect(window);
        // i18n: Addons: back to the rows of posters, as they were arranged
        let done = bottom_button(ui, o, h, 12.0, 80.0, "Done", true);
        self.board.edit = (!done).then_some(edit);
        if let Some((name, genre)) = add {
            self.add_row(name, &genre);
            if let Some(edit) = &mut self.board.edit {
                edit.scroll.to = 0.0;
            }
        } else if let Some(name) = remove {
            self.arrange(&name, Arrange::Remove, "");
        } else if let Some((name, slot)) = dropped {
            self.drop_row(&name, slot);
        }
        if done {
            ui.ctx().request_repaint();
        }
        Outcome::Open
    }

    /// The cards of a row of the Board, `y` under the window's top: what was done to which, and
    /// whether one of them just got the keys.
    fn strip(
        &mut self,
        ui: &mut Ui,
        o: Pos2,
        (y, key): (f32, &str),
        all: &[Entry],
        scroll: &mut Glide,
        played: bool,
    ) -> (Option<(Press, usize)>, bool) {
        let w = self.size[0];
        let whole = ui.clip_rect();
        let room = r(o, 6.0, y + HEAD_H - 4.0, w - 12.0 - BAR, CARD_H + 8.0);
        ui.set_clip_rect(whole.intersect(room));
        let most = strip_length(all.len()) - (w - 24.0 - BAR);
        if ui.rect_contains_pointer(room) {
            // Shift and the wheel, a wheel that tilts, two fingers.
            scroll.by(-ui.input(|i| i.smooth_scroll_delta.x) * winui::fwd());
        }
        let at = scroll.step(ui.ctx(), most);
        let step = CARD_W + GAP;
        let first = (at / step) as usize;
        let count = (w / step) as usize + 2;
        let (mut done, mut seen) = (None, false);
        for (n, e) in all.iter().enumerate().skip(first).take(count) {
            let x = 12.0 + n as f32 * step - at;
            let card = Card {
                at: Rect::from_min_size(o + egui::vec2(x, y + HEAD_H), egui::vec2(CARD_W, CARD_H)),
                tex: self.poster_of(ui.ctx(), e),
                chosen: false,
                played: played.then(|| {
                    let of = self.watched.iter().find(|x| x.entry.id == e.id);
                    of.and_then(|x| x.part)
                }),
            };
            let (resp, press) = card.show(ui, egui::Id::unique(("addons-card", key, &e.id)), e);
            if resp.dragged_by(egui::PointerButton::Primary) {
                scroll.by(-resp.drag_delta().x * winui::fwd());
            }
            if resp.gained_focus() && ui.input(|i| !i.pointer.any_down()) {
                seen = true;
                let end = x + CARD_W + 12.0 + BAR - w;
                if x < 12.0 {
                    scroll.to = at + x - 12.0;
                } else if end > 0.0 {
                    scroll.to = at + end;
                }
            }
            if let Some(press) = press {
                done = Some((press, n));
            }
        }
        ui.set_clip_rect(whole);
        (done, seen)
    }

    fn poster_of(&mut self, ctx: &egui::Context, e: &Entry) -> Option<egui::TextureHandle> {
        let url = poster(&mut self.pictures, &mut self.photos, &mut self.asks, e)?;
        picture(ctx, &mut self.pictures, &mut self.asks, &url)
    }

    fn show_entries(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let [w, h] = self.size;
        let of_all = matches!(&self.view, View::Browse(b) if b.of_all());
        let (mut asked, mut list) = (false, false);
        if of_all {
            (asked, list) = self.top_bar(ui, o);
        }
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        let films = !b.actor.is_empty();
        if films {
            // i18n: Addons: above the films and series an actor is in; {name} = the actor
            let said = t("Filmography: {name}");
            let said = crate::i18n::fmt(said, &[("name", &crate::i18n::isolate(&b.actor))]);
            let said = winui::ellipsize(ui.painter(), &winui::tahoma_bold(), &said, 400.0);
            let (font, ink) = (winui::tahoma_bold(), crate::theme::colors().text);
            winui::text_font(ui.painter(), font, o.x + 12.0, o.y + 30.0, &said, ink);
            winui::readable(ui, r(o, 12.0, 14.0, 400.0, 22.0), "addons-actor", &said);
            let sorts = [
                // i18n: Addons: the order of an actor's films and series: as they were found
                t("Default"),
                // i18n: Addons: the order of an actor's films and series: the best rated first
                t("Rating"),
                // i18n: Addons: the order of an actor's films and series
                t("Year (newest)"),
                // i18n: Addons: the order of an actor's films and series
                t("Year (oldest)"),
                // i18n: Addons: the order of an actor's films and series: by their genres' names
                t("Genres"),
            ];
            let at = FilmSort::ALL.iter().position(|x| *x == b.sort);
            let at = at.unwrap_or(0);
            let rc = r(o, w - 380.0, 14.0, 180.0, 22.0);
            let id = "addons-film-sort";
            let sort = winui::combo_light_named(ui, rc, &sorts, at, true, id, "Sort by");
            if let Some(n) = sort.filter(|n| *n != at) {
                b.sort = FilmSort::ALL[n];
                b.place.scroll = 0.0;
                b.list();
            }
            asked |= genres_combo(ui, r(o, w - 192.0, 14.0, 180.0, 22.0), b);
        } else if !of_all {
            let names: Vec<String> = b.addon.catalogs.iter().map(catalog_title).collect();
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            let rc = r(o, 12.0, 14.0, 180.0, 22.0);
            if let Some(n) = winui::combo_light(ui, rc, &names, b.catalog, true, "addons-catalog") {
                asked |= n != b.catalog;
                b.catalog = n;
                if asked {
                    b.genres.clear();
                }
            }
            asked |= genres_combo(ui, r(o, 200.0, 14.0, 180.0, 22.0), b);
            let search = b.addon.catalogs.get(b.catalog).is_some_and(|c| c.search);
            let rc = r(o, 392.0, 14.0, w - 392.0 - 104.0, 22.0);
            let edit = winui::edit(ui, rc, &mut b.search, search, false);
            let kind = if search {
                ButtonKind::Default
            } else {
                ButtonKind::Disabled
            };
            let go = winui::button(
                ui,
                r(o, w - 92.0, 14.0, 80.0, 22.0),
                "Search",
                kind,
                true,
                None,
            );
            let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            asked |= go.clicked() || (enter && search);
        }

        let c = b.addon.catalogs.get(b.catalog).cloned().unwrap_or_default();
        // Every addon's are searched at once, and only a genre goes on.
        let pages = c.pages && (!b.addon.url.is_empty() || b.asked.is_empty());
        let more = pages && !b.end && b.got.values().any(|g| !g.is_empty());
        let more = more && self.waiting == 0;
        let top = if of_all { UNDER_BAR } else { 46.0 };
        let (did, end) = self.grid(ui, o, top);
        // Unless the last page failed, or gave nothing that is shown.
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        let go_on = more && end && self.note.is_empty() && b.entries.len() > b.grew;
        if go_on {
            b.grew = b.entries.len();
        }
        let mut press = None;
        if let Some((what, n)) = did {
            b.place.chosen = Some(n);
            press = Some(what);
        }
        let shown = b.place.chosen.is_some_and(|i| i < b.entries.len());
        // Where Back goes.
        let home = b.behind.as_ref().map_or(of_all, |b| b.on_board());
        // i18n: Addons: goes back to the list before
        let back = t("Back");
        // i18n: Addons: goes back to the rows of posters
        let board = t("Back to Board");
        let back = if home { board } else { back };
        let back = bottom_button(ui, o, h, 12.0, 92.0, back, true);
        // i18n: Addons: shows the chosen channel's or title's videos
        let videos = bottom_button(ui, o, h, 110.0, 110.0, "Show videos", shown);
        // i18n: Addons: lists the catalogue's next entries too
        let more = bottom_button(ui, o, h, 228.0, 90.0, "More", more);
        // i18n: Addons: the chosen film's or series' actors, director and description
        let about = bottom_button(ui, o, h, 326.0, 90.0, "Info", shown);
        let picked = self.card_menu(ui, false);
        // After the menu that was open, which the same click closes.
        if let Some(Press::Menu(at)) = press {
            self.menu = Some(at);
            ui.ctx().request_repaint();
        }
        if matches!(press, Some(Press::Open | Press::Play)) {
            self.card_at = ui.input(|i| i.time);
        }
        if list {
            self.menu = None;
            self.go(View::List);
        } else if back {
            self.menu = None;
            self.back();
        } else if picked == Some(Picked::Info)
            || about
            || matches!(press, Some(Press::Open | Press::Info))
        {
            self.ask_info();
        } else if asked {
            self.ask_entries(false);
        } else if more || go_on {
            self.ask_entries(true);
        } else if videos || picked == Some(Picked::Videos) || press == Some(Press::Play) {
            self.ask_videos();
        }
        Outcome::Open
    }

    /// From the entries listed to what was there before them: the Board, when it was a search.
    fn back(&mut self) {
        let View::Browse(b) = &mut self.view else {
            return;
        };
        if let Some(behind) = b.behind.take() {
            self.go(View::Browse(behind));
        } else if b.of_all() {
            b.search.clear();
            b.genres.clear();
            self.typed = None;
            self.ask_entries(false);
            self.note.clear();
        } else {
            self.go(View::List);
        }
    }

    /// The entries as cards, from `top` down to the note: what was done to which, and whether
    /// the end of them is near.
    fn grid(&mut self, ui: &mut Ui, o: Pos2, top: f32) -> (Option<(Press, usize)>, bool) {
        let [w, h] = self.size;
        let View::Browse(b) = &mut self.view else {
            return (None, false);
        };
        let area = r(o, 0.0, top, w, h - top - 58.0);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(area));
        let ui = &mut ui;
        ui.set_clip_rect(area);
        let all = std::mem::take(&mut b.entries);
        let (columns, step) = columns(w);
        let row_h = CARD_H + GAP;
        let total = all.len().div_ceil(columns) as f32 * row_h + 4.0;
        let mut scroll = Glide {
            at: b.place.scroll,
            to: b.place.scroll,
        };
        let chosen = b.place.chosen;
        // All of a search's may be of other genres.
        let left_out = all.is_empty() && b.got.values().any(|g| !g.is_empty());
        if ui.rect_contains_pointer(area) {
            scroll.by(-ui.input(|i| i.smooth_scroll_delta.y));
        }
        let at = scroll.step(ui.ctx(), total - area.height());
        let first = (at / row_h) as usize * columns;
        let count = ((area.height() / row_h) as usize + 2) * columns;
        let mut done = None;
        let place = |n: usize| {
            let (row, column) = (n / columns, n % columns);
            egui::vec2(
                12.0 + column as f32 * step,
                top + 4.0 + row as f32 * row_h - at,
            )
        };
        for (n, e) in all.iter().enumerate().skip(first).take(count) {
            let to = place(n);
            if to.y > h - 58.0 {
                break;
            }
            let card = Card {
                at: Rect::from_min_size(o + to, egui::vec2(CARD_W, CARD_H)),
                tex: self.poster_of(ui.ctx(), e),
                chosen: chosen == Some(n),
                played: None,
            };
            let id = egui::Id::unique(("addons-entries", n));
            let (resp, press) = card.show(ui, id, e);
            if resp.gained_focus() && ui.input(|i| !i.pointer.any_down()) {
                let end = to.y + CARD_H + 4.0 - (h - 58.0);
                if to.y < top {
                    scroll.by(to.y - top - 4.0);
                } else if end > 0.0 {
                    scroll.by(end);
                }
                ui.ctx().request_repaint();
            }
            if let Some(press) = press {
                done = Some((press, n));
            }
        }
        if all.is_empty() && self.waiting > 0 {
            for n in 0..count {
                let to = place(n);
                blank(ui.painter(), r(o, to.x, to.y, CARD_W, POSTER_H), false);
            }
        } else if left_out {
            let ink = crate::theme::colors().muted;
            let (at, font) = (Align2::CENTER_CENTER, FontId::proportional(13.0));
            let p = ui.painter();
            p.text(area.center(), at, t("Nothing found."), font, ink);
        }
        scroll_bar(ui, area, "addons-grid", total, &mut scroll);
        if let View::Browse(b) = &mut self.view {
            b.entries = all;
            b.place.scroll = scroll.to;
        }
        (done, at + area.height() > total - row_h)
    }

    /// The menu of the card right-clicked, while it is open: what was chosen in it.
    fn card_menu(&mut self, ui: &Ui, played: bool) -> Option<Picked> {
        use crate::chrome::{self, MenuEntry, PopupResult};
        let at = self.menu?;
        let mut entries = vec![
            // i18n: Addons: right-click menu of a film or series: its actors, director and description
            MenuEntry::Item("Info", Picked::Info, true, false),
            MenuEntry::Item("Show videos", Picked::Videos, true, false),
        ];
        if played {
            entries.push(MenuEntry::Sep);
            // i18n: Addons: right-click menu of what was played last: takes it out of the Continue Watching row
            entries.push(MenuEntry::Item(
                "Remove from this row",
                Picked::Forget,
                true,
                false,
            ));
        }
        let kind = chrome::MenuKind::Context;
        let got = chrome::popup(ui.ctx(), kind, "addons-entry", at, &entries, &|_| None);
        // The keys were the menu's: Escape doesn't close the window too.
        winui::take_key(ui, egui::Key::Escape);
        if !matches!(got, PopupResult::Open) {
            self.menu = None;
        }
        match got {
            PopupResult::Chosen(what) => Some(what),
            _ => None,
        }
    }

    /// All there is to say of an entry, and its actors: a click on one lists what else they are in.
    fn show_info(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        let Some(i) = &mut b.info else {
            return Outcome::Open;
        };
        let e = i.entry.clone();
        let m = i.meta.clone().unwrap_or_default();
        let tags = i.tags();
        let [w, h] = self.size;
        let split = w - 236.0;
        let list = r(o, split, 46.0, 224.0, h - 120.0);
        // i18n: Addons: above the list of a film's or series' actors
        winui::text(
            ui.painter(),
            o.x + split,
            o.y + 30.0,
            t("Actors"),
            colors.text,
        );
        let none = if self.waiting == 0 {
            // i18n: Addons: no addon says who is in the film or series
            t("Not said")
        } else {
            ""
        };
        let (pictures, asks) = (&mut self.pictures, &mut self.asks);
        let photos = &mut self.photos;
        let performers = (!self.key.is_empty()).then_some(&self.performers);
        // Seven in the least window.
        let row_h = (H - 120.0) / 7.0;
        list_in(
            ui,
            list,
            "addons-cast",
            (m.cast.len(), row_h),
            &mut i.place,
            none,
            |n| m.cast[n].name.clone(),
            |p, n, row, (ink, _)| {
                let c = &m.cast[n];
                let own = c.photo.clone().filter(|url| hoped(pictures, asks, url));
                let url = own.or_else(|| {
                    let performer = performers.is_some_and(|all| all.contains(&c.name));
                    photo(photos, asks, &c.name, performer)
                });
                let tex = url.and_then(|url| picture(p.ctx(), pictures, asks, &url));
                draw_actor(p, &c.name, row, ink, tex);
            },
        );
        // Not kept: the same one can be clicked again after Back.
        let actor = i.place.chosen.take();
        if !m.cast.is_empty() && self.waiting == 0 && self.note.is_empty() {
            // i18n: Addons: under a film's or series' information, beside its list of actors
            self.note = t("Click an actor to see the films and series they are in.").to_owned();
        }

        let room = r(o, 12.0, 14.0, 200.0, 300.0);
        let url = poster(&mut self.pictures, &mut self.photos, &mut self.asks, &e);
        let tex = url.and_then(|u| picture(ui.ctx(), &mut self.pictures, &mut self.asks, &u));
        if let Some(tex) = tex {
            draw_picture(ui.painter(), &tex, room);
        }
        let p = ui.painter();
        let facts = [e.year.as_str(), &m.runtime, &e.rating];
        let facts: Vec<&str> = facts.into_iter().filter(|s| !s.is_empty()).collect();
        let directors = if m.director.is_empty() {
            String::new()
        } else {
            // i18n: Addons: a film's or series' information; {names} = its directors
            crate::i18n::fmt(
                t("Directed by {names}"),
                &[("names", &m.director.join(", "))],
            )
        };
        let said = [
            (e.name.clone(), winui::tahoma_bold(), colors.text),
            (facts.join("  -  "), winui::tahoma(), colors.text),
            (e.genres.join(", "), winui::tahoma(), colors.text),
            (directors, winui::tahoma(), colors.text),
            (e.about.clone(), winui::tahoma(), colors.muted),
        ];
        let (x, w) = (o.x + 224.0, split - 224.0 - 16.0);
        let mut y = o.y + 30.0;
        let mut whole = String::new();
        let mut tag = None;
        let said = said.into_iter().enumerate();
        for (n, (s, font, ink)) in said.filter(|(_, (s, ..))| !s.is_empty()) {
            whole.push_str(&s);
            whole.push('\n');
            // The genres.
            if n == 2 {
                let down;
                (down, tag) = show_tags(ui, egui::pos2(x, y - 13.0), w, &tags);
                y += down + 6.0;
                continue;
            }
            for line in winui::wrap_lines_font(p, font.clone(), &s, w) {
                if y > list.bottom() {
                    break;
                }
                winui::text_font(p, font.clone(), x, y, &line, ink);
                y += 16.0;
            }
            y += 6.0;
        }
        winui::readable_live(ui, r(o, 224.0, 14.0, w, h - 88.0), "addons-info", &whole);

        let back = bottom_button(ui, o, h, 12.0, 90.0, "Back", true);
        let videos = bottom_button(ui, o, h, 110.0, 110.0, "Show videos", true);
        // The second click of a double click on a card, whose first one opened this: it plays.
        let twice = ui.input(|i| {
            let left = egui::PointerButton::Primary;
            i.pointer.button_double_clicked(left) && i.time - self.card_at < DOUBLE
        });
        if twice {
            self.ask_videos();
        } else if back {
            self.fresh();
            self.note.clear();
            if let View::Browse(b) = &mut self.view {
                b.info = None;
            }
        } else if let Some(tag) = tag {
            self.open_tag(&tag);
        } else if let Some(n) = actor {
            self.open_actor(n);
        } else if videos {
            self.ask_videos();
        }
        Outcome::Open
    }

    fn show_videos(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let [w, h] = self.size;
        let colors = *crate::theme::colors();
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        let Some(op) = &mut b.open else {
            return Outcome::Open;
        };
        let Some(entry) = op.entry.clone() else {
            return Outcome::Open;
        };
        let title = winui::ellipsize(ui.painter(), &winui::tahoma(), &entry.name, w - 24.0);
        winui::text(ui.painter(), o.x + 12.0, o.y + 30.0, &title, colors.text);
        let rows: Vec<(String, String)> = op
            .videos
            .iter()
            .map(|v| (v.title.clone(), v.date.clone()))
            .collect();
        let area = r(o, 12.0, 46.0, w - BESIDE, h - 120.0);
        let opened = rows_in(ui, area, "addons-videos", &rows, &mut op.place, "");
        let chosen = op.place.chosen.and_then(|i| op.videos.get(i)).cloned();
        let (picture, about) = match &chosen {
            Some(v) if !v.about.is_empty() => (v.picture.clone(), v.about.clone()),
            Some(v) => (v.picture.clone(), op.about.clone()),
            None => (None, op.about.clone()),
        };
        let picture = picture.filter(|url| hoped(&mut self.pictures, &mut self.asks, url));
        let picture = picture.or_else(|| poster_at(&self.pictures, &self.photos, &entry));
        let name = chosen
            .as_ref()
            .map_or(entry.name.clone(), |v| v.title.clone());
        self.panel(ui, o, picture.as_deref(), &name, &about);
        let page = chosen.as_ref().and_then(|v| v.page.clone());
        let some = chosen.as_ref().is_some_and(|v| !v.id.is_empty());
        let back = bottom_button(ui, o, h, 12.0, 90.0, "Back", true);
        // i18n: Addons: looks for where the chosen film or episode can be played or downloaded from
        let streams = bottom_button(ui, o, h, 110.0, 120.0, "Find streams", some);
        // i18n: Addons: plays the chosen video, on its page in the browser (a film: in the player)
        let play = bottom_button(ui, o, h, 238.0, 90.0, "Play", page.is_some());
        let download = bottom_button(ui, o, h, 336.0, 110.0, "Download", page.is_some());
        if back {
            self.fresh();
            self.note.clear();
            if let View::Browse(b) = &mut self.view {
                b.open = None;
            }
        } else if streams || (opened && page.is_none()) {
            self.ask_streams();
        } else if let Some(page) = page {
            if play || opened {
                self.played();
                return Outcome::Done(Act::Play(page, Vec::new()));
            }
            if download {
                return Outcome::Done(Act::Download(page, Vec::new()));
            }
        }
        Outcome::Open
    }

    fn show_streams(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let [w, h] = self.size;
        let colors = *crate::theme::colors();
        let pressed = std::mem::take(&mut self.pressed);
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        // A film alone went straight on to here: Back goes past its list of one.
        let alone = b.open.as_ref().is_some_and(|o| o.videos.len() == 1);
        let Some(s) = &mut b.streams else {
            return Outcome::Open;
        };
        let title = winui::ellipsize(ui.painter(), &winui::tahoma(), &s.title, 400.0);
        winui::text(ui.painter(), o.x + 12.0, o.y + 30.0, &title, colors.text);
        let mut only = !s.without_peers;
        let at = egui::pos2(o.x + 424.0, o.y + 19.0);
        let _ = winui::checkbox_until(
            ui,
            at,
            &mut only,
            // i18n: Addons: above the streams, ticked: torrents that nobody shares now (0 peers) aren't listed
            "Hide 0 peers",
            true,
            Some(o.x + 590.0),
        );
        let rc = r(o, 688.0, 14.0, 120.0, 22.0);
        winui::text(
            ui.painter(),
            o.x + 600.0,
            winui::label_beside(rc),
            t("Sort by"),
            colors.text,
        );
        let sorts = [
            // i18n: Addons: the streams' order: the best picture first
            t("Best"),
            t("Peers"),
            t("Size"),
        ];
        let at = StreamSort::ALL.iter().position(|x| *x == s.sort);
        let at = at.unwrap_or(0);
        let sort = winui::combo_light(ui, rc, &sorts, at, true, "addons-stream-sort");
        let sort = sort.map_or(s.sort, |n| StreamSort::ALL[n]);
        if sort != s.sort || only == s.without_peers {
            (s.sort, s.without_peers) = (sort, !only);
            let had = s.place.chosen.is_some();
            s.rank();
            s.place.first = 0;
            if had && s.place.chosen.is_none() {
                self.note.clear();
            }
        }
        let rows: Vec<(String, String)> = s.list.iter().map(Stream::row).collect();
        let area = r(o, 12.0, 46.0, w - BESIDE, h - 140.0);
        let opened = rows_in(ui, area, "addons-streams", &rows, &mut s.place, "");
        // The second click of a card's double click falls on whatever came under it.
        let opened = opened && ui.input(|i| i.time) - self.card_at >= DOUBLE;
        let stream = s.stream().cloned();
        let others = s.others();
        let changed = stream.as_ref().map(|x| &x.source) != s.of.as_ref();

        // Under the list: a language's subtitles, to look at and add; beside the buttons, those
        // that go with the stream, of any language.
        let langs = languages(&s.subs);
        let none = [t("No subtitles")];
        let items: Vec<&str> = langs.iter().map(String::as_str).collect();
        let items = if items.is_empty() { &none[..] } else { &items };
        let lang = s.shown().map(|c| language_name(&c.lang));
        let at = langs.iter().position(|x| Some(x) == lang.as_ref());
        let at = at.unwrap_or(0);
        let below = |x, w| r(o, x, h - 89.0, w, 22.0);
        let some = !langs.is_empty();
        if let Some(n) = winui::combo_light(
            ui,
            below(12.0, 140.0),
            items,
            at,
            some,
            "addons-stream-lang",
        ) {
            let mut all = s.subs.iter().map(|(x, _)| x);
            s.shown = all.find(|x| language_name(&x.lang) == langs[n]).cloned();
        }
        let lang = s.shown().map(|c| language_name(&c.lang));
        let of_lang: Vec<&(Subtitle, String)> = s
            .subs
            .iter()
            .filter(|(x, _)| Some(language_name(&x.lang)) == lang)
            .collect();
        let names: Vec<String> = of_lang
            .iter()
            .map(|(x, from)| format!("{} - {from}", x.name))
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let at = of_lang.iter().position(|(x, _)| Some(x) == s.shown());
        let (at, some) = (at.unwrap_or(0), names.len() > 1);
        if let Some(n) = winui::combo_light(
            ui,
            below(160.0, 224.0),
            &names,
            at,
            some,
            "addons-stream-sub",
        ) {
            s.shown = of_lang.get(n).map(|(x, _)| x.clone());
        }
        let shown = s.shown().cloned();
        let kind = if shown.is_some() {
            ButtonKind::Normal
        } else {
            ButtonKind::Disabled
        };
        // i18n: Addons: shows the chosen subtitle's first lines
        let look = winui::button(ui, below(392.0, 84.0), "Preview", kind, false, None).clicked();
        let added = shown.as_ref().is_some_and(|x| s.chosen.contains(x));
        let name = if added { "Remove" } else { "Add" };
        let add = winui::button(ui, below(484.0, 88.0), name, kind, false, None).clicked();
        if add && let Some(x) = &shown {
            s.toggle(x);
        }
        let rows: Vec<String> = s
            .chosen
            .iter()
            .map(|x| format!("{} - {}", language_name(&x.lang), x.name))
            .collect();
        let rows: Vec<(&str, bool)> = rows.iter().map(|x| (x.as_str(), true)).collect();
        let rc = r(o, 276.0, h - 34.0, 440.0, 22.0);
        let (face, some) = (s.chosen_said(), !rows.is_empty());
        let row = winui::combo_checks(ui, rc, &face, none[0], &rows, some, "addons-stream-chosen");
        match row {
            Some(0) => s.chosen.clear(),
            Some(n) if n <= s.chosen.len() => {
                s.chosen.remove(n - 1);
            }
            _ => {}
        }

        let with_others = |x| addons::with_others(x, &s.subs, &s.chosen);
        let subtitles = s.chosen.iter().map(with_others).collect();
        let look_at = s.look.as_ref().filter(|(x, _)| Some(x) == shown.as_ref());
        let lines = look_at.map(|(_, lines)| lines.clone());
        let full = s.title.clone();
        let (name, about) = match (&lines, &stream) {
            (Some(lines), _) => (shown.as_ref().map(|x| x.name.clone()), lines.clone()),
            (None, Some(x)) => {
                let said = [&x.about, &x.sound, &x.file];
                let said: Vec<&str> = said.iter().map(|s| s.trim()).collect();
                let said: Vec<&str> = said.into_iter().filter(|s| !s.is_empty()).collect();
                (Some(x.name.clone()), said.join("\n"))
            }
            (None, None) => (Some(full.clone()), String::new()),
        };
        let picture = s.picture.clone().filter(|_| lines.is_none());
        self.panel(ui, o, picture.as_deref(), &name.unwrap_or_default(), &about);

        let page = |x: &Stream| matches!(x.source, Source::Page(_));
        let saves = stream.as_ref().is_some_and(|x| !page(x));
        let back = bottom_button(ui, o, h, 12.0, 80.0, "Back", true);
        let play =
            bottom_button(ui, o, h, 98.0, 70.0, "Play", stream.is_some()) || pressed == "play";
        let download =
            bottom_button(ui, o, h, 174.0, 94.0, "Download", saves) || pressed == "download";
        if let Some(Source::Torrent(magnet)) = stream.as_ref().map(|x| &x.source)
            && self.waiting == 0
        {
            let hash = addons::film_hash(magnet);
            let film = self.films.iter().find(|(h, _)| Some(h) == hash.as_ref());
            self.note = match film {
                Some((_, said)) => said.clone(),
                // i18n: Addons: a film's torrent is chosen: what the Play button does
                None => {
                    t("Play downloads the film and opens it once enough of it is here.").to_owned()
                }
            };
        }
        if changed {
            self.stream_chosen();
        }
        if back {
            self.fresh();
            self.note.clear();
            if let View::Browse(b) = &mut self.view {
                b.streams = None;
                if alone {
                    b.open = None;
                }
            }
        } else if look && let Some(x) = shown {
            self.look_at(x);
        } else if (play || download || opened)
            && let Some(stream) = stream
        {
            // A double click plays, whatever the buttons say.
            let download = download && !opened;
            if !download {
                self.played();
            }
            return Outcome::Done(act_on(stream, full, subtitles, download, others));
        }
        Outcome::Open
    }

    fn show_finding(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let [w, h] = self.size;
        let colors = *crate::theme::colors();
        let View::Finding(f) = &mut self.view else {
            return Outcome::Open;
        };
        let file = f
            .video
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let file = file.unwrap_or_default();
        let file = winui::ellipsize(ui.painter(), &winui::tahoma(), &file, w - 24.0);
        winui::text(ui.painter(), o.x + 12.0, o.y + 24.0, &file, colors.muted);
        let rc = r(o, 60.0, 36.0, 300.0, 22.0);
        // i18n: Addons, Find subtitles: the film's or series' title
        label(ui, o, rc, "Title:");
        let edit = winui::edit(ui, rc, &mut f.title, true, false);
        let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        // i18n: Addons, Find subtitles: ticked for an episode of a series, not a film
        let at = egui::pos2(o.x + 372.0, o.y + 40.0);
        let _ = winui::checkbox(ui, at, &mut f.series, "Series", true);
        for (x, name, value) in [
            // i18n: Addons, Find subtitles: the season's number
            (450.0, "Season:", &mut f.season),
            // i18n: Addons, Find subtitles: the episode's number
            (560.0, "Episode:", &mut f.episode),
        ] {
            let rc = r(o, x + 58.0, 36.0, 40.0, 22.0);
            let ink = if f.series { colors.text } else { colors.muted };
            winui::text(ui.painter(), o.x + x, winui::label_beside(rc), t(name), ink);
            winui::edit(ui, rc, value, f.series, false);
        }
        let go = winui::button(
            ui,
            r(o, w - 92.0, 36.0, 80.0, 22.0),
            "Search",
            ButtonKind::Default,
            true,
            None,
        )
        .clicked();
        let found = f.of.is_some();
        let rows: Vec<(String, String)> = if found {
            Self::listed(f)
                .into_iter()
                .map(|(s, from)| (s.name, format!("{} - {from}", language_name(&s.lang))))
                .collect()
        } else {
            f.titles
                .iter()
                .map(|e| (e.name.clone(), e.year.clone()))
                .collect()
        };
        let look = f.look.clone();
        let look = look.filter(|(x, _)| found && Self::chosen_subtitle(f).as_ref() == Some(x));
        let wide = w - if look.is_some() { BESIDE } else { 24.0 };
        let area = r(o, 12.0, 68.0, wide, h - 140.0);
        // i18n: Addons, Find subtitles: before a search; what is sent, and to whom
        let empty = t(
            "Search sends the title to Stremio's list of titles. Your addons get its number and the file's name, size and hash.",
        );
        let empty = if self.waiting == 0 && self.note.is_empty() {
            empty
        } else {
            ""
        };
        let opened = rows_in(ui, area, "addons-finding", &rows, &mut f.place, empty);
        let chosen = f.place.chosen.is_some_and(|i| i < rows.len());
        let back = bottom_button(ui, o, h, 12.0, 90.0, "Back", true);
        let (next, langs) = if found {
            let all = languages(&f.found);
            // i18n: Addons, Find subtitles: subtitles in every language
            let mut items = vec![t("All languages")];
            items.extend(all.iter().map(String::as_str));
            let rc = r(o, 250.0, h - 34.0, 180.0, 22.0);
            let picked = winui::combo_light(ui, rc, &items, f.lang, true, "addons-lang");
            // i18n: Addons, Find subtitles: saves the chosen subtitle beside the video
            (
                bottom_button(ui, o, h, 110.0, 120.0, "Save subtitle", chosen),
                picked,
            )
        } else {
            // i18n: Addons, Find subtitles: looks for the chosen title's subtitles
            (
                bottom_button(ui, o, h, 110.0, 120.0, "Find subtitles", chosen),
                None,
            )
        };
        let preview = found && bottom_button(ui, o, h, 440.0, 90.0, "Preview", chosen);
        if let Some(n) = langs
            && n != f.lang
        {
            f.lang = n;
            f.place = Place::default();
        }
        let sub = Self::chosen_subtitle(f).filter(|_| preview);
        if let Some((x, lines)) = look {
            self.panel(ui, o, None, &x.name, &lines);
        }
        if let Some(sub) = sub {
            self.look_at(sub);
        } else if back {
            if found {
                if let View::Finding(f) = &mut self.view {
                    f.of = None;
                    f.place = Place {
                        chosen: Some(0),
                        ..Place::default()
                    };
                }
                self.fresh();
                self.note.clear();
            } else {
                self.go(View::List);
            }
        } else if go || enter {
            self.ask_titles();
        } else if next || opened {
            if found {
                self.save_chosen();
            } else {
                self.ask_subtitles();
            }
        }
        Outcome::Open
    }

    /// Beside a list: the chosen one's picture, name, and what it is.
    fn panel(&mut self, ui: &Ui, o: Pos2, url: Option<&str>, name: &str, about: &str) {
        let colors = *crate::theme::colors();
        let [w, h] = self.size;
        let mut room = r(o, w - BESIDE + 24.0, 46.0, BESIDE - 36.0, 200.0);
        if url.is_none() {
            room.max.y = room.min.y - 8.0;
        }
        let bottom = o.y + h - 74.0;
        if let Some(url) = url
            && let Some(tex) = picture(ui.ctx(), &mut self.pictures, &mut self.asks, url)
        {
            draw_picture(ui.painter(), &tex, room);
        }
        let p = ui.painter();
        let mut y = room.bottom() + 20.0;
        for (s, ink, most) in [(name, colors.text, 3), (about, colors.muted, LOOK)] {
            for line in winui::wrap_lines_font(p, winui::tahoma(), s, room.width())
                .iter()
                .take(most)
            {
                if y > bottom {
                    return;
                }
                winui::text(p, room.left(), y, line, ink);
                y += 16.0;
            }
            y += 6.0;
        }
    }
}

/// Whether the picture at `url` was asked for and there is none.
fn failed(pictures: &HashMap<String, Picture>, url: &str) -> bool {
    matches!(pictures.get(url), Some(Picture::None(..)))
}

/// Whether the picture at `url`, which is in sight, may be there. One that couldn't be had is
/// asked for again after a while, and stays without until it is here.
fn hoped(pictures: &mut HashMap<String, Picture>, asks: &mut Vec<Ask>, url: &str) -> bool {
    let Some(Picture::None(at, _)) = pictures.get_mut(url) else {
        return true;
    };
    let now = Instant::now();
    if now >= *at {
        // Its answer says when next.
        *at = now + Duration::from_secs(300);
        asks.push(picture_ask(url));
    }
    false
}

fn picture_ask(url: &str) -> Ask {
    Ask {
        want: Want::Picture,
        url: url.to_owned(),
        keep: None,
        file: None,
    }
}

/// Where the entry's poster is: the titles' own catalogue may have one when its addon gave none,
/// or one that can't be had, and IMDb ([`poster`]) when neither does.
fn poster_at(
    pictures: &HashMap<String, Picture>,
    photos: &HashMap<String, Option<String>>,
    e: &Entry,
) -> Option<String> {
    let hub = || addons::poster_url(&e.id);
    let mut all = e.picture.clone().into_iter().chain(hub());
    all.find(|url| !failed(pictures, url))
        .or_else(|| photos.get(&e.id).cloned().flatten())
}

/// [`poster_at`], which is asked of IMDb when it isn't known.
fn poster(
    pictures: &mut HashMap<String, Picture>,
    photos: &mut HashMap<String, Option<String>>,
    asks: &mut Vec<Ask>,
    e: &Entry,
) -> Option<String> {
    let mut all = e.picture.iter().cloned().chain(addons::poster_url(&e.id));
    let _ = all.find(|url| hoped(pictures, asks, url));
    poster_at(pictures, photos, e).or_else(|| {
        let known = addons::is_imdb(&e.id);
        known.then(|| photo(photos, asks, &e.id, false)).flatten()
    })
}

/// The picture at `url`, once it is here; asked for the first time it is wanted.
fn picture(
    ctx: &egui::Context,
    pictures: &mut HashMap<String, Picture>,
    asks: &mut Vec<Ask>,
    url: &str,
) -> Option<egui::TextureHandle> {
    if !hoped(pictures, asks, url) {
        return None;
    }
    let now = ctx.cumulative_pass_nr();
    if pictures.len() > PICTURES && !pictures.contains_key(url) {
        // Those seen longest ago make room; never one that is on the screen.
        let mut old: Vec<(u64, String)> = Vec::new();
        for (url, p) in &*pictures {
            match p {
                Picture::Came(_) => old.push((0, url.clone())),
                Picture::Shown(_, at) if at + 2 < now => old.push((*at, url.clone())),
                _ => {}
            }
        }
        old.sort_unstable();
        for (_, url) in old.iter().take(PICTURES / 4) {
            pictures.remove(url);
        }
    }
    let p = pictures.entry(url.to_owned()).or_insert_with(|| {
        asks.push(picture_ask(url));
        Picture::Asked
    });
    if let Picture::Came(img) = p {
        let img = std::mem::take(img);
        let tex = ctx.load_texture("addons-picture", img, egui::TextureOptions::LINEAR);
        *p = Picture::Shown(tex, now);
    }
    match p {
        Picture::Shown(tex, at) => {
            *at = now;
            Some(tex.clone())
        }
        _ => None,
    }
}

/// `tex` in the middle of `room`, as large as fits and no larger than it is.
fn draw_picture(p: &egui::Painter, tex: &egui::TextureHandle, room: Rect) {
    let size = tex.size_vec2();
    let scale = (room.width() / size.x).min(room.height() / size.y).min(1.0);
    p.image(
        tex.id(),
        Rect::from_center_size(room.center(), size * scale),
        Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE,
    );
}

/// What the genres' closed drop-down says: those chosen, or `all`.
fn genres_said(chosen: &BTreeSet<String>, all: &str) -> String {
    if chosen.is_empty() {
        return all.to_owned();
    }
    chosen.iter().cloned().collect::<Vec<_>>().join(", ")
}

/// The lines under an entry's name: its genres; its year and rating.
fn entry_lines(e: &Entry) -> [String; 2] {
    let end = [e.year.as_str(), e.rating.as_str()];
    let end: Vec<&str> = end.into_iter().filter(|s| !s.is_empty()).collect();
    [e.genres.join(", "), end.join("  -  ")]
}

/// What a card says under the name: "2021  -  7.8/10".
fn card_facts(e: &Entry) -> String {
    let year = first_year(&e.year).map(|y| y.to_string());
    // "7.8" of "IMDb 7.8".
    let score = e.rating.rsplit(' ').next().filter(|s| !s.is_empty());
    let all = [year, score.map(|s| format!("{s}/10"))];
    let all: Vec<String> = all.into_iter().flatten().collect();
    all.join("  -  ")
}

/// An entry's row, as a screen reader says it.
fn entry_said(e: &Entry) -> String {
    let [genres, end] = entry_lines(e);
    let all = [e.name.clone(), genres, end];
    let all: Vec<String> = all.into_iter().filter(|s| !s.is_empty()).collect();
    all.join("  ")
}

/// How long the cards of `n` entries are beside one another.
fn strip_length(n: usize) -> f32 {
    n as f32 * (CARD_W + GAP) - GAP
}

/// How many cards are beside one another in a window `w` wide, and how far apart they start.
fn columns(w: f32) -> (usize, f32) {
    let room = w - 24.0 - BAR;
    let n = ((room + GAP) / (CARD_W + GAP)).max(1.0) as usize;
    (n, ((room + GAP) / n as f32).floor())
}

/// What a title is about, each to click, in at most [`TAG_ROWS`] rows `w` wide: how high they
/// are, and the one clicked.
fn show_tags(ui: &Ui, at: Pos2, w: f32, tags: &[String]) -> (f32, Option<String>) {
    const TAG_ROWS: u32 = 5;
    const ROW: f32 = 24.0;
    let colors = *crate::theme::colors();
    let (mut x, mut row, mut clicked) = (0.0, 0, None);
    for tag in tags {
        let name = format!("#{}", tag.to_lowercase().replace(' ', "-"));
        let name = winui::ellipsize(ui.painter(), &winui::tahoma(), &name, w - 16.0);
        let wide = winui::text_width(ui.painter(), &name).ceil() + 16.0;
        if x > 0.0 && x + wide > w {
            (x, row) = (0.0, row + 1);
            if row == TAG_ROWS {
                row -= 1;
                break;
            }
        }
        let corner = at + egui::vec2(x, row as f32 * ROW);
        let rc = Rect::from_min_size(corner, egui::vec2(wide, 20.0));
        x += wide + 6.0;
        let resp = ui.interact(rc, egui::Id::unique(("addons-tag", tag)), Sense::click());
        winui::expose(&resp, egui::Role::Button, &name, true, None);
        let (face, ink) = if resp.hovered() {
            (colors.button_accent_hot, colors.button_accent_text)
        } else {
            (colors.button, colors.button_text)
        };
        let p = ui.painter();
        p.rect_filled(rc, 10.0, face);
        let line = Stroke::new(1.0, colors.button_border);
        p.rect_stroke(rc, 10.0, line, egui::StrokeKind::Inside);
        let middle = egui::Align2::CENTER_CENTER;
        p.text(rc.center(), middle, &name, winui::tahoma(), ink);
        if resp.has_focus() {
            winui::focus_ring_round(p, rc, 10.0);
        }
        if resp.clicked() {
            clicked = Some(tag.clone());
        }
    }
    ((row + 1) as f32 * ROW, clicked)
}

/// The genres of the catalogue shown, to tick; whether what is listed is to be asked for.
fn genres_combo(ui: &mut Ui, rc: Rect, b: &mut Browse) -> bool {
    // i18n: Addons: a catalogue's genres: every one of them
    let all = t("All genres");
    let c = b.addon.catalogs.get(b.catalog);
    let genres: Vec<(&str, bool)> = c
        .iter()
        .flat_map(|c| &c.genres)
        .map(|g| (g.as_str(), b.genres.contains(g)))
        .collect();
    let (face, some) = (genres_said(&b.genres, all), !genres.is_empty());
    let row = winui::combo_checks(ui, rc, &face, all, &genres, some, "addons-genre");
    row.is_some_and(|row| b.press_genre(row))
}

/// A bar at the right of `area`, whose content is `total` high.
fn scroll_bar(ui: &mut Ui, area: Rect, id: &str, total: f32, scroll: &mut Glide) {
    let page = area.height();
    if total <= page {
        return;
    }
    let left = if winui::rtl() {
        area.left()
    } else {
        area.right() - BAR
    };
    let track = Rect::from_min_size(egui::pos2(left, area.top()), egui::vec2(BAR, page));
    let mut at = scroll.at;
    let id = egui::Id::unique((id, "bar"));
    if crate::scrollbar::bar(ui, id, track, true, total, page, 60.0, &mut at) {
        scroll.by(at - scroll.at);
        ui.ctx().request_repaint();
    }
}

/// Over a row of the Board, from `at`: its title (and whose it is), the arrows that move it by a
/// screen, and See All, whether which was clicked.
fn row_head(
    ui: &mut Ui,
    at: Pos2,
    w: f32,
    (title, by): (&str, &str),
    scroll: &mut Glide,
    most: f32,
    whole: bool,
) -> Option<Head> {
    let mut x = w - 12.0 - BAR;
    let mut done = None;
    let colors = *crate::theme::colors();
    if whole {
        // i18n: Addons: beside the title of a row of posters: everything in it
        let name = t("See All");
        let wide = winui::text_width(ui.painter(), name).ceil() + 24.0;
        x -= wide;
        let rc = r(at, x, 4.0, wide, 24.0);
        let resp = ui.interact(
            rc,
            egui::Id::unique(("addons-all", title, by)),
            Sense::click(),
        );
        let said = format!("{name}: {title}");
        winui::expose(&resp, egui::Role::Link, &said, true, None);
        let ink = if resp.hovered() {
            colors.text
        } else {
            colors.muted
        };
        winui::text(ui.painter(), at.x + x + 4.0, at.y + 20.0, name, ink);
        let tip = r(at, x + wide - 16.0, 4.0, 12.0, 24.0).center();
        chevron(ui.painter(), tip, winui::fwd(), ink);
        winui::show_focus(ui, &resp, rc);
        if resp.clicked() {
            done = Some(Head::All);
        }
        x -= 10.0;
    }
    if most > 0.0 {
        let screen = ((w - 24.0 - BAR) / (CARD_W + GAP)).floor() * (CARD_W + GAP);
        for (d, name) in [
            // i18n: Addons: the arrow that moves a row of posters on (for screen readers)
            (1.0, t("Next")),
            // i18n: Addons: the arrow that moves a row of posters back (for screen readers)
            (-1.0, t("Previous")),
        ] {
            x -= 26.0;
            let rc = r(at, x, 4.0, 24.0, 24.0);
            let on = if d > 0.0 {
                scroll.to < most - 0.5
            } else {
                scroll.to > 0.5
            };
            let id = egui::Id::unique(("addons-move", title, by, name));
            let (resp, ink) = round(ui, rc, id, &format!("{name}: {title}"), on);
            chevron(ui.painter(), rc.center(), d * winui::fwd(), ink);
            if resp.clicked() {
                scroll.to += d * screen;
                ui.ctx().request_repaint();
            }
        }
        x -= 8.0;
    }
    {
        x -= 26.0;
        let rc = r(at, x, 4.0, 24.0, 24.0);
        // i18n: Addons: the "..." button of a row of posters: moves or removes it (for screen readers)
        let name = t("Arrange");
        let id = egui::Id::unique(("addons-arrange", title, by));
        let (resp, ink) = round(ui, rc, id, &format!("{name}: {title}"), true);
        for d in [-5.0, 0.0, 5.0] {
            let at = rc.center() + egui::vec2(d, 0.0);
            ui.painter().circle_filled(at, 1.6, ink);
        }
        let line = r(at, 0.0, 0.0, w - BAR, HEAD_H - 4.0);
        let right = ui.input(|i| i.pointer.button_released(egui::PointerButton::Secondary));
        if resp.clicked() {
            done = Some(Head::Menu(rc.left_bottom()));
        } else if right && ui.rect_contains_pointer(line) {
            done = ui.ctx().pointer_interact_pos().map(Head::Menu);
        }
        if let Some(Head::Menu(_)) = done {
            ui.ctx().request_repaint();
        }
        x -= 8.0;
    }
    let p = ui.painter();
    let font = winui::tahoma_title();
    let title = winui::ellipsize(p, &font, title, x - 12.0);
    let end = winui::text_font(p, font, at.x + 12.0, at.y + 21.0, &title, colors.text);
    winui::readable(ui, end, ("addons-row", &title, by), &title);
    if !by.is_empty() && 12.0 + end.width() + 10.0 < x {
        let by = winui::ellipsize(p, &winui::tahoma(), by, x - 22.0 - end.width());
        let at = at + egui::vec2(22.0 + end.width(), 21.0);
        winui::text(p, at.x, at.y, &by, colors.muted);
    }
    done
}

/// A round button of a row's heading, without its mark, and the mark's colour.
fn round(ui: &Ui, rc: Rect, id: egui::Id, said: &str, on: bool) -> (egui::Response, egui::Color32) {
    let colors = crate::theme::colors();
    let sense = if on { Sense::click() } else { Sense::hover() };
    let resp = ui.interact(rc, id, sense);
    winui::expose(&resp, egui::Role::Button, said, on, None);
    if on && resp.hovered() {
        let p = ui.painter();
        p.circle_filled(rc.center(), 12.0, colors.button_hot);
    }
    if resp.has_focus() {
        winui::focus_ring_round(ui.painter(), rc, 12.0);
    }
    let ink = if on {
        colors.text
    } else {
        colors.text_disabled
    };
    (resp, ink)
}

/// An arrow head to the right (`d` 1) or the left (-1).
fn chevron(p: &egui::Painter, at: Pos2, d: f32, ink: egui::Color32) {
    let of = |x: f32, y: f32| at + egui::vec2(x * d, y);
    let line = vec![of(-2.0, -4.5), of(2.5, 0.0), of(-2.0, 4.5)];
    p.line(line, Stroke::new(1.6, ink));
}

/// The triangle of a Play button in a circle: it points right in every language.
fn play_mark(p: &egui::Painter, at: Pos2, size: f32, ink: egui::Color32) {
    let of = |x: f32, y: f32| at + egui::vec2(x, y) * size;
    let corners = vec![of(-0.35, -0.5), of(0.55, 0.0), of(-0.35, 0.5)];
    p.add(egui::Shape::convex_polygon(corners, ink, Stroke::NONE));
}

/// A poster's place without one: a film's frame, `marked` once it is known whose it is.
fn blank(p: &egui::Painter, rc: Rect, marked: bool) {
    let colors = crate::theme::colors();
    p.rect_filled(rc, 8.0, colors.field);
    let line = Stroke::new(1.0, colors.group_line);
    p.rect_stroke(rc, 8.0, line, egui::StrokeKind::Inside);
    if marked {
        let ink = colors.text_disabled;
        let film = Rect::from_center_size(rc.center(), egui::vec2(44.0, 34.0));
        p.rect_stroke(film, 5.0, Stroke::new(2.0, ink), egui::StrokeKind::Inside);
        play_mark(p, film.center(), 14.0, ink);
    }
}

/// `tex` over all of `rc`, its middle where it is of another shape, with round corners.
fn draw_poster(p: &egui::Painter, tex: &egui::TextureHandle, rc: Rect) {
    let size = tex.size_vec2();
    let wide = (size.x / size.y.max(1.0)) / (rc.width() / rc.height());
    let part = if wide > 1.0 {
        egui::vec2(1.0 / wide, 1.0)
    } else {
        egui::vec2(1.0, wide)
    };
    let uv = Rect::from_center_size(egui::pos2(0.5, 0.5), part);
    let shape = egui::epaint::RectShape::filled(rc, 8.0, egui::Color32::WHITE);
    p.add(shape.with_texture(tex.id(), uv));
}

/// A few letters on the dark, in a poster's corner.
/// An entry as a card: its poster over its name.
struct Card {
    /// In a window that reads from the left.
    at: Rect,
    tex: Option<egui::TextureHandle>,
    chosen: bool,
    /// It is of what was played last, and how far it is when that is known.
    played: Option<Option<f32>>,
}

impl Card {
    fn show(self, ui: &mut Ui, id: egui::Id, e: &Entry) -> (egui::Response, Option<Press>) {
        let colors = *crate::theme::colors();
        let white = egui::Color32::WHITE;
        let whole = winui::rect(self.at);
        let resp = ui.interact(whole, id, Sense::click_and_drag());
        winui::expose(
            &resp,
            egui::Role::ListBoxOption,
            &entry_said(e),
            true,
            Some(self.chosen),
        );
        let over = ui.rect_contains_pointer(whole) && !resp.dragged();
        let up = ui.ctx().animate_bool(id.with("up"), over);
        let size = egui::vec2(CARD_W, POSTER_H);
        let rc = winui::rect(Rect::from_min_size(self.at.min, size));
        let rc = rc.translate(egui::vec2(0.0, -3.0 * up));
        let p = ui.painter().clone();
        if up > 0.0 {
            let dark = egui::Color32::from_black_alpha((60.0 * up) as u8);
            p.rect_filled(rc.translate(egui::vec2(0.0, 5.0)).expand(1.0), 10.0, dark);
        }
        match &self.tex {
            Some(tex) => draw_poster(&p, tex, rc),
            None => blank(&p, rc, true),
        }
        let mut press = None;
        let resumed = self.played.is_some();
        if over || resumed {
            let dark = if over { 120 } else { 50 };
            p.rect_filled(rc, 8.0, egui::Color32::from_black_alpha(dark));
            // i18n: Addons: on a poster: opens what can be played of it
            let play = quick(ui, id.with("play"), rc.center(), 21.0, (t("Play"), e), over);
            if play {
                press = Some(Press::Play);
            }
        }
        if over && !resumed {
            let name = t("Info");
            let wide = winui::text_width(&p, name).ceil() + 24.0;
            let at = egui::pos2(rc.center().x, rc.bottom() - 24.0);
            let pill = Rect::from_center_size(at, egui::vec2(wide.min(CARD_W - 12.0), 24.0));
            let info = ui.interact(pill, id.with("info"), Sense::click());
            let said = format!("{name}: {}", e.name);
            winui::expose(&info, egui::Role::Button, &said, true, None);
            let face = if info.hovered() { 235 } else { 190 };
            p.rect_filled(pill, 12.0, egui::Color32::from_black_alpha(face));
            let line = Stroke::new(1.0, egui::Color32::from_white_alpha(120));
            p.rect_stroke(pill, 12.0, line, egui::StrokeKind::Inside);
            let middle = Align2::CENTER_CENTER;
            p.text(pill.center(), middle, name, winui::tahoma(), white);
            if info.clicked() {
                press = Some(Press::Info);
            }
        }
        if let Some(Some(part)) = self.played {
            let line = Rect::from_min_max(
                egui::pos2(rc.left() + 8.0, rc.bottom() - 10.0),
                egui::pos2(rc.right() - 8.0, rc.bottom() - 6.0),
            );
            p.rect_filled(line, 2.0, egui::Color32::from_white_alpha(90));
            let done = line.width() * part.clamp(0.0, 1.0);
            let mut full = line;
            if winui::rtl() {
                full.min.x = line.max.x - done;
            } else {
                full.max.x = line.min.x + done;
            }
            p.rect_filled(full, 2.0, colors.progress_bar);
        }
        if over || self.chosen || resp.has_focus() {
            let line = Stroke::new(2.0, colors.accent);
            p.rect_stroke(rc, 8.0, line, egui::StrokeKind::Outside);
        }
        let font = winui::tahoma();
        let mut lines = winui::wrap_lines_font(&p, font.clone(), &e.name, CARD_W);
        if lines.len() > 2 {
            let rest = lines.split_off(1).join(" ");
            lines.push(winui::ellipsize(&p, &font, &rest, CARD_W));
        }
        let mut y = self.at.top() + POSTER_H + 17.0;
        for line in lines {
            winui::text_font(&p, font.clone(), self.at.left(), y, &line, colors.text);
            y += 15.0;
        }
        let facts = card_facts(e);
        winui::text_font(&p, font, self.at.left(), y, &facts, colors.muted);

        if press.is_none() && resp.clicked() {
            press = Some(Press::Open);
        }
        // As in Windows' own lists: the press chooses, and the release opens the menu wherever on
        // the card it is. egui's click is none once the pointer moved a few pixels in between.
        let second = egui::PointerButton::Secondary;
        let (down, up) = ui.input(|i| {
            let p = &i.pointer;
            (p.button_pressed(second), p.button_released(second))
        });
        if (down || up) && ui.rect_contains_pointer(whole) {
            let at = ui.ctx().pointer_interact_pos().unwrap_or(whole.center());
            press = Some(if up { Press::Menu(at) } else { Press::Choose });
        }
        (resp, press)
    }
}

/// The round Play button on a card; whether it was clicked.
fn quick(
    ui: &Ui,
    id: egui::Id,
    at: Pos2,
    size: f32,
    (name, e): (&str, &Entry),
    over: bool,
) -> bool {
    let colors = crate::theme::colors();
    let rc = Rect::from_center_size(at, egui::Vec2::splat(size * 2.0));
    let resp = ui.interact(rc, id, Sense::click());
    let said = format!("{name}: {}", e.name);
    winui::expose(&resp, egui::Role::Button, &said, true, None);
    let p = ui.painter();
    let (face, ink) = match (over, resp.hovered()) {
        (_, true) => (colors.button_accent_hot, colors.button_accent_text),
        (true, _) => (colors.button_accent, colors.button_accent_text),
        _ => (egui::Color32::from_black_alpha(150), egui::Color32::WHITE),
    };
    p.circle(at, size, face, Stroke::new(1.5, egui::Color32::WHITE));
    play_mark(p, at, size * 0.8, ink);
    resp.clicked()
}

/// The address of a photo of the actor of that name, once it is known; asked for the first time.
fn photo(
    photos: &mut HashMap<String, Option<String>>,
    asks: &mut Vec<Ask>,
    name: &str,
    performer: bool,
) -> Option<String> {
    if let Some(at) = photos.get(name) {
        return at.clone();
    }
    photos.insert(name.to_owned(), None);
    asks.push(if performer {
        Ask {
            want: Want::Performer(name.to_owned()),
            url: addons::performer_url(name),
            keep: Some(addonnet::META),
            file: None,
        }
    } else {
        imdb_ask(name)
    });
    None
}

fn imdb_ask(name: &str) -> Ask {
    Ask {
        want: Want::Photo(name.to_owned(), false),
        url: addons::imdb_url(name),
        keep: Some(addonnet::META),
        file: None,
    }
}

/// "AL" of "Ann van Lee".
fn initials(name: &str) -> String {
    let mut words = name.split_whitespace().filter_map(|w| w.chars().next());
    let first = words.next();
    let both = first.into_iter().chain(words.next_back());
    both.flat_map(char::to_uppercase).collect()
}

/// An actor's row: their photo, or their initials until it comes or without one, and their name.
fn draw_actor(
    p: &egui::Painter,
    name: &str,
    row: Rect,
    ink: egui::Color32,
    tex: Option<egui::TextureHandle>,
) {
    let colors = crate::theme::colors();
    let high = row.height() - 6.0;
    let room = Rect::from_min_size(
        row.min + egui::vec2(6.0, 3.0),
        egui::vec2((high * 0.8).round(), high),
    );
    match &tex {
        Some(tex) => draw_picture(p, tex, room),
        None => {
            p.rect_filled(room, 0.0, colors.window);
            let line = Stroke::new(1.0, colors.list_frame);
            p.rect_stroke(room, 0.0, line, egui::StrokeKind::Inside);
            let (at, font) = (Align2::CENTER_CENTER, winui::tahoma_bold());
            p.text(room.center(), at, initials(name), font, colors.muted);
        }
    }
    let (x, font) = (room.right() + 10.0, winui::tahoma());
    let name = winui::ellipsize(p, &font, name, row.right() - x - 8.0);
    p.text(
        egui::pos2(x, row.center().y),
        Align2::LEFT_CENTER,
        name,
        font,
        ink,
    );
}

/// What Play, or Download, does with a stream.
fn act_on(
    stream: Stream,
    title: String,
    subtitles: Vec<Subtitle>,
    download: bool,
    others: Vec<Stream>,
) -> Act {
    match &stream.source {
        Source::Web(..) => Act::Stream(Box::new(Chosen {
            stream,
            title,
            subtitles,
            play: !download,
            others,
        })),
        Source::Video(at) | Source::Torrent(at) if download => Act::Download(at.clone(), subtitles),
        Source::Video(at) | Source::Torrent(at) | Source::Page(at) => {
            Act::Play(at.clone(), subtitles)
        }
    }
}

fn label(ui: &Ui, o: Pos2, beside: Rect, s: &'static str) {
    let ink = crate::theme::colors().text;
    winui::text(
        ui.painter(),
        o.x + 12.0,
        winui::label_beside(beside),
        t(s),
        ink,
    );
}

/// A button of the bottom row of a window `h` high.
fn bottom_button(ui: &mut Ui, o: Pos2, h: f32, x: f32, w: f32, name: &str, on: bool) -> bool {
    let kind = if on {
        ButtonKind::Normal
    } else {
        ButtonKind::Disabled
    };
    let clicked = winui::button(ui, r(o, x, h - 34.0, w, 22.0), name, kind, false, None).clicked();
    clicked && on
}

/// A list of rows, each a name and what stands at its end; `empty` in its middle without any.
/// Whether a row was double-clicked (it is the chosen one then).
fn rows_in(
    ui: &mut Ui,
    area: Rect,
    id: &str,
    rows: &[(String, String)],
    place: &mut Place,
    empty: &str,
) -> bool {
    list_in(
        ui,
        area,
        id,
        (rows.len(), ROW_H),
        place,
        empty,
        |i| format!("{}  {}", rows[i].0, rows[i].1),
        |p, i, row, (ink, soft)| {
            let (name, more) = &rows[i];
            let font = FontId::proportional(12.0);
            let y = row.center().y;
            let more = winui::ellipsize(p, &font, more, area.width() * 0.5);
            let end = p.text(
                egui::pos2(row.right() - 6.0, y),
                Align2::RIGHT_CENTER,
                more,
                font.clone(),
                soft,
            );
            let room = end.left() - row.left() - 18.0;
            let name = winui::ellipsize(p, &font, name, room);
            p.text(
                egui::pos2(row.left() + 6.0, y),
                Align2::LEFT_CENTER,
                name,
                font,
                ink,
            );
        },
    )
}

/// The same of `len` rows as high as `row_h`, each said by `said` and drawn by `draw` with the
/// inks of its text and of what is beside it.
#[allow(clippy::too_many_arguments)]
fn list_in(
    ui: &mut Ui,
    area: Rect,
    id: &str,
    (len, row_h): (usize, f32),
    place: &mut Place,
    empty: &str,
    said: impl Fn(usize) -> String,
    mut draw: impl FnMut(&egui::Painter, usize, Rect, (egui::Color32, egui::Color32)),
) -> bool {
    let colors = *crate::theme::colors();
    let p = ui.painter().clone();
    p.rect_filled(area, 0.0, colors.list);
    // Rows that fill the area to a hair fit in it.
    let fit = (area.height() / row_h + 0.01) as usize;
    let last = len.saturating_sub(fit);
    if ui.rect_contains_pointer(area) {
        // What doesn't make a row yet counts with the wheel's next move.
        let kept = egui::Id::unique((id, "wheel"));
        let moved = ui.input(|i| i.smooth_scroll_delta.y);
        let moved = moved + ui.data(|d| d.get_temp::<f32>(kept)).unwrap_or(0.0);
        let by = (moved / row_h).trunc();
        ui.data_mut(|d| d.insert_temp(kept, moved - by * row_h));
        place.first = (place.first as i64 - by as i64).max(0) as usize;
    }
    place.first = place.first.min(last);
    let bar = if last > 0 {
        crate::scrollbar::THICK + 1.0
    } else {
        0.0
    };
    let mut opened = false;
    for i in place.first..len.min(place.first + fit) {
        let row = Rect::from_min_size(
            egui::pos2(area.left(), area.top() + (i - place.first) as f32 * row_h),
            egui::vec2(area.width() - bar, row_h),
        );
        let resp = ui.interact(row, egui::Id::unique((id, i)), Sense::click());
        if resp.clicked() || resp.double_clicked() {
            place.chosen = Some(i);
        }
        opened |= resp.double_clicked();
        let chosen = place.chosen == Some(i);
        winui::expose(
            &resp,
            egui::Role::ListBoxOption,
            &said(i),
            true,
            Some(chosen),
        );
        if chosen {
            p.rect_filled(row, 0.0, colors.selection);
        } else if resp.hovered() {
            p.rect_filled(row, 0.0, colors.selection_inactive);
        }
        let inks = if chosen {
            (colors.selection_text, colors.selection_muted)
        } else {
            (colors.text, colors.muted)
        };
        draw(&p, i, row, inks);
    }
    if len == 0 {
        p.text(
            area.center(),
            Align2::CENTER_CENTER,
            empty,
            FontId::proportional(13.0),
            colors.muted,
        );
    }
    p.rect_stroke(
        area,
        0.0,
        Stroke::new(1.0, colors.list_frame),
        egui::StrokeKind::Inside,
    );
    if last > 0 {
        let track = Rect::from_min_max(
            egui::pos2(area.right() - bar, area.top() + 1.0),
            egui::pos2(area.right() - 1.0, area.bottom() - 1.0),
        );
        let mut pos = place.first as f32;
        let id = egui::Id::unique((id, "bar"));
        let (n, page) = (len as f32, fit as f32);
        if crate::scrollbar::bar(ui, id, track, true, n, page, 1.0, &mut pos) {
            place.first = (pos.round().max(0.0) as usize).min(last);
            ui.ctx().request_repaint();
        }
    }
    opened
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty() -> AddonsWindow {
        AddonsWindow {
            addons: Vec::new(),
            asks: Vec::new(),
            ..AddonsWindow::new()
        }
    }

    /// A window with addons read from these manifests' resources, at `https://a0.example`, ….
    fn with(resources: &[&str]) -> AddonsWindow {
        let mut w = empty();
        for (n, r) in resources.iter().enumerate() {
            let m = format!(
                r#"{{"id":"x","version":"1","name":"A{n}","types":["movie","series"],"idPrefixes":["tt"],"resources":{r},
                "catalogs":[{{"type":"movie","id":"top","extra":[{{"name":"search"}}]}}]}}"#
            );
            let a = addons::read(&format!("https://a{n}.example"), &m).unwrap();
            w.addons.push(a);
        }
        w
    }

    /// Answers what is asked at an address holding `part`, and says how many there were.
    fn answer(w: &mut AddonsWindow, part: &str, res: Result<&str, &str>) -> usize {
        let all = std::mem::take(&mut w.asks);
        let (now, later) = all.into_iter().partition(|a| a.url.contains(part));
        w.asks = later;
        let now: Vec<Ask> = now;
        let n = now.len();
        for a in now {
            let res = res.map(|s| s.as_bytes().to_vec());
            w.came(a.want, res.map_err(str::to_owned));
        }
        n
    }

    fn streams(w: &AddonsWindow) -> &Streams {
        let View::Browse(b) = &w.view else { panic!() };
        b.streams.as_ref().expect("the streams' view")
    }

    /// An addon read is only offered: nothing is added until the user says so.
    #[test]
    fn an_addon_is_offered_before_it_is_added() {
        let mut w = empty();
        w.add_link("https://a.example/manifest.json");
        assert_eq!(w.asks.len(), 1);
        let ask = w.asks.pop().unwrap();
        assert_eq!(ask.address(), "https://a.example/manifest.json");
        let m = br#"{"name":"A","resources":["subtitles"],"catalogs":[]}"#;
        w.came(ask.want, Ok(m.to_vec()));
        assert!(w.addons.is_empty() && w.offered.len() == 1 && w.waiting == 0);
        // One with nothing to use isn't even offered.
        w.offered.clear();
        w.add_link("https://t.example");
        let ask = w.asks.pop().unwrap();
        w.came(
            ask.want,
            Ok(br#"{"name":"T","resources":["addon_catalog"]}"#.to_vec()),
        );
        assert!(w.offered.is_empty() && w.note.contains("t.example"));
    }

    #[test]
    fn an_answer_to_a_view_left_is_dropped() {
        let mut w = empty();
        w.find_subtitles("Film.2020.mkv".into());
        w.ask_titles();
        let late = w.asks.pop().unwrap();
        w.ask_titles();
        let body = br#"{"metas":[{"id":"tt1","type":"movie","name":"Film"}]}"#.to_vec();
        w.came(late.want, Ok(body.clone()));
        let View::Finding(f) = &w.view else { panic!() };
        assert!(f.titles.is_empty() && w.waiting == 1);
        let now = w.asks.pop().unwrap();
        w.came(now.want, Ok(body));
        let View::Finding(f) = &w.view else { panic!() };
        assert_eq!(f.titles.len(), 1);
    }

    /// A search of every addon, then a film's streams from all that have any: one that fails or
    /// is still to answer holds nobody up, and the order is the list's whoever answers first.
    #[test]
    fn every_addon_is_asked_at_once() {
        let mut w = with(&[
            r#"["stream"]"#,
            r#"["stream","subtitles"]"#,
            r#"["stream"]"#,
        ]);
        w.open_all();
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b.search = "film".into();
        w.ask_entries(false);
        assert_eq!(w.asks.len(), 3);
        let of =
            |id: &str| format!(r#"{{"metas":[{{"id":"{id}","type":"movie","name":"{id}"}}]}}"#);
        answer(&mut w, "a1.", Ok(&of("tt2")));
        answer(&mut w, "a0.", Ok(&of("tt1")));
        answer(&mut w, "a2.", Ok(&of("tt1")));
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        let ids: Vec<&str> = b.entries.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(ids, ["tt1", "tt2"], "each once, in the list's order");

        // What the search left out of the two is asked for beside it.
        assert_eq!(answer(&mut w, "/meta/movie/tt", Err("none")), 2);
        assert!(w.note.is_empty());

        // No addon says more of it: straight on to its streams.
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b.place.chosen = Some(0);
        w.ask_videos();
        assert_eq!(w.asks.len(), 4, "three for streams, one for subtitles");
        answer(
            &mut w,
            "a2.example/stream",
            Ok(
                r#"{"streams":[{"name":"1080p two","url":"https://f.example/2.mp4"},{"infoHash":"x"}]}"#,
            ),
        );
        assert_eq!(streams(&w).list.len(), 1, "listed as it comes");
        answer(&mut w, "a1.example/stream", Err("no answer in time"));
        answer(
            &mut w,
            "a0.example/stream",
            Ok(r#"{"streams":[{"name":"1080p zero","url":"https://f.example/0.mp4"}]}"#),
        );
        assert!(w.note.is_empty() && w.waiting == 1);
        answer(&mut w, "/subtitles/", Ok(r#"{"subtitles":[]}"#));
        let names: Vec<&str> = streams(&w).list.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(names, ["1080p zero", "1080p two"]);
        assert!(w.note.contains("A1: no answer in time"));
    }

    fn browse(w: &mut AddonsWindow) -> &mut Browse {
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b
    }

    fn ids(w: &mut AddonsWindow) -> Vec<String> {
        browse(w).entries.iter().map(|e| e.id.clone()).collect()
    }

    fn asked(w: &AddonsWindow) -> Vec<&str> {
        w.asks.iter().map(|a| a.url.as_str()).collect()
    }

    /// Addons with a searchable catalogue each, of these genres (JSON), at `https://g0.example`, ….
    fn with_genres(genres: &[&str]) -> AddonsWindow {
        let mut w = empty();
        for (n, g) in genres.iter().enumerate() {
            let m = format!(
                r#"{{"name":"G{n}","resources":["catalog"],"types":["movie"],"catalogs":[
                {{"type":"movie","id":"new","extra":[{{"name":"genre","isRequired":true,"options":["2026","2025"]}}]}},
                {{"type":"movie","id":"top","extra":[{{"name":"search"}},{{"name":"skip"}},{{"name":"genre","options":{g}}}]}}]}}"#
            );
            let a = addons::read(&format!("https://g{n}.example"), &m).unwrap();
            w.addons.push(a);
            // Put before the anime by the user.
            let rows = ["new", "top"].map(|id| format!("G{n}|movie|{id}"));
            w.laid.order.extend(rows);
        }
        w
    }

    const FILMS: &str = r#"{"metas":[{"id":"x1","type":"movie","name":"One","genres":["War"]},
        {"id":"x2","type":"movie","name":"Two","genres":["Drama","action"]}]}"#;

    /// Every addon's genres are one list (a year is none), and one is browsed without a search,
    /// asked of the addons that have it, page after page.
    #[test]
    fn a_genre_of_every_addon_is_browsed_without_a_search() {
        let mut w = with_genres(&[r#"["War","Action"]"#, r#"["action","Sci-Fi"]"#]);
        w.open_all();
        assert_eq!(
            browse(&mut w).addon.catalogs[0].genres,
            ["Action", "Sci-Fi", "War"]
        );
        assert!(
            w.asks.is_empty() && !w.note.is_empty(),
            "nothing chosen yet"
        );
        w.told("genre=Action");
        assert!(w.note.is_empty());
        // Each by its own name for it.
        assert_eq!(
            asked(&w),
            [
                "https://g0.example/catalog/movie/top/genre=Action.json",
                "https://g1.example/catalog/movie/top/genre=action.json"
            ]
        );
        answer(&mut w, "g0.", Ok(FILMS));
        answer(&mut w, "g1.", Ok(r#"{"metas":[]}"#));
        // As the addon gave them, whatever genres it writes beside them.
        assert_eq!(ids(&mut w), ["x1", "x2"]);
        assert!(!browse(&mut w).end, "one had something new");
        w.ask_entries(true);
        assert_eq!(
            asked(&w),
            [
                "https://g0.example/catalog/movie/top/genre=Action&skip=2.json",
                "https://g1.example/catalog/movie/top/genre=action.json"
            ]
        );
        answer(&mut w, "g0.", Ok(FILMS));
        answer(&mut w, "g1.", Ok(r#"{"metas":[]}"#));
        assert!(ids(&mut w).len() == 2 && browse(&mut w).end);
        w.told("genre=War");
        assert_eq!(
            asked(&w),
            ["https://g0.example/catalog/movie/top/genre=War.json"]
        );
    }

    /// With only addons of streams, the genres are the titles' own catalogue's.
    #[test]
    fn genres_are_there_without_a_catalogue_addon() {
        let m = r#"{"name":"S","resources":["stream"],"types":["movie","series"],"catalogs":[]}"#;
        let mut w = empty();
        w.addons.push(addons::read("https://s.example", m).unwrap());
        w.open_all();
        let c = &browse(&mut w).addon.catalogs;
        let has = |n: usize, g: &str| c[n].genres.iter().any(|x| x == g);
        assert!(has(0, "Sci-Fi") && has(1, "Sci-Fi"));
        assert!(!has(0, "Talk-Show") && has(1, "Talk-Show"));
        w.told("genre=sci-fi");
        let at = format!("{}/catalog/movie/top/genre=Sci-Fi.json", addons::TITLES);
        assert_eq!(asked(&w), [at]);
    }

    /// A search of MyAnimeList's that found one, two anime of its ranking, and a voice.
    const RANKING: &str = r#"<tr><a href="https://myanimelist.net/anime/1/A"></a><h3 class="anime_ranking_h3"><a>Alpha</a></h3></tr>
        <tr><a href="https://myanimelist.net/anime/2/B"></a><h3 class="anime_ranking_h3"><a>Beta</a></h3></tr></html>"#;
    const ALPHA: &str = r#"<meta property="og:title" content="Alpha"><span itemprop="genre">Drama</span><p itemprop="description">Said.</p>
        <span>Episodes:</span> 3 </div><span itemprop="ratingValue">8.10</span></html>"#;
    const VOICES: &str = r#"<table class="js-anime-character-table">Main&nbsp;<table class="js-anime-character-va"><tr class="js-anime-character-va-lang">
        <a href="https://myanimelist.net/people/1/x">Ichinose, Kana</a><div class="js-anime-character-language">Japanese </div>
        <img data-src="https://cdn.myanimelist.net/r/42x62/images/voiceactors/3/8.jpg?s=1"></tr></table></table></html>"#;

    /// A stream addon that knows Kitsu's numbers, and one with a catalogue of anime.
    fn on_anime(genre: &str) -> AddonsWindow {
        let mut w = empty();
        for (at, m) in [
            (
                "https://s.example",
                r#"{"name":"S","resources":["stream"],"types":["anime","series"],"idPrefixes":["tt","kitsu"],"catalogs":[]}"#,
            ),
            (
                "https://k.example",
                r#"{"name":"K","resources":["catalog"],"types":["anime"],"catalogs":[{"type":"anime","id":"list","extra":[{"name":"search"},{"name":"genre","options":["Action","Mecha"]},{"name":"skip"}]}]}"#,
            ),
        ] {
            w.addons.push(addons::read(at, m).unwrap());
        }
        w.open_all();
        w.told("catalog=0");
        w.told(&format!("genre={genre}"));
        w
    }

    #[test]
    fn anime_are_listed_by_myanimelist_beside_the_addons() {
        let mut w = on_anime("action");
        let c = browse(&mut w).addon.catalogs[0].clone();
        assert_eq!((c.kind.as_str(), c.genres[0].as_str()), ("anime", "TV"));
        assert!(c.genres.iter().any(|g| g == "Mecha"));
        let own =
            r#"{"metas":[{"id":"kitsu:9","type":"series","name":"ALPHA","genres":["Action"]}]}"#;
        assert_eq!(
            answer(&mut w, "k.example/catalog/anime/list/genre=Action", Ok(own)),
            1
        );
        assert_eq!(answer(&mut w, "myanimelist.net/anime.php", Ok(RANKING)), 1);
        assert_eq!(ids(&mut w), ["kitsu:9", "mal:2"], "each once");
        // Its own lists, which no addon has; then what no list is of.
        w.told("genre=upcoming");
        assert_eq!(
            asked(&w),
            ["https://myanimelist.net/topanime.php?type=upcoming&limit=0"]
        );
        assert_eq!(answer(&mut w, "topanime", Ok(RANKING)), 1);
        assert_eq!(ids(&mut w), ["mal:1", "mal:2"]);
        w.ask_entries(true);
        assert_eq!(
            asked(&w),
            ["https://myanimelist.net/topanime.php?type=upcoming&limit=2"]
        );
        w.asks.clear();
        w.told("genre=tv,movie");
        assert!(w.asks.is_empty() && !w.note.is_empty());
        // One that fails is named.
        w.told("genre=ova");
        answer(&mut w, "topanime", Err("down"));
        assert!(w.note.contains("MyAnimeList: down"), "{}", w.note);
    }

    /// An addon's own catalogue of anime has them too, and is asked only for its own.
    #[test]
    fn an_addons_anime_have_myanimelists_genres() {
        let mut w = on_anime("action");
        w.go(View::List);
        w.asks.clear();
        w.place.chosen = Some(1);
        w.open_addon();
        assert_eq!(asked(&w), ["https://k.example/catalog/anime/list.json"]);
        w.asks.clear();
        w.told("genre=mecha");
        assert_eq!(
            asked(&w),
            ["https://k.example/catalog/anime/list/genre=Mecha.json"]
        );
        w.asks.clear();
        w.told("genre=upcoming");
        assert_eq!(
            asked(&w),
            ["https://myanimelist.net/topanime.php?type=upcoming&limit=0"]
        );
    }

    #[test]
    fn info_of_an_anime_comes_from_myanimelist() {
        let mut w = on_anime("action");
        let own = r#"{"metas":[{"id":"kitsu:9","type":"series","name":"Alpha","imdbRating":"7.0","genres":["Action"]}]}"#;
        answer(&mut w, "k.example", Ok(own));
        w.asks.clear();
        w.told("info=0");
        let kitsu = r#"{"meta":{"id":"kitsu:9","type":"series","name":"Alpha","description":"Own.","runtime":"24 min"}}"#;
        assert_eq!(
            answer(
                &mut w,
                "anime-kitsu.strem.fun/meta/anime/kitsu%3A9.json",
                Ok(kitsu)
            ),
            1
        );
        let found = r#"{"categories":[{"type":"anime","items":[{"id":1,"name":"Alpha"}]}]}"#;
        assert_eq!(
            answer(&mut w, "prefix.json?type=anime&keyword=Alpha", Ok(found)),
            1
        );
        assert_eq!(answer(&mut w, "/anime/1/_/characters", Ok(VOICES)), 1);
        assert_eq!(answer(&mut w, "myanimelist.net/anime/1", Ok(ALPHA)), 1);
        let i = browse(&mut w).info.as_ref().unwrap();
        assert_eq!(
            (i.entry.id.as_str(), i.entry.rating.as_str()),
            ("kitsu:9", "MAL 8.10")
        );
        assert_eq!(
            (i.entry.genres.join(","), i.entry.about.as_str()),
            ("Drama".into(), "Own.")
        );
        let m = i.meta.as_ref().unwrap();
        assert_eq!(
            (m.cast[0].name.as_str(), m.runtime.as_str()),
            ("Kana Ichinose", "24 min")
        );
        assert!(
            m.cast[0]
                .photo
                .as_ref()
                .unwrap()
                .ends_with("/images/voiceactors/3/8.jpg")
        );
        assert!(w.waiting == 0 && !w.listing);
        // MyAnimeList is down: what the addons say stays.
        w.told("info=0");
        answer(&mut w, "anime-kitsu", Ok(kitsu));
        answer(&mut w, "prefix.json", Err("down"));
        assert_eq!(
            browse(&mut w).info.as_ref().unwrap().entry.rating,
            "IMDb 7.0"
        );
        assert!(w.waiting == 0 && w.note.contains("MyAnimeList: down"));
    }

    /// Streams are asked by the entry's own number where an addon takes it, else by Kitsu's.
    #[test]
    fn an_animes_streams_are_asked_by_its_own_number() {
        let mut w = on_anime("upcoming");
        let m = r#"{"name":"M","resources":["stream"],"types":["anime"],"idPrefixes":["mal","kitsu"],"catalogs":[]}"#;
        w.addons.push(addons::read("https://m.example", m).unwrap());
        answer(&mut w, "topanime", Ok(RANKING));
        w.told("choose=0");
        let kitsu = r#"{"meta":{"id":"kitsu:9","type":"series","videos":[{"id":"kitsu:9:1","title":"One"},{"id":"kitsu:9:2","title":"Two"}]}}"#;
        assert_eq!(
            answer(
                &mut w,
                "anime-kitsu.strem.fun/meta/anime/mal%3A1.json",
                Ok(kitsu)
            ),
            1
        );
        assert!(w.asks.is_empty(), "the episodes are here");
        w.told("choose=1");
        let mut all = asked(&w);
        all.sort_unstable();
        assert_eq!(
            all,
            [
                "https://m.example/stream/anime/mal%3A1%3A2.json",
                "https://s.example/stream/anime/kitsu%3A9%3A2.json"
            ]
        );
    }

    #[test]
    fn myanimelist_lists_the_episodes_no_addon_does() {
        let mut w = on_anime("upcoming");
        answer(&mut w, "topanime", Ok(RANKING));
        w.told("choose=0");
        answer(&mut w, "anime-kitsu", Err("down"));
        assert_eq!(asked(&w), ["https://myanimelist.net/anime/1"]);
        answer(&mut w, "myanimelist", Ok(ALPHA));
        let o = browse(&mut w).open.as_ref().unwrap();
        let ids: Vec<&str> = o.videos.iter().map(|v| v.id.as_str()).collect();
        assert_eq!(ids, ["mal:1:1", "mal:1:2", "mal:1:3"]);
        assert!(o.about.ends_with("Said."), "{}", o.about);
        // It too is down: the entry itself is what is played.
        w.told("choose=0");
        browse(&mut w).open = None;
        w.told("choose=0");
        answer(&mut w, "anime-kitsu", Err("down"));
        answer(&mut w, "myanimelist", Err("down"));
        assert_eq!(browse(&mut w).open.as_ref().unwrap().videos[0].id, "mal:1");
    }

    /// A genre chosen over a search's results leaves those of it, asking nothing again. Genres a
    /// search leaves out are asked for, title by title, and nobody waits for them.
    #[test]
    fn a_genre_filters_the_results_of_a_search() {
        let mut w = with_genres(&[r#"["War","Action"]"#]);
        w.told("search=film");
        assert_eq!(
            asked(&w),
            ["https://g0.example/catalog/movie/top/search=film.json"]
        );
        answer(&mut w, "g0.", Ok(FILMS));
        browse(&mut w).place.chosen = Some(1);
        w.told("genre=Action");
        assert_eq!(ids(&mut w), ["x2"]);
        assert_eq!(browse(&mut w).place.chosen, Some(0), "the same film");
        w.told("genre=");
        assert_eq!(ids(&mut w), ["x1", "x2"]);
        assert!(w.asks.is_empty());

        w.told("search=other");
        let bare = r#"{"metas":[{"id":"tt1","type":"movie","name":"A"},{"id":"tt2","type":"movie","name":"B"}]}"#;
        answer(&mut w, "g0.", Ok(bare));
        assert!(w.waiting == 0 && w.asks.len() == 2);
        w.told("genre=War");
        assert!(ids(&mut w).is_empty() && w.note.is_empty());
        let more = r#"{"meta":{"id":"tt2","genres":["War"],"imdbRating":"7.8"}}"#;
        assert_eq!(answer(&mut w, "/meta/movie/tt2.json", Ok(more)), 1);
        assert_eq!(answer(&mut w, "/meta/movie/tt1.json", Err("no answer")), 1);
        assert_eq!(ids(&mut w), ["tt2"]);
        assert_eq!(browse(&mut w).entries[0].rating, "IMDb 7.8");
        assert!(w.note.is_empty() && w.asks.is_empty(), "asked once");
    }

    /// Several genres: an addon is asked for each, and what is listed is of them all; the
    /// drop-down's first row is every genre again.
    #[test]
    fn several_genres_are_chosen_at_once() {
        let mut w = with_genres(&[r#"["Action","Drama","War"]"#]);
        w.open_all();
        let at = |g: &str| format!("https://g0.example/catalog/movie/top/genre={g}.json");
        let all = |b: &Browse| genres_said(&b.genres, "All genres");
        assert_eq!(all(browse(&mut w)), "All genres");
        assert!(browse(&mut w).press_genre(3));
        w.ask_entries(false);
        assert_eq!(asked(&w), [at("War")]);
        assert_eq!(all(browse(&mut w)), "War");
        w.asks.clear();
        assert!(browse(&mut w).press_genre(1));
        w.ask_entries(false);
        assert_eq!(asked(&w), [at("Action"), at("War")]);
        assert_eq!(all(browse(&mut w)), "Action, War");
        // x3 came for both, though it names one; x4 names none.
        let action = r#"{"metas":[{"id":"x1","type":"movie","name":"1","genres":["Action"]},
            {"id":"x2","type":"movie","name":"2","genres":["war","Action"]},
            {"id":"x3","type":"movie","name":"3","genres":["Action"]},
            {"id":"x4","type":"movie","name":"4"}]}"#;
        let war = r#"{"metas":[{"id":"x3","type":"movie","name":"3","genres":["Action"]},
            {"id":"x5","type":"movie","name":"5","genres":["War"]}]}"#;
        answer(&mut w, "Action", Ok(action));
        assert_eq!(ids(&mut w), ["x2", "x4"]);
        answer(&mut w, "War", Ok(war));
        assert_eq!(ids(&mut w), ["x2", "x3", "x4"]);
        // The next page of each goes on from its own.
        w.ask_entries(true);
        assert_eq!(asked(&w), [at("Action&skip=4"), at("War&skip=2")]);
        w.asks.clear();
        assert!(browse(&mut w).press_genre(1) && browse(&mut w).press_genre(0));
        assert!(browse(&mut w).genres.is_empty());
        w.ask_entries(false);
        assert!(w.asks.is_empty() && ids(&mut w).is_empty() && !w.note.is_empty());
    }

    /// Every one chosen leaves a search's results; none, and all are back.
    #[test]
    fn several_genres_filter_the_results_of_a_search() {
        let mut w = with_genres(&[r#"["Action","Drama","War"]"#]);
        w.told("search=film");
        answer(&mut w, "g0.", Ok(FILMS));
        let b = browse(&mut w);
        assert!(!b.press_genre(1) && !b.press_genre(2));
        assert_eq!(ids(&mut w), ["x2"], "Drama and action");
        assert!(!browse(&mut w).press_genre(3));
        assert!(ids(&mut w).is_empty(), "nothing is of all three");
        assert!(!browse(&mut w).press_genre(0));
        assert_eq!(ids(&mut w), ["x1", "x2"]);
        assert!(w.asks.is_empty());
        // Chosen before the search: it asks for the words alone.
        browse(&mut w).press_genre(3);
        browse(&mut w).search = "other".into();
        w.ask_entries(false);
        assert_eq!(
            asked(&w),
            ["https://g0.example/catalog/movie/top/search=other.json"]
        );
        answer(&mut w, "g0.", Ok(FILMS));
        assert_eq!(ids(&mut w), ["x1"]);
    }

    /// The genres' list stays open while they are ticked, by the keys here, and Escape closes it
    /// and not the window.
    #[test]
    fn the_genres_list_stays_open_as_they_are_ticked() {
        let mut w = with_genres(&[r#"["Action","Drama","War"]"#]);
        w.open_all();
        let ctx = egui::Context::default();
        let mut t = 0.0;
        let mut frame = |w: &mut AddonsWindow, key: Option<(egui::Key, egui::Modifiers)>| {
            t += 0.1;
            let input = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
                events: key
                    .map(|(key, modifiers)| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    })
                    .into_iter()
                    .collect(),
                ..Default::default()
            };
            let mut escape = false;
            let mut out = ctx.run_ui(input, |ui| {
                let _ = w.show_entries(ui, Pos2::ZERO);
                escape = winui::escape_pressed(ui);
            });
            out.textures_delta.clear();
            escape
        };
        let none = egui::Modifiers::NONE;
        frame(&mut w, None);
        // The search box, its button, then the genres.
        for _ in 0..3 {
            frame(&mut w, Some((egui::Key::Tab, none)));
        }
        frame(&mut w, Some((egui::Key::F4, none)));
        for key in [egui::Key::ArrowDown, egui::Key::Space] {
            frame(&mut w, Some((key, none)));
        }
        let chosen = |w: &mut AddonsWindow| genres_said(&browse(w).genres, "");
        assert_eq!(chosen(&mut w), "Action");
        for key in [egui::Key::ArrowDown, egui::Key::ArrowDown, egui::Key::Enter] {
            frame(&mut w, Some((key, none)));
        }
        assert_eq!(chosen(&mut w), "Action, War");
        assert!(
            !frame(&mut w, Some((egui::Key::Escape, none))),
            "the list's"
        );
        frame(&mut w, None);
        assert!(
            frame(&mut w, Some((egui::Key::Escape, none))),
            "the window's"
        );
    }

    #[test]
    fn a_row_says_genres_year_and_rating() {
        let all = addons::entries(
            r#"{"metas":[{"id":"1","type":"movie","name":"A","releaseInfo":"1999","genres":["Action","Sci-Fi"],"imdbRating":"7.8"},
            {"id":"2","type":"movie","name":"B","imdbRating":"5"},{"id":"3","type":"movie","name":"C"}]}"#,
        )
        .unwrap();
        assert_eq!(
            entry_lines(&all[0]),
            ["Action, Sci-Fi", "1999  -  IMDb 7.8"]
        );
        assert_eq!(entry_said(&all[0]), "A  Action, Sci-Fi  1999  -  IMDb 7.8");
        assert_eq!(
            (entry_said(&all[1]), entry_said(&all[2])),
            ("B  IMDb 5".into(), "C".into())
        );
    }

    /// The cards shown, and no others, ask for their pictures, once each; the wheel moves them,
    /// and near their end the next page is asked for, once.
    #[test]
    fn cards_shown_ask_for_their_pictures() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.told("genre=War");
        w.told("search=");
        w.told("genre=War");
        let films: Vec<String> = (0..40)
            .map(|n| {
                format!(r#"{{"id":"x{n}","type":"movie","name":"{n}","poster":"https://p.example/{n}.jpg"}}"#)
            })
            .collect();
        answer(
            &mut w,
            "g0.",
            Ok(&format!(r#"{{"metas":[{}]}}"#, films.join(","))),
        );
        w.asks.clear();
        let ctx = egui::Context::default();
        let frame = |w: &mut AddonsWindow, t: f64, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                time: Some(t),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _ = w.show_entries(ui, Pos2::ZERO);
            });
            out.textures_delta.clear();
        };
        frame(&mut w, 0.0, vec![]);
        frame(
            &mut w,
            0.1,
            vec![egui::Event::PointerMoved(egui::pos2(100.0, 200.0))],
        );
        let (across, _) = columns(W);
        assert_eq!(asked(&w).len(), 2 * across, "two rows of them");
        assert_eq!(asked(&w)[5], "https://p.example/5.jpg");
        let url = "https://p.example/0.jpg".to_owned();
        w.picture_came(
            url.clone(),
            Ok(egui::ColorImage::filled([2, 3], egui::Color32::RED)),
        );
        frame(&mut w, 0.15, vec![]);
        assert!(matches!(w.pictures[&url], Picture::Shown(..)));
        let wheel = egui::Event::MouseWheel {
            source: egui::MouseWheelSource::Unknown,
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -2.0 * (CARD_H + GAP)),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
        };
        frame(&mut w, 0.2, vec![wheel]);
        for n in 0..60 {
            frame(&mut w, 0.22 + 0.016 * f64::from(n), vec![]);
        }
        let at = browse(&mut w).place.scroll;
        assert!((at - 2.0 * (CARD_H + GAP)).abs() < 2.0, "{at}");
        assert_eq!(asked(&w).len(), 4 * across);
        let wheel = |w: &mut AddonsWindow, from: f64| {
            let wheel = egui::Event::MouseWheel {
                source: egui::MouseWheelSource::Unknown,
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -4000.0),
                phase: egui::TouchPhase::Move,
                modifiers: egui::Modifiers::NONE,
            };
            frame(w, from, vec![wheel]);
            for n in 0..60 {
                frame(w, from + 0.02 + 0.016 * f64::from(n), vec![]);
            }
        };
        wheel(&mut w, 2.0);
        let page = |w: &AddonsWindow| asked(w).iter().filter(|u| u.contains("skip=40")).count();
        assert_eq!(page(&w), 1);
        // It gives the same ones: that was the end.
        let same = format!(r#"{{"metas":[{}]}}"#, films.join(","));
        answer(&mut w, "skip=40", Ok(&same));
        wheel(&mut w, 4.0);
        assert_eq!(page(&w), 0);
    }

    const HEAT: &str = r#"{"meta":{"id":"tt1","type":"movie","name":"Heat","releaseInfo":"1995","runtime":"170 min",
        "cast":["Ann Actor","Bob Player"],"director":["Dee Rector"],"genres":["Crime"],"imdbRating":"8.3","description":"Long."}}"#;

    const EVERYONE: &str = r#"{"results":{"bindings":[
        {"nameLabel":{"value":"Di Star"},"known":{"value":"2"}},
        {"nameLabel":{"value":"bob player"},"known":{"value":"5"},"photo":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/B.jpg"}},
        {"nameLabel":{"value":"Cy Star"},"known":{"value":"4"}}]}}"#;

    fn cast_said(b: &Browse) -> String {
        let m = b.info.as_ref().unwrap().meta.as_ref().unwrap();
        let all: Vec<&str> = m.cast.iter().map(|c| c.name.as_str()).collect();
        all.join(", ")
    }

    /// The information of the first of two entries, from the titles' own catalogue.
    fn on_info() -> AddonsWindow {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.told("search=heat");
        let two = r#"{"metas":[{"id":"tt1","type":"movie","name":"Heat"},{"id":"x2","type":"movie","name":"Two","genres":["War"]}]}"#;
        answer(&mut w, "g0.", Ok(two));
        w.asks.clear();
        w.told("info=0");
        assert_eq!(
            asked(&w),
            [format!("{}/meta/movie/tt1.json", addons::TITLES)]
        );
        assert_eq!(answer(&mut w, "/meta/", Ok(HEAT)), 1);
        // Two actors are few.
        assert_eq!(asked(&w), [addons::cast_url("tt1").unwrap()]);
        w
    }

    /// Info of an entry says all an addon does, and goes back to the list, or on to its videos.
    #[test]
    fn info_says_all_there_is_of_an_entry() {
        let mut w = on_info();
        assert!(w.waiting == 0 && w.note.is_empty());
        let i = browse(&mut w).info.as_ref().unwrap();
        let m = i.meta.as_ref().unwrap();
        assert_eq!((m.cast.len(), m.director[0].as_str()), (2, "Dee Rector"));
        assert_eq!(m.runtime, "170 min");
        assert_eq!(i.entry.said(), "1995 - Crime - IMDb 8.3\nLong.");
        w.ask_videos();
        let b = browse(&mut w);
        assert!(b.info.is_some() && b.open.as_ref().unwrap().entry.as_ref().unwrap().id == "tt1");
        // Nobody knows it: that is said.
        b.open = None;
        w.asks.clear();
        w.told("info=1");
        assert!(w.asks.is_empty() && !w.note.is_empty());
    }

    /// A click on an actor lists the films and series they are in, those that say so first; Back
    /// is the information again, then the list it came from.
    #[test]
    fn an_actor_s_films_and_series_are_listed() {
        let mut w = on_info();
        w.open_actor(9);
        assert!(browse(&mut w).info.is_some(), "no such actor");
        let everyone = std::mem::take(&mut w.asks).pop().unwrap();
        w.told("actor=0");
        let at =
            |base: &str, kind: &str| format!("{base}/catalog/{kind}/top/search=Ann%20Actor.json");
        assert_eq!(
            asked(&w),
            [
                at("https://g0.example", "movie"),
                at(addons::TITLES, "movie"),
                at(addons::TITLES, "series")
            ]
        );
        answer(&mut w, "g0.", Ok(r#"{"metas":[]}"#));
        let films = r#"{"metas":[{"id":"tt7","type":"movie","name":"About Ann","genres":["Drama"],"cast":["Cy"]},
            {"id":"tt1","type":"movie","name":"Heat","genres":["Crime"],"cast":["Ann Actor"]}]}"#;
        let series = r#"{"metas":[{"id":"tt9","type":"series","name":"Show","genres":["Crime"],"cast":["ann actor"]}]}"#;
        answer(&mut w, "/movie/", Ok(films));
        answer(&mut w, "/series/", Ok(series));
        assert_eq!(ids(&mut w), ["tt1", "tt9", "tt7"]);
        assert!(w.waiting == 0 && w.note.is_empty());
        // Genres part them too, and one opens as anywhere.
        w.told("genre=crime");
        assert_eq!(ids(&mut w), ["tt1", "tt9"]);
        browse(&mut w).place.chosen = Some(1);
        w.ask_videos();
        assert!(
            asked(&w)
                .iter()
                .any(|u| u.ends_with("/meta/series/tt9.json"))
        );
        let b = browse(&mut w);
        b.open = None;
        assert_eq!(b.actor, "Ann Actor");
        // The rest of the cast comes late: Back still finds it there.
        w.came(everyone.want, Ok(EVERYONE.into()));
        let behind = browse(&mut w).behind.take().unwrap();
        assert_eq!(
            cast_said(&behind),
            "Ann Actor, Bob Player, Cy Star, Di Star"
        );
        assert_eq!(behind.entries.len(), 2);
    }

    /// The entries' list drawn once more, after `events`.
    fn drawn(ctx: &egui::Context, w: &mut AddonsWindow, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            time: Some(ctx.input(|i| i.time) + 0.05),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let _ = w.show_entries(ui, Pos2::ZERO);
        });
        out.textures_delta.clear();
    }

    fn mouse(pos: Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// Films found, their list drawn.
    fn on_films() -> (egui::Context, AddonsWindow) {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.told("search=film");
        answer(&mut w, "g0.", Ok(FILMS));
        let ctx = egui::Context::default();
        drawn(&ctx, &mut w, vec![]);
        (ctx, w)
    }

    /// On that card of the first row, off its buttons.
    fn on_card(n: f32) -> Pos2 {
        egui::pos2(12.0 + n * columns(W).1 + 20.0, UNDER_BAR + 40.0)
    }

    /// A right click chooses the row and opens its menu, whose Info is the entry's.
    #[test]
    fn a_right_click_on_an_entry_opens_its_menu() {
        let (ctx, mut w) = on_films();
        let (pos, right) = (on_card(1.0), egui::PointerButton::Secondary);
        drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(pos)]);
        drawn(&ctx, &mut w, vec![mouse(pos, right, true)]);
        assert_eq!(browse(&mut w).place.chosen, Some(1));
        drawn(&ctx, &mut w, vec![mouse(pos, right, false)]);
        assert_eq!(w.menu, Some(pos));
        drawn(&ctx, &mut w, vec![]);
        assert!(browse(&mut w).info.is_none() && browse(&mut w).open.is_none());
        for key in [egui::Key::ArrowDown, egui::Key::Enter] {
            let key = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            drawn(&ctx, &mut w, vec![key]);
        }
        assert!(w.menu.is_none());
        assert_eq!(browse(&mut w).info.as_ref().unwrap().entry.id, "x2");
    }

    /// The hand moves a little between the press and the release: still a right click.
    #[test]
    fn a_right_click_that_moves_opens_the_menu() {
        let (ctx, mut w) = on_films();
        let (pos, right) = (on_card(0.0), egui::PointerButton::Secondary);
        let to = pos + egui::vec2(14.0, 3.0);
        drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(pos)]);
        drawn(&ctx, &mut w, vec![mouse(pos, right, true)]);
        drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(to)]);
        drawn(&ctx, &mut w, vec![mouse(to, right, false)]);
        assert_eq!((browse(&mut w).place.chosen, w.menu), (Some(0), Some(to)));
    }

    /// A quick right click on another row while the menu is open: the menu is that row's then.
    #[test]
    fn a_right_click_beside_an_open_menu_opens_it_there() {
        let (ctx, mut w) = on_films();
        let right = egui::PointerButton::Secondary;
        for n in [0.0, 1.0] {
            let pos = on_card(n);
            let click = vec![
                egui::Event::PointerMoved(pos),
                mouse(pos, right, true),
                mouse(pos, right, false),
            ];
            drawn(&ctx, &mut w, click);
            assert_eq!(w.menu, Some(pos), "row {n}");
            drawn(&ctx, &mut w, vec![]);
            assert_eq!(w.menu, Some(pos), "row {n}, still open");
        }
        assert_eq!(browse(&mut w).place.chosen, Some(1));
    }

    /// The Info button opens what the menu's Info does, once an entry is chosen.
    #[test]
    fn the_info_button_opens_the_chosen_entry() {
        let (ctx, mut w) = on_films();
        let press = |w: &mut AddonsWindow| {
            let (at, left) = (egui::pos2(371.0, H - 23.0), egui::PointerButton::Primary);
            drawn(&ctx, w, vec![egui::Event::PointerMoved(at)]);
            drawn(&ctx, w, vec![mouse(at, left, true)]);
            drawn(&ctx, w, vec![mouse(at, left, false)]);
        };
        press(&mut w);
        assert!(browse(&mut w).info.is_none(), "nothing is chosen");
        browse(&mut w).place.chosen = Some(1);
        drawn(&ctx, &mut w, vec![]);
        press(&mut w);
        assert_eq!(browse(&mut w).info.as_ref().unwrap().entry.id, "x2");
    }

    fn click(ctx: &egui::Context, w: &mut AddonsWindow, at: Pos2) {
        drawn(ctx, w, vec![egui::Event::PointerMoved(at)]);
        drawn(ctx, w, vec![mouse(at, egui::PointerButton::Primary, true)]);
        drawn(ctx, w, vec![mouse(at, egui::PointerButton::Primary, false)]);
    }

    /// A click on a card shows its information; one on its Play button what can be played.
    #[test]
    fn a_card_opens_and_its_play_button_plays() {
        let (ctx, mut w) = on_films();
        click(&ctx, &mut w, on_card(1.0));
        assert_eq!(browse(&mut w).info.as_ref().unwrap().entry.id, "x2");
        let (ctx, mut w) = on_films();
        let middle = on_card(0.0) + egui::vec2(CARD_W / 2.0 - 20.0, POSTER_H / 2.0 - 36.0);
        click(&ctx, &mut w, middle);
        let b = browse(&mut w);
        assert!(b.info.is_none() && b.open.is_some());
    }

    fn board_drawn(ctx: &egui::Context, w: &mut AddonsWindow, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            time: Some(ctx.input(|i| i.time) + 0.05),
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let _ = w.show_board(ui, Pos2::ZERO);
        });
        out.textures_delta.clear();
    }

    /// The Board has a row for each catalogue that lists something and MyAnimeList's lists, asks
    /// for those in sight alone, and leaves out the empty ones.
    #[test]
    fn the_board_asks_for_the_rows_in_sight() {
        let mut w = with_genres(&[r#"["War"]"#, r#"["War"]"#]);
        w.addons[1].off = true;
        w.open_board();
        assert!(browse(&mut w).on_board() && w.asks.is_empty() && w.note.is_empty());
        let titles: Vec<&str> = w.board.rows.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(
            titles[..3],
            ["New - Movie", "Top - Movie", "Continue Watching"]
        );
        assert_eq!(titles.len(), 2 + 11);
        let ctx = egui::Context::default();
        board_drawn(&ctx, &mut w, vec![]);
        board_drawn(&ctx, &mut w, vec![]);
        let far = asked(&w).len();
        assert!((2..=3).contains(&far), "{:?}", asked(&w));
        assert_eq!(
            asked(&w)[0],
            "https://g0.example/catalog/movie/new/genre=2026.json"
        );
        answer(&mut w, "/new/", Ok(r#"{"metas":[]}"#));
        assert!(!w.board.rows[0].on(""));
        answer(&mut w, "/top", Ok(FILMS));
        assert_eq!(w.board.rows[1].entries.len(), 2);
        // Back from the addons' list: what the rows have is still there.
        w.go(View::List);
        w.addons[1].off = false;
        w.open_board();
        assert_eq!((w.board.rows.len(), w.board.rows[1].entries.len()), (15, 2));
    }

    /// Not moved by the user, the anime come before the addons' rows: what airs now first, the
    /// best of all time last of them.
    #[test]
    fn the_anime_lead_the_board() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.laid.order.clear();
        w.open_board();
        let ids: Vec<&str> = w.board.rows.iter().map(|x| x.catalog.id.as_str()).collect();
        assert_eq!(ids[..3], [WATCHED, "Airing Now", "Upcoming"]);
        assert_eq!(ids[10..], ["Top Anime", "new", "top"]);
    }

    /// A row that failed is asked for again only when the user says so.
    #[test]
    fn a_row_that_fails_waits_to_be_tried_again() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        let ctx = egui::Context::default();
        board_drawn(&ctx, &mut w, vec![]);
        answer(&mut w, "/new/", Err("down"));
        w.asks.clear();
        board_drawn(&ctx, &mut w, vec![]);
        assert!(w.board.rows[0].failed && !asked(&w).iter().any(|u| u.contains("/new/")));
        let again = egui::pos2(60.0, UNDER_BAR + HEAD_H + 64.0);
        let left = egui::PointerButton::Primary;
        board_drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(again)]);
        board_drawn(&ctx, &mut w, vec![mouse(again, left, true)]);
        board_drawn(&ctx, &mut w, vec![mouse(again, left, false)]);
        board_drawn(&ctx, &mut w, vec![]);
        assert!(asked(&w).iter().any(|u| u.contains("/new/")));
    }

    /// See All, a genre and a search leave the Board, and Back returns to it.
    #[test]
    fn back_returns_to_the_board() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        w.see_all(1);
        assert_eq!(asked(&w), ["https://g0.example/catalog/movie/top.json"]);
        assert!(!browse(&mut w).on_board());
        w.back();
        assert!(browse(&mut w).on_board());
        w.asks.clear();
        // A list of MyAnimeList's.
        w.see_all(3);
        assert!(asked(&w)[0].contains("status=1"), "{:?}", asked(&w));
        w.back();
        assert!(browse(&mut w).on_board());
        w.asks.clear();
        browse(&mut w).search = "film".into();
        w.ask_entries(false);
        assert!(asked(&w)[0].contains("/top/search=film"));
        assert!(asked(&w).last().unwrap().contains("myanimelist"));
        assert!(!browse(&mut w).on_board());
        w.back();
        let b = browse(&mut w);
        assert!(b.on_board() && b.search.is_empty());
    }

    /// What is typed is searched for once the typing rests, and never a number half typed.
    #[test]
    fn typing_searches_by_itself() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        let ctx = egui::Context::default();
        for (typed, searched) in [("fi", false), ("film", true), ("tt0133093", false)] {
            browse(&mut w).search = typed.into();
            browse(&mut w).asked.clear();
            w.asks.clear();
            w.typed = Some(ctx.input(|i| i.time));
            board_drawn(&ctx, &mut w, vec![]);
            assert!(!asked(&w).iter().any(|u| u.contains("search=")), "too soon");
            for _ in 0..14 {
                board_drawn(&ctx, &mut w, vec![]);
            }
            let did = asked(&w).iter().any(|u| u.contains("search="));
            assert_eq!(did, searched, "{typed}");
        }
    }

    /// What is played leads the Board, once, with how far it is through a series, and a click
    /// there goes straight to its streams; Back is the Board.
    #[test]
    fn the_board_goes_on_from_what_was_played() {
        let mut w = with(&[r#"["stream"]"#]);
        w.open_board();
        let e = Entry {
            id: "tt9".to_owned(),
            kind: "series".to_owned(),
            name: "Show".to_owned(),
            ..Entry::default()
        };
        w.step_in(e, "");
        let of = |n: usize| Video {
            id: format!("tt9:1:{n}"),
            title: format!("1x0{n}"),
            ..Video::default()
        };
        let b = browse(&mut w);
        b.open = Some(Opened {
            entry: b.entries.first().cloned(),
            videos: (1..5).map(of).collect(),
            place: Place {
                chosen: Some(1),
                ..Place::default()
            },
            ..Opened::default()
        });
        w.played();
        assert_eq!(w.watched[0].video, "tt9:1:2");
        assert_eq!(w.watched[0].part, Some(0.5));
        w.open_board();
        w.asks.clear();
        let ctx = egui::Context::default();
        let at = egui::pos2(12.0 + CARD_W / 2.0, UNDER_BAR + HEAD_H + POSTER_H / 2.0);
        let left = egui::PointerButton::Primary;
        board_drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(at)]);
        board_drawn(&ctx, &mut w, vec![mouse(at, left, true)]);
        board_drawn(&ctx, &mut w, vec![mouse(at, left, false)]);
        let all = asked(&w).join(" ");
        assert!(
            all.contains("/stream/series/tt9%3A1%3A2") || all.contains("/stream/series/tt9:1:2"),
            "{all}"
        );
        assert!(browse(&mut w).direct && browse(&mut w).streams.is_some());
    }

    /// The arrows of a row move it by a screen and back, a drag moves it under the hand, and
    /// neither opens a card.
    #[test]
    fn a_row_of_the_board_moves() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        let films: Vec<String> = (0..40)
            .map(|n| format!(r#"{{"id":"x{n}","type":"movie","name":"{n}"}}"#))
            .collect();
        let films = format!(r#"{{"metas":[{}]}}"#, films.join(","));
        w.board.rows[0].came(Ok(films.into_bytes()));
        let ctx = egui::Context::default();
        let rest = |w: &mut AddonsWindow| {
            for _ in 0..60 {
                board_drawn(&ctx, w, vec![]);
            }
            w.board.rows[0].scroll.at
        };
        rest(&mut w);
        let left = egui::PointerButton::Primary;
        let click = |w: &mut AddonsWindow, name: &str| {
            let id = egui::Id::unique(("addons-move", "New - Movie", "", name));
            let at = ctx.read_response(id).expect("the arrow").rect.center();
            board_drawn(&ctx, w, vec![egui::Event::PointerMoved(at)]);
            board_drawn(&ctx, w, vec![mouse(at, left, true)]);
            board_drawn(&ctx, w, vec![mouse(at, left, false)]);
        };
        click(&mut w, "Next");
        let step = CARD_W + GAP;
        assert_eq!(rest(&mut w), 5.0 * step, "five fit");
        click(&mut w, "Previous");
        assert_eq!(rest(&mut w), 0.0);
        let at = |x: f32| egui::pos2(x, UNDER_BAR + HEAD_H + 40.0);
        board_drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(at(400.0))]);
        board_drawn(&ctx, &mut w, vec![mouse(at(400.0), left, true)]);
        for x in [350.0, 300.0, 200.0] {
            board_drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(at(x))]);
        }
        board_drawn(&ctx, &mut w, vec![mouse(at(200.0), left, false)]);
        let moved = rest(&mut w);
        assert!((moved - 200.0).abs() < 10.0, "{moved}");
        assert!(browse(&mut w).on_board(), "a drag is no click");
    }

    /// A row is moved and removed from its menu, stays so when the addons are read again, and is
    /// added again.
    #[test]
    fn a_row_of_the_board_is_arranged() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        let on = |w: &AddonsWindow| -> Vec<String> {
            let on = w.board.rows.iter().filter(|x| x.on(""));
            on.map(|x| x.title.clone()).take(3).collect()
        };
        assert_eq!(on(&w), ["New - Movie", "Top - Movie", "Airing Now - Anime"]);
        let ctx = egui::Context::default();
        board_drawn(&ctx, &mut w, vec![]);
        // The second row's: a right click on its heading.
        let at = egui::pos2(200.0, UNDER_BAR + BOARD_ROW_H + 10.0);
        let right = egui::PointerButton::Secondary;
        board_drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(at)]);
        board_drawn(&ctx, &mut w, vec![mouse(at, right, true)]);
        board_drawn(&ctx, &mut w, vec![mouse(at, right, false)]);
        let name = "G0|movie|top".to_owned();
        assert_eq!(w.board.menu, Some((name.clone(), at)));
        let pressed = |w: &mut AddonsWindow, key| {
            let key = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            board_drawn(&ctx, w, vec![key]);
        };
        board_drawn(&ctx, &mut w, vec![]);
        pressed(&mut w, egui::Key::ArrowDown);
        pressed(&mut w, egui::Key::Enter);
        assert!(w.board.menu.is_none());
        assert_eq!(on(&w)[..2], ["Top - Movie", "New - Movie"]);

        w.arrange(&name, Arrange::Down, "");
        assert_eq!(on(&w)[..2], ["New - Movie", "Top - Movie"]);
        w.arrange(&name, Arrange::Remove, "");
        w.open_board();
        assert_eq!(on(&w)[..2], ["New - Movie", "Airing Now - Anime"]);
        w.asks.clear();
        for _ in 0..3 {
            board_drawn(&ctx, &mut w, vec![]);
        }
        assert!(
            w.asks.iter().all(|a| !a.url.contains("/movie/top")),
            "not asked"
        );

        w.add_row(name, "");
        assert_eq!(on(&w)[..2], ["Top - Movie", "New - Movie"]);
        assert!(w.laid.hidden.is_empty());
    }

    /// The mouse drags a row to another place in the list of them, and its x takes one off.
    #[test]
    fn rows_are_dragged_into_order() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        w.board.edit = Some(Edit::default());
        let ctx = egui::Context::default();
        let on = |w: &AddonsWindow| -> Vec<String> {
            let on = w.board.rows.iter().filter(|x| !x.hidden);
            on.map(|x| x.catalog.id.clone()).take(4).collect()
        };
        let drawn = |w: &mut AddonsWindow, events: Vec<egui::Event>| {
            let input = egui::RawInput {
                time: Some(ctx.input(|i| i.time) + 0.05),
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let _ = w.show_rows(ui, Pos2::ZERO);
            });
            out.textures_delta.clear();
        };
        let left = egui::PointerButton::Primary;
        let line = |n: f32| egui::pos2(200.0, 68.0 + LINE_H * n);
        let drag = |w: &mut AddonsWindow, from: Pos2, to: Pos2| {
            drawn(w, vec![egui::Event::PointerMoved(from)]);
            drawn(w, vec![mouse(from, left, true)]);
            for part in [0.3, 0.6, 1.0] {
                let at = from + (to - from) * part;
                drawn(w, vec![egui::Event::PointerMoved(at)]);
            }
            drawn(w, vec![mouse(to, left, false)]);
            drawn(w, vec![]);
        };
        drawn(&mut w, vec![]);
        assert_eq!(on(&w), ["new", "top", WATCHED, "Airing Now"]);
        drag(&mut w, line(0.5), line(3.1));
        assert_eq!(on(&w), ["top", WATCHED, "new", "Airing Now"]);
        drag(&mut w, line(3.5), line(1.1));
        assert_eq!(on(&w), ["top", "Airing Now", WATCHED, "new"]);
        // Let go where it was.
        drag(&mut w, line(1.3), line(1.8));
        assert_eq!(on(&w), ["top", "Airing Now", WATCHED, "new"]);
        assert!(w.board.edit.as_ref().is_some_and(|e| e.drag.is_none()));

        let off = egui::pos2(W - 12.0 - BAR - 20.0, 68.0 + LINE_H * 1.5);
        drawn(&mut w, vec![egui::Event::PointerMoved(off)]);
        drawn(&mut w, vec![mouse(off, left, true)]);
        drawn(&mut w, vec![mouse(off, left, false)]);
        assert_eq!(on(&w)[..3], ["top", WATCHED, "new"]);
        assert_eq!(w.laid.hidden, ["MyAnimeList|anime|Airing Now"]);
    }

    /// A row of one genre is the user's own: it asks for that genre, stays when the addons are
    /// read again, and is gone once removed.
    #[test]
    fn a_row_of_one_genre_is_added() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        w.add_row("G0|movie|top".into(), "War");
        w.add_row("MyAnimeList|anime|Airing Now".into(), "Action");
        w.add_row("G0|movie|top".into(), "War");
        w.open_board();
        let titles: Vec<&str> = w.board.rows.iter().map(|x| x.title.as_str()).collect();
        assert_eq!(
            titles[..3],
            [
                "Top - Movie - War",
                "Airing Now - Anime - Action",
                "New - Movie"
            ]
        );
        assert_eq!(titles.len(), 15);
        w.asks.clear();
        let mut asks = Vec::new();
        for row in &mut w.board.rows[..2] {
            row.ask(&mut asks);
        }
        assert!(asks[0].url.ends_with("/catalog/movie/top/genre=War.json"));
        assert!(
            asks[1].url.contains("status=1&genre%5B%5D=1&"),
            "{}",
            asks[1].url
        );
        w.see_all(0);
        assert!(browse(&mut w).genres.contains("War"));
        w.open_board();
        let name = w.board.rows[0].name();
        w.arrange(&name, Arrange::Remove, "");
        assert_eq!(w.board.rows.len(), 14);
        assert_eq!((w.laid.added.len(), w.laid.hidden.len()), (1, 0));
    }

    /// Two addons of one name have the same lists: each row is moved and removed by itself.
    #[test]
    fn rows_of_one_name_are_told_apart() {
        let mut w = with_genres(&[r#"["War"]"#, r#"["War"]"#]);
        w.addons[1].name = "G0".to_owned();
        w.open_board();
        let on = |w: &AddonsWindow| {
            let rows = w
                .board
                .rows
                .iter()
                .filter(|x| !x.hidden && x.catalog.id == "top");
            rows.map(|x| x.url.clone()).collect::<Vec<_>>()
        };
        assert_eq!(on(&w).len(), 2);
        let mut second = w.board.rows.iter().filter(|x| !x.twin.is_empty());
        let name = second.find(|x| x.catalog.id == "top").unwrap().name();
        assert!(!name.contains("example"), "{name}");
        w.arrange(&name, Arrange::Remove, "");
        w.open_board();
        assert_eq!(on(&w), ["https://g0.example"]);
    }

    /// A poster that couldn't be had is asked for again after a while, no sooner, and not in place
    /// of another that is there meanwhile.
    #[test]
    fn a_picture_that_failed_is_asked_for_again() {
        let mut w = empty();
        let ctx = egui::Context::default();
        let mut e = addons::entries(FILMS).unwrap().remove(0);
        let url = "https://pictures.example/1.jpg".to_owned();
        e.picture = Some(url.clone());
        let asked = |w: &mut AddonsWindow, e: &Entry| {
            assert!(w.poster_of(&ctx, e).is_none());
            std::mem::take(&mut w.asks).len()
        };
        assert_eq!([asked(&mut w, &e), asked(&mut w, &e)], [1, 0]);
        w.picture_came(url.clone(), Err("no route".to_owned()));
        assert_eq!(asked(&mut w, &e), 0, "not at once");
        for times in 0..7 {
            let Some(Picture::None(at, n)) = w.pictures.get_mut(&url) else {
                panic!("it isn't there");
            };
            assert_eq!(*n, times);
            assert!(*at <= Instant::now() + 16 * AGAIN);
            *at = Instant::now();
            assert_eq!([asked(&mut w, &e), asked(&mut w, &e)], [1, 0]);
            assert!(failed(&w.pictures, &url), "another is shown meanwhile");
            w.picture_came(url.clone(), Err("no route".to_owned()));
        }
        w.picture_came(url, Ok(egui::ColorImage::example()));
        assert!(w.poster_of(&ctx, &e).is_some());
    }

    #[test]
    fn a_card_says_its_year_and_rating() {
        let said = |year: &str, rating: &str| {
            card_facts(&Entry {
                year: year.to_owned(),
                rating: rating.to_owned(),
                ..Entry::default()
            })
        };
        assert_eq!(said("2018-2024", "IMDb 8.2"), "2018  -  8.2/10");
        assert_eq!([said("", "IMDb 7"), said("1968", "")], ["7/10", "1968"]);
        assert_eq!(said("", ""), "");
    }

    /// A right click on a card of the Board opens its menu there, whose Info is that entry's.
    #[test]
    fn a_card_of_the_board_has_its_menu() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.open_board();
        w.board.rows[0].came(Ok(FILMS.as_bytes().to_vec()));
        let ctx = egui::Context::default();
        board_drawn(&ctx, &mut w, vec![]);
        let at = egui::pos2(12.0 + CARD_W + GAP + 20.0, UNDER_BAR + HEAD_H + 40.0);
        let right = egui::PointerButton::Secondary;
        board_drawn(&ctx, &mut w, vec![egui::Event::PointerMoved(at)]);
        board_drawn(&ctx, &mut w, vec![mouse(at, right, true)]);
        board_drawn(&ctx, &mut w, vec![mouse(at, right, false)]);
        assert_eq!(w.menu, Some(at));
        board_drawn(&ctx, &mut w, vec![]);
        for key in [egui::Key::ArrowDown, egui::Key::Enter] {
            let key = egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            };
            board_drawn(&ctx, &mut w, vec![key]);
        }
        let b = browse(&mut w);
        assert_eq!(b.info.as_ref().unwrap().entry.id, "x2");
        assert_eq!(b.addon.url, "https://g0.example");
    }

    /// An actor's films in every order, those that don't say it last; the genres still part them
    /// and the chosen one stays chosen.
    #[test]
    fn an_actor_s_films_are_sorted() {
        let plain = addons::entries(r#"{"metas":[{"id":"x","type":"movie","name":"x"}]}"#);
        let plain = plain.unwrap().remove(0);
        let film = |id: &str, year: &str, rating: &str, genres: &[&str]| Entry {
            id: id.to_owned(),
            name: id.to_owned(),
            year: year.to_owned(),
            rating: rating.to_owned(),
            genres: genres.iter().map(|g| (*g).to_owned()).collect(),
            ..plain.clone()
        };
        let mut w = on_info();
        w.told("actor=0");
        let b = browse(&mut w);
        let all = vec![
            film("a", "1999-2004", "IMDb 7.8", &["War"]),
            film("b", "", "", &[]),
            film("c", "2011", "IMDb 10", &["Crime", "Drama"]),
            film("d", "1960", "IMDb 6", &["Crime", "Drama"]),
        ];
        b.got.insert((0, "movie".to_owned()), all);
        b.list();
        b.place.chosen = Some(0);
        for (n, order) in ["abcd", "cadb", "cadb", "dacb", "cdab"].iter().enumerate() {
            w.told(&format!("films={n}"));
            assert_eq!(ids(&mut w).concat(), *order, "order {n}");
            let b = browse(&mut w);
            assert_eq!(b.entries[b.place.chosen.unwrap()].id, "a", "order {n}");
        }
        w.told("films=3");
        w.told("genre=crime");
        assert_eq!(ids(&mut w), ["d", "c"]);
        assert_eq!(first_year("12 May 1987"), Some(1987));
    }

    /// The actors without a photo are looked for once each, and the photo found is asked for.
    #[test]
    fn actors_photos_are_looked_for_once() {
        let mut w = on_info();
        w.asks.clear();
        let poster = addons::poster_url("tt1").unwrap();
        w.pictures.insert(poster, Picture::Asked);
        let ctx = egui::Context::default();
        let info = |w: &mut AddonsWindow| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = w.show_info(ui, Pos2::ZERO);
            });
            out.textures_delta.clear();
        };
        info(&mut w);
        info(&mut w);
        let looked = [
            addons::imdb_url("Ann Actor"),
            addons::imdb_url("Bob Player"),
        ];
        assert_eq!(asked(&w), looked);
        let ann =
            r#"{"d":[{"id":"nm1","l":"Ann Actor","i":{"imageUrl":"https://p.example/ann.jpg"}}]}"#;
        assert_eq!(answer(&mut w, "ann%20actor", Ok(ann)), 1);
        assert_eq!(answer(&mut w, "bob%20player", Ok(r#"{"d":[]}"#)), 1);
        info(&mut w);
        info(&mut w);
        // IMDb has none of Bob: Wikipedia may.
        let search = addons::person_search_url("Bob Player");
        assert_eq!(asked(&w), [search.as_str(), "https://p.example/ann.jpg"]);
        assert_eq!(answer(&mut w, "w/api.php", Err("429")), 1);
        info(&mut w);
        assert_eq!(asked(&w), ["https://p.example/ann.jpg"]);
        // Shown again, he is looked for again, and Ann isn't.
        w.fresh();
        info(&mut w);
        info(&mut w);
        assert_eq!(asked(&w), ["https://p.example/ann.jpg", looked[1].as_str()]);
        assert!(w.waiting == 0 && w.failed.is_empty());
        assert_eq!(
            (initials("Ann van Lee"), initials("Cher")),
            ("AL".into(), "C".into())
        );
    }

    /// An addon's own photo that can't be had leaves the actor's other one to be looked for.
    #[test]
    fn a_photo_that_fails_is_replaced() {
        let mut w = on_info();
        answer(&mut w, "wikidata", Ok(EVERYONE));
        assert_eq!(
            cast_said(browse(&mut w)),
            "Ann Actor, Bob Player, Cy Star, Di Star"
        );
        let ctx = egui::Context::default();
        let info = |w: &mut AddonsWindow| {
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = w.show_info(ui, Pos2::ZERO);
            });
            out.textures_delta.clear();
        };
        info(&mut w);
        let bob = addons::imdb_url("Bob Player");
        let own = "https://commons.wikimedia.org/wiki/Special:FilePath/B.jpg?width=250";
        assert!(asked(&w).contains(&own) && !asked(&w).contains(&bob.as_str()));
        w.picture_came(own.to_owned(), Err("404".into()));
        info(&mut w);
        assert!(asked(&w).contains(&bob.as_str()));
    }

    /// A poster that is missing or fails is looked for in the titles' own catalogue, and one an
    /// addon's page of the title has is taken into the list.
    #[test]
    fn a_missing_poster_is_looked_for_elsewhere() {
        let mut w = with_genres(&[r#"["War"]"#]);
        w.told("search=x");
        let two = r#"{"metas":[{"id":"tt1","type":"movie","name":"A","genres":["War"],"poster":"https://p.example/1"},
            {"id":"tt2","type":"movie","name":"B","genres":["War"]},{"id":"x3","type":"movie","name":"C","genres":["War"]}]}"#;
        answer(&mut w, "g0.", Ok(two));
        w.asks.clear();
        let ctx = egui::Context::default();
        let hub = |n: u32| addons::poster_url(&format!("tt{n}")).unwrap();
        drawn(&ctx, &mut w, vec![]);
        assert_eq!(asked(&w), ["https://p.example/1".to_owned(), hub(2)]);
        w.asks.clear();
        w.picture_came("https://p.example/1".into(), Err("404".into()));
        w.picture_came(hub(2), Err("404".into()));
        drawn(&ctx, &mut w, vec![]);
        w.picture_came(hub(1), Err("404".into()));
        drawn(&ctx, &mut w, vec![]);
        drawn(&ctx, &mut w, vec![]);
        // Neither has one: IMDb is asked, by their numbers, and Wikipedia isn't.
        let imdb = |n: u32| addons::imdb_url(&format!("tt{n}"));
        let mut all = asked(&w);
        all.sort_unstable();
        assert_eq!(all, [hub(1), imdb(1), imdb(2)], "each once");
        let one = r#"{"d":[{"id":"tt1","l":"A","i":{"imageUrl":"https://p.example/a.jpg"}}]}"#;
        answer(&mut w, "suggestion/x/tt1.", Ok(one));
        answer(&mut w, "suggestion/x/tt2.", Ok(r#"{"d":[]}"#));
        w.asks.clear();
        drawn(&ctx, &mut w, vec![]);
        assert_eq!(asked(&w), ["https://p.example/a.jpg"]);
        w.asks.clear();
        w.told("info=1");
        let b = r#"{"meta":{"id":"tt2","type":"movie","name":"B","poster":"https://p.example/2"}}"#;
        answer(&mut w, "/meta/", Ok(b));
        assert_eq!(
            browse(&mut w).entries[1].picture.as_deref(),
            Some("https://p.example/2")
        );
    }

    /// Subtitles are asked for again by the stream's own file, and those named like it lead.
    #[test]
    fn subtitles_follow_the_stream_chosen() {
        let mut w = with(&[r#"["stream","subtitles"]"#]);
        let e = r#"{"metas":[{"id":"tt1","type":"movie","name":"Film","releaseInfo":"2020"}]}"#;
        w.place.chosen = Some(0);
        w.open_addon();
        answer(&mut w, "/catalog/", Ok(e));
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b.place.chosen = Some(0);
        w.ask_videos();
        answer(
            &mut w,
            "/stream/",
            Ok(
                r#"{"streams":[{"url":"https://f.example/1","behaviorHints":{"filename":"Film.2020.BluRay-X.mkv","videoSize":5,"videoHash":"ab"},
              "subtitles":[{"url":"https://f.example/own.srt","lang":"ara"}]}]}"#,
            ),
        );
        let subs = r#"{"subtitles":[{"url":"https://s.example/1","lang":"eng","title":"Film.WEB"},{"url":"https://s.example/2","lang":"eng","title":"film.2020.bluray-x"},{"url":"https://s.example/1","lang":"eng"}]}"#;
        answer(&mut w, "/subtitles/", Ok(subs));
        assert_eq!(streams(&w).title, "Film (2020)");
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b.streams.as_mut().unwrap().place.chosen = Some(0);
        w.stream_chosen();
        w.stream_chosen();
        assert_eq!(w.asks.len(), 1, "asked once by its file");
        assert_eq!(
            w.asks[0].address(),
            "https://a0.example/subtitles/movie/tt1/videoHash=ab&videoSize=5&filename=Film.2020.BluRay-X.mkv.json"
        );
        let urls: Vec<&str> = streams(&w)
            .subs
            .iter()
            .map(|(s, _)| s.url.as_str())
            .collect();
        assert_eq!(
            urls,
            [
                "https://f.example/own.srt",
                "https://s.example/2",
                "https://s.example/1"
            ]
        );
        let (sub, _) = streams(&w).subs[1].clone();
        w.look_at(sub);
        answer(
            &mut w,
            "s.example/2",
            Ok("1\n00:01:05,000 --> 00:01:06,000\nHi\nyou\n"),
        );
        let (_, lines) = streams(&w).look.clone().unwrap();
        assert_eq!(lines, "0:01:05  Hi / you");
    }

    /// Any number of subtitles, of any languages, go with a stream, in the order they were added;
    /// they stay when the list is ranked again, while they are in it.
    #[test]
    fn several_subtitles_go_with_a_stream() {
        let sub = |n: u8, lang: &str| Subtitle {
            url: format!("https://s.example/{n}"),
            lang: lang.into(),
            name: format!("s{n}"),
            ..Subtitle::default()
        };
        let found = |all: &[Subtitle]| all.iter().map(|s| (s.clone(), "A".to_owned())).collect();
        let all = [sub(1, "eng"), sub(2, "eng"), sub(3, "ara"), sub(4, "fre")];
        let mut w = on_streams(KINDS);
        let s = streams_mut(&mut w);
        s.found = found(&all);
        s.place.chosen = Some(3);
        s.rank_subtitles();
        assert_eq!(s.chosen_said(), "No subtitles");
        assert_eq!(s.shown().unwrap().lang, "ara", "the first, to look at");
        // As a click on Add does.
        let place = |w: &AddonsWindow, x: &Subtitle| {
            let mut subs = streams(w).subs.iter();
            subs.position(|(s, _)| s == x).unwrap()
        };
        for x in [&all[0], &all[2], &all[1]] {
            let n = place(&w, x);
            w.told(&format!("subtitle={n}"));
        }
        let s = streams_mut(&mut w);
        assert_eq!(s.chosen, [all[0].clone(), all[2].clone(), all[1].clone()]);
        assert_eq!(s.chosen_said(), "3 subtitles: English, Arabic");
        // Another addon's come in, then another order of the streams.
        s.found.insert(0, (sub(5, "ara"), "B".into()));
        s.rank_subtitles();
        s.rank();
        assert_eq!(s.chosen.len(), 3);
        assert_eq!(s.shown(), Some(&all[1]));
        s.toggle(&all[0]);
        assert_eq!(s.chosen, [all[2].clone(), all[1].clone()]);
        // They go with whatever is done with the stream.
        for (name, download) in [("360p web", false), ("720p", true), ("720p", false)] {
            let list = &streams(&w).list;
            let x = list.iter().find(|x| x.name == name).unwrap().clone();
            let given = match act_on(
                x,
                "Film".into(),
                streams(&w).chosen.clone(),
                download,
                vec![],
            ) {
                Act::Stream(c) => c.subtitles,
                Act::Download(_, s) | Act::Play(_, s) => s,
            };
            assert_eq!(given.len(), 2, "{name}");
        }
        let s = streams_mut(&mut w);
        s.found = found(&all[2..]);
        s.rank_subtitles();
        assert_eq!(s.chosen_said(), "1 subtitle: Arabic", "the other is gone");
        assert_eq!(s.shown(), Some(&all[2]));
    }

    #[test]
    fn an_addon_read_again_stays_off_and_in_its_place() {
        let mut w = with(&[r#"["stream"]"#, r#"["stream"]"#]);
        w.addons[0].off = true;
        let m = br#"{"name":"New","resources":["subtitles"]}"#.to_vec();
        w.came(Want::Refresh("https://a0.example".into()), Ok(m));
        assert!(w.addons[0].off && w.addons[0].name == "New" && w.waiting == 0);
        w.came(Want::Refresh("https://a1.example".into()), Err("x".into()));
        assert!(w.addons[1].name == "A1" && w.note.is_empty());
    }

    /// Adding a stream-only addon (public or private, like Torrentio 0.0.15) with no catalog
    /// addon installed: opening it searches via Cinemeta fallback and loads both torrent and
    /// direct HTTP/debrid streams.
    #[test]
    fn stream_only_addon_like_torrentio_searches_and_loads_torrents() {
        let mut w = empty();
        w.add_link("https://torrentio.strem.fun/realdebrid=SECRETKEY/manifest.json");
        let ask = w.asks.pop().unwrap();
        assert_eq!(
            ask.address(),
            "https://torrentio.strem.fun/realdebrid=SECRETKEY/manifest.json"
        );
        let manifest = br#"{"id":"com.stremio.torrentio.addon","version":"0.0.15","name":"Torrentio","resources":["stream"],"types":["movie","series"],"idPrefixes":["tt","kitsu"],"catalogs":[]}"#;
        w.came(ask.want, Ok(manifest.to_vec()));
        assert_eq!(w.offered.len(), 1);
        assert!(
            w.offered[0].private,
            "configured URL auto-detected as private"
        );
        w.addons = std::mem::take(&mut w.offered);

        // Opening the stream-only addon opens Search with Cinemeta movie & series fallback.
        w.place.chosen = Some(0);
        w.open_addon();
        let View::Browse(b) = &mut w.view else {
            panic!("expected browse view")
        };
        assert_eq!(b.addon.catalogs.len(), 4, "films, series, anime, all");
        b.search = "Matrix".into();
        w.ask_entries(false);
        assert_eq!(
            answer(
                &mut w,
                "v3-cinemeta.strem.io/catalog/movie/top/search=Matrix.json",
                Ok(
                    r#"{"metas":[{"id":"tt0133093","type":"movie","name":"The Matrix","releaseInfo":"1999"}]}"#
                ),
            ),
            1
        );

        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b.place.chosen = Some(0);
        w.ask_videos();
        let hash = "0123456789abcdef0123456789abcdef01234567";
        assert_eq!(
            answer(
                &mut w,
                "torrentio.strem.fun/realdebrid=SECRETKEY/stream/movie/tt0133093.json",
                Ok(&format!(
                    r#"{{"streams":[{{"name":"Torrentio 1080p","title":"The.Matrix.1999.1080p\n👤 12","infoHash":"{hash}"}},{{"name":"RD+ 4K","url":"https://rd.example/matrix.mkv"}}]}}"#
                )),
            ),
            1
        );
        assert_eq!(
            streams(&w).list.len(),
            2,
            "both torrent and HTTP streams loaded"
        );
    }

    /// A window on the streams of a film, as an addon gave them.
    fn on_streams(given: &str) -> AddonsWindow {
        let body = format!(r#"{{"streams":[{given}]}}"#);
        let a = addonstreams::read(&body, "https://a.example", "A", "movie", "Film").unwrap();
        let mut s = Streams {
            title: "Film".into(),
            got: BTreeMap::from([(1, a.streams)]),
            ..Streams::default()
        };
        s.rank();
        let mut w = empty();
        w.view = View::Browse(Box::new(Browse {
            streams: Some(s),
            ..Browse::default()
        }));
        w
    }

    fn streams_mut(w: &mut AddonsWindow) -> &mut Streams {
        let View::Browse(b) = &mut w.view else {
            panic!()
        };
        b.streams.as_mut().expect("the streams' view")
    }

    const KINDS: &str = r#"
        {"name":"2160p dead","infoHash":"1111111111111111111111111111111111111111","title":"👤 0 9 GB"},
        {"name":"1080p unsaid","infoHash":"2222222222222222222222222222222222222222"},
        {"name":"720p","infoHash":"3333333333333333333333333333333333333333","title":"👤 5 1 GB"},
        {"name":"480p","infoHash":"4444444444444444444444444444444444444444","title":"👤 50 2 GB"},
        {"name":"360p web","url":"https://f.example/a.mp4"},
        {"name":"240p video","ytId":"aaaaaaaaaaa"},
        {"name":"page","externalUrl":"https://shop.example/film"}"#;

    fn names(s: &Streams) -> Vec<&str> {
        s.list.iter().map(|s| s.name.as_str()).collect()
    }

    #[test]
    fn torrents_with_0_peers_are_hidden_until_asked_for() {
        let mut w = on_streams(KINDS);
        assert_eq!(w.hidden_said(), "1 torrent with 0 peers is hidden.");
        let s = streams_mut(&mut w);
        // One that doesn't say how many stays: it may play.
        let shown = "1080p unsaid|720p|480p|360p web|240p video|page";
        assert_eq!(names(s).join("|"), shown);
        s.without_peers = true;
        s.rank();
        assert_eq!((s.list.len(), s.hidden), (7, 0));
        // The one chosen is hidden, and chosen again once it is back.
        s.place.chosen = Some(0);
        s.without_peers = false;
        s.rank();
        assert_eq!(s.place.chosen, None);
        s.sort = StreamSort::Size;
        s.rank();
        s.without_peers = true;
        s.rank();
        assert_eq!(s.stream().unwrap().name, "2160p dead");
        assert!(w.hidden_said().is_empty());
    }

    /// All of them hidden: that is said, not that nothing was found.
    #[test]
    fn a_list_with_only_hidden_torrents_says_so() {
        let mut w = on_streams(
            r#"{"name":"1080p","seeders":0,"infoHash":"2222222222222222222222222222222222222222"}"#,
        );
        w.settled();
        assert!(w.note.is_empty(), "{}", w.note);
        assert_eq!(w.hidden_said(), "1 torrent with 0 peers is hidden.");
    }

    #[test]
    fn the_stream_chosen_stays_chosen_in_another_order() {
        let mut w = on_streams(KINDS);
        let s = streams_mut(&mut w);
        s.place.chosen = Some(1);
        for (sort, first, at) in [
            (StreamSort::Peers, "480p", 1),
            (StreamSort::Size, "480p", 1),
            (StreamSort::Best, "1080p unsaid", 1),
        ] {
            s.sort = sort;
            s.rank();
            assert_eq!((names(s)[0], s.place.chosen), (first, Some(at)), "{sort:?}");
            assert_eq!(s.stream().unwrap().name, "720p");
        }
    }

    /// A double click on a stream's row plays it, whatever it is.
    #[test]
    fn a_double_click_on_a_stream_plays_it() {
        for (row, name) in [
            "1080p unsaid",
            "720p",
            "480p",
            "360p web",
            "240p video",
            "page",
        ]
        .into_iter()
        .enumerate()
        {
            let mut w = on_streams(KINDS);
            let ctx = egui::Context::default();
            let mut done = None;
            let mut frame = |t: f64, events: Vec<egui::Event>| {
                let input = egui::RawInput {
                    time: Some(t),
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, egui::vec2(W, H))),
                    events,
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    if let Outcome::Done(act) = w.show_streams(ui, Pos2::ZERO) {
                        done = Some(act);
                    }
                });
                out.textures_delta.clear();
            };
            let pos = egui::pos2(100.0, 46.0 + ROW_H * (row as f32 + 0.5));
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            frame(0.0, vec![]);
            frame(0.1, vec![egui::Event::PointerMoved(pos)]);
            for (n, pressed) in [true, false, true, false].into_iter().enumerate() {
                frame(0.12 + 0.04 * n as f64, vec![button(pressed)]);
            }
            match done.unwrap_or_else(|| panic!("{name}: nothing done")) {
                Act::Stream(c) => assert!(c.play && c.stream.name == name && name == "360p web"),
                Act::Play(at, _) => assert!(
                    at.starts_with(match name {
                        "1080p unsaid" => "magnet:?xt=urn:btih:2222",
                        "720p" => "magnet:?xt=urn:btih:3333",
                        "480p" => "magnet:?xt=urn:btih:4444",
                        "240p video" => "https://www.youtube.com/",
                        _ => "https://shop.example/",
                    }),
                    "{name}: {at}"
                ),
                Act::Download(..) => panic!("{name} is downloaded, not played"),
            }
        }
    }

    /// Only who an addon for adults names, of a title that isn't a film's, is looked for at
    /// ThePornDB, and only with a key; who isn't there is looked for as the others are.
    #[test]
    fn performers_are_looked_for_with_a_key() {
        let asked = |key: &str, adult: bool, id: &str| {
            let mut w = empty();
            let m = format!(
                r#"{{"name":"A","resources":["meta"],"types":["movie"],"behaviorHints":{{"adult":{adult}}}}}"#
            );
            w.addons = vec![addons::read("https://a.example", &m).unwrap()];
            w.key = key.into();
            w.view = View::Browse(Box::new(Browse {
                info: Some(Info {
                    entry: Entry {
                        id: id.into(),
                        kind: "movie".into(),
                        ..Entry::default()
                    },
                    meta: None,
                    place: Place::default(),
                }),
                ..Browse::default()
            }));
            w.waiting = 1;
            w.came(
                Want::Info(w.turn, 0),
                Ok(br#"{"meta":{"name":"N","cast":["Ann Lee"]}}"#.to_vec()),
            );
            w.asks.clear();
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(egui::RawInput::default(), |ui| {
                let _ = w.show_info(ui, Pos2::ZERO);
            });
            out.textures_delta.clear();
            w
        };
        let first = |w: &AddonsWindow| {
            let mut all = w.asks.iter().map(|a| &a.want);
            all.find(|w| matches!(w, Want::Photo(..) | Want::Performer(_)))
                .cloned()
        };
        let imdb = Some(Want::Photo("Ann Lee".into(), false));
        assert_eq!(first(&asked("", true, "x1")), imdb);
        assert_eq!(first(&asked("k", false, "x1")), imdb);
        assert_eq!(first(&asked("k", true, "tt0111161")), imdb);
        let mut w = asked("k", true, "x1");
        let performer = Want::Performer("Ann Lee".into());
        assert_eq!(first(&w), Some(performer.clone()));
        w.asks.clear();
        w.came(performer.clone(), Ok(br#"{"data":[]}"#.to_vec()));
        assert_eq!(first(&w), imdb);
        let body = br#"{"data":[{"name":"Ann Lee","face":"https://p.example/a.jpg"}]}"#;
        w.came(performer, Ok(body.to_vec()));
        assert_eq!(
            w.photos["Ann Lee"].as_deref(),
            Some("https://p.example/a.jpg")
        );
    }

    fn drawn_addon() -> AddonsWindow {
        let mut w = empty();
        let m =
            r#"{"name":"D","resources":["meta"],"types":["hentai","series"],"idPrefixes":["d-"]}"#;
        w.addons = vec![addons::read("https://d.example", m).unwrap()];
        w
    }

    /// What was played without its picture has it once the Board is opened again.
    #[test]
    fn a_watched_title_s_picture_is_asked_for_again() {
        let mut w = drawn_addon();
        for id in ["d-1", "x-1"] {
            let entry = Entry {
                id: id.into(),
                kind: "series".into(),
                name: "N".into(),
                ..Entry::default()
            };
            w.watched.push(addons::Watched {
                entry,
                ..addons::Watched::default()
            });
        }
        w.open_board();
        let about = |a: &&Ask| matches!(a.want, Want::About(_));
        let asked: Vec<&str> = w
            .asks
            .iter()
            .filter(about)
            .map(|a| a.url.as_str())
            .collect();
        assert_eq!(asked, ["https://d.example/meta/series/d-1.json"]);
        let body = br#"{"meta":{"id":"d-1","poster":"https://p.example/1.jpg"}}"#;
        w.came(Want::About("d-1".into()), Ok(body.to_vec()));
        let row = w.board.rows.iter().find(|r| r.is_watched()).unwrap();
        let got = |n: usize| row.entries[n].picture.as_deref();
        assert_eq!((got(0), got(1)), (Some("https://p.example/1.jpg"), None));
    }

    /// Who speaks in a drawn title is asked of MyAnimeList, once its addon has answered.
    #[test]
    fn a_drawn_title_s_voices_are_asked_for() {
        for (id, asked) in [("d-1", true), ("x-1", false)] {
            let mut w = drawn_addon();
            let entry = Entry {
                id: id.into(),
                kind: "series".into(),
                name: "N".into(),
                ..Entry::default()
            };
            w.view = View::Browse(Box::new(Browse {
                info: Some(Info {
                    entry,
                    meta: None,
                    place: Place::default(),
                }),
                ..Browse::default()
            }));
            w.asks.clear();
            assert_eq!(w.ask_mal(), asked, "{id}");
            let found = w.asks.iter().any(|a| matches!(a.want, Want::MalFind(_)));
            assert_eq!(found, asked, "{id}");
            assert!(!w.ask_mal());
        }
    }

    /// Who a title of an addon for adults names is there when the addon says nobody.
    #[test]
    fn who_a_title_names_is_in_its_information() {
        let asked = |addon: &str, answer: &str| {
            let mut w = empty();
            let m = format!(r#"{{"name":"{addon}","resources":["meta"],"types":["movie"]}}"#);
            w.addons = vec![addons::read("https://a.example", &m).unwrap()];
            w.view = View::Browse(Box::new(Browse {
                info: Some(Info {
                    entry: Entry {
                        id: "x1".into(),
                        kind: "movie".into(),
                        name: "Ann Lee on holiday".into(),
                        ..Entry::default()
                    },
                    meta: None,
                    place: Place::default(),
                }),
                ..Browse::default()
            }));
            w.waiting = 1;
            w.came(Want::Info(w.turn, 0), Ok(answer.as_bytes().to_vec()));
            w
        };
        let cast = |w: &AddonsWindow| {
            let of = |a: &&Ask| a.want == Want::Cast("x1".into());
            w.asks.iter().find(of).map(|a| a.url.clone())
        };
        let bare = r#"{"meta":{"name":"Ann Lee on holiday"}}"#;
        assert_eq!(cast(&asked("Films", bare)), None);
        let named = r#"{"meta":{"name":"Ann Lee on holiday","cast":["Bo Ray"]}}"#;
        assert_eq!(cast(&asked("Some Porn", named)), None);
        let mut w = asked("Some Porn", bare);
        assert_eq!(cast(&w), addons::named_url("Ann Lee on holiday"));
        let body = br#"{"results":{"bindings":[{"nameLabel":{"value":"Ann Lee"},"known":{"value":"3"}}]}}"#;
        w.came(Want::Cast("x1".into()), Ok(body.to_vec()));
        let View::Browse(b) = &w.view else { panic!() };
        let cast = &b.info.as_ref().unwrap().meta.as_ref().unwrap().cast;
        assert_eq!(cast[0].name, "Ann Lee");
        assert!(w.performers.contains("Ann Lee"));
    }

    /// What the addons for adults have, of every type, is one type of its own.
    #[test]
    fn what_is_for_adults_has_a_type_of_its_own() {
        let list = |kind: &str| {
            format!(
                r#"{{"type":"{kind}","id":"l","extra":[{{"name":"search"}},{{"name":"genre","options":["{kind} one"]}}]}}"#
            )
        };
        let window = |names: &[(&str, &[&str])]| {
            let mut w = empty();
            for (n, (name, kinds)) in names.iter().enumerate() {
                let lists: Vec<String> = kinds.iter().map(|k| list(k)).collect();
                let m = format!(
                    r#"{{"name":"{name}","resources":["catalog"],"types":["movie"],"catalogs":[{}]}}"#,
                    lists.join(",")
                );
                let a = addons::read(&format!("https://a{n}.example"), &m);
                w.addons.push(a.unwrap());
            }
            w.open_board();
            w
        };
        let at = |w: &mut AddonsWindow| {
            let all = &browse(w).addon.catalogs;
            all.iter().position(|c| c.kind == addons::ADULT)
        };
        assert_eq!(at(&mut window(&[("Films", &["movie"])])), None);
        let mut w = window(&[("Films", &["movie"]), ("Some Porn", &["movie", "clip"])]);
        let n = at(&mut w).unwrap();
        assert_eq!(
            browse(&mut w).addon.catalogs[n].genres,
            ["clip one", "movie one"]
        );
        let on = w.board.rows.iter().filter(|x| x.on(addons::ADULT));
        let on: Vec<&str> = on.map(|x| x.by.as_str()).collect();
        assert_eq!(on, ["Some Porn", "Some Porn"]);
        w.asks.clear();
        w.told(&format!("catalog={n}"));
        assert!(browse(&mut w).on_board() && w.asks.is_empty());
        browse(&mut w).search = "abc".into();
        w.ask_entries(false);
        assert_eq!(
            asked(&w),
            [
                "https://a1.example/catalog/movie/l/search=abc.json",
                "https://a1.example/catalog/clip/l/search=abc.json"
            ]
        );
        // Of every type it is not one more.
        let last = browse(&mut w).addon.catalogs.len() - 1;
        w.asks.clear();
        w.told(&format!("catalog={last}"));
        assert!(!asked(&w).iter().any(|u| u.contains("18/")));
    }

    /// A tag of a title's information lists what else has it, apart from what is for adults; Back
    /// returns to the information.
    #[test]
    fn a_tag_lists_all_that_has_it() {
        let opened = |kind: &str, id: &str, genres: &[&str]| {
            let mut w = empty();
            for (at, m) in [
                (
                    "https://f.example",
                    r#"{"name":"Films","resources":["catalog","meta"],"types":["movie"],"idPrefixes":["tt","f"],"catalogs":[{"type":"movie","id":"l","extra":[{"name":"search"},{"name":"genre","options":["Comedy"]}]}]}"#,
                ),
                (
                    "https://p.example",
                    r#"{"name":"Some Porn","resources":["catalog","meta"],"types":["movie"],"idPrefixes":["p"],"catalogs":[{"type":"movie","id":"l","extra":[{"name":"search"},{"name":"genre","options":["Comedy (New)"]}]}]}"#,
                ),
            ] {
                w.addons.push(addons::read(at, m).unwrap());
            }
            w.open_all();
            browse(&mut w).info = Some(Info {
                entry: Entry {
                    id: id.into(),
                    kind: kind.into(),
                    name: "N".into(),
                    genres: genres.iter().map(|g| (*g).to_owned()).collect(),
                    ..Entry::default()
                },
                meta: None,
                place: Place::default(),
            });
            w.asks.clear();
            w
        };
        let listed = |w: &AddonsWindow| -> Vec<String> {
            let all = w
                .asks
                .iter()
                .filter(|a| matches!(a.want, Want::Entries(..)));
            all.map(|a| a.url.clone()).collect()
        };
        let mut w = opened("movie", "tt1", &["Drama", "Comedy"]);
        w.told("tag=1");
        let of = listed(&w);
        assert_eq!(of[0], "https://f.example/catalog/movie/l/genre=Comedy.json");
        assert!(!of.iter().any(|u| u.contains("p.example")), "{of:?}");
        w.back();
        assert!(browse(&mut w).info.is_some());

        let mut w = opened("movie", "p1", &["Comedy (12)", "FFM"]);
        w.told("tag=1");
        assert_eq!(
            listed(&w),
            ["https://p.example/catalog/movie/l/search=FFM.json"]
        );
        w.back();
        w.asks.clear();
        w.told("tag=0");
        assert_eq!(
            listed(&w),
            [
                "https://p.example/catalog/movie/l/search=Comedy.json",
                "https://p.example/catalog/movie/l/genre=Comedy%20%28New%29.json"
            ]
        );

        let mut w = opened("anime", "mal:1", &["Kids", "Isekai"]);
        w.told("tag=0");
        let of = listed(&w);
        assert!(of.len() == 1 && of[0].contains("genre%5B%5D=62"), "{of:?}");
    }

    #[test]
    fn a_tag_is_clicked_in_the_information() {
        let ctx = egui::Context::default();
        let tags = ["Comedy".to_owned(), "Slice of Life".to_owned()];
        let at = egui::pos2(20.0, 20.0);
        let mut clicked = None;
        let on = egui::pos2(30.0, 30.0);
        let left = egui::PointerButton::Primary;
        let moved = egui::Event::PointerMoved(on);
        for events in [
            vec![moved],
            vec![mouse(on, left, true)],
            vec![mouse(on, left, false)],
        ] {
            let input = egui::RawInput {
                events,
                ..egui::RawInput::default()
            };
            let mut out = ctx.run_ui(input, |ui| {
                let (high, tag) = show_tags(ui, at, 60.0, &tags);
                assert_eq!(high, 48.0, "one under the other");
                clicked = clicked.take().or(tag);
            });
            out.textures_delta.clear();
        }
        assert_eq!(clicked.as_deref(), Some("Comedy"));
    }
}
