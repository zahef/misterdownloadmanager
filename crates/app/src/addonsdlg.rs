//! The Addons window (beyond IDM; this build only): the addons added by link or from a file, what
//! is in their catalogues, and subtitles for a video that is here ([`crate::addons`]).
//!
//! The window fetches nothing itself: it leaves what it wants in [`AddonsWindow::asks`], the app
//! fetches it through MDM's own network settings and hands it back ([`AddonsWindow::came`]). A
//! video opens Download video on its page, or the page in the browser.

use std::collections::HashMap;
use std::path::PathBuf;

use egui::{Align2, FontId, Pos2, Rect, Sense, Stroke, Ui};

use crate::addons::{self, Addon, Entry, Link, Subtitle, Video};
use crate::dialogs::{Outcome, window};
use crate::winui::{self, ButtonKind, r};

/// What the window asks of the app beside what it wants fetched.
pub enum Act {
    /// Download video from this page, or Add torrent on this magnet link (a free film's).
    Download(String),
    /// This page in the browser, or the film of this magnet link: downloaded, and opened once
    /// enough of it is there.
    Play(String),
}

/// What an answer is for. The number is the view's it was asked by: an answer that comes after
/// the user moved on is dropped.
#[derive(Clone, Debug)]
pub enum Want {
    /// An addon's page on a list of addons.
    Page,
    /// The manifest of the addon at this address.
    Manifest(String),
    /// A catalogue's entries, in place of those listed or (true) after them.
    Entries(u64, bool),
    Videos(u64),
    /// The titles a video may be.
    Titles(u64),
    /// Subtitles from the addon of this name.
    Subtitles(u64, String),
    /// A subtitle itself.
    File(u64, Subtitle),
    /// A picture, by its address.
    Picture,
}

pub struct Ask {
    pub want: Want,
    pub url: String,
}

const W: f32 = 820.0;
const H: f32 = 500.0;
const ROW_H: f32 = 20.0;
/// The list beside a picture; without one it takes the window's width.
const LIST_W: f32 = 560.0;
/// Pictures kept (a long look through a catalogue doesn't fill the memory).
const PICTURES: usize = 60;

enum Picture {
    Asked,
    Came(egui::ColorImage),
    Shown(egui::TextureHandle),
    None,
}

/// A list's place: its first row shown and the chosen one.
#[derive(Default)]
struct Place {
    first: usize,
    chosen: Option<usize>,
}

/// An addon's catalogues, and one entry's videos when it is open.
#[derive(Default)]
struct Browse {
    addon: Addon,
    catalog: usize,
    /// 0: every genre.
    genre: usize,
    search: String,
    entries: Vec<Entry>,
    place: Place,
    /// The last page gave nothing more.
    end: bool,
    open: Option<(Entry, Vec<Video>, Place)>,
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
    /// Read and shown, not added until the user says so.
    offered: Vec<Addon>,
    place: Place,
    view: View,
    /// The view's number ([`Want`]).
    turn: u64,
    waiting: usize,
    note: String,
    pictures: HashMap<String, Picture>,
    /// What the films being played wait for, by their torrents' hashes (the app says).
    pub films: Vec<(String, String)>,
}

fn t(s: &'static str) -> &'static str {
    crate::i18n::t(s)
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
    if a.subtitles {
        // i18n: Addons: what an addon has
        all.push(t("Subtitles"));
    }
    let mut said = all.join(", ");
    if a.left_out {
        // i18n: Addons: beside what an addon has, when it also supplies streams, which MDM doesn't use
        said = format!("{said} ({})", t("its streams aren't used"));
    }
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

impl AddonsWindow {
    pub fn new() -> Self {
        AddonsWindow {
            asks: Vec::new(),
            addons: addons::load(),
            link: String::new(),
            offered: Vec::new(),
            place: Place::default(),
            view: View::List,
            turn: 0,
            waiting: 0,
            note: String::new(),
            pictures: HashMap::new(),
            films: Vec::new(),
        }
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
        if !self.addons.iter().any(|a| a.subtitles && !a.off) {
            // i18n: Addons: Find subtitles with no addon that has any
            self.note =
                t("Add an addon that has subtitles first (Back, then paste its link).").to_owned();
        }
    }

    /// A link to add, as if typed (checks).
    pub fn add_link(&mut self, link: &str) {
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
            self.addons.retain(|b| b.url != a.url);
            self.addons.push(a);
        }
        self.keep();
        self.note.clear();
        self.place = Place::default();
    }

    fn go(&mut self, view: View) {
        self.view = view;
        self.fresh();
        self.note.clear();
    }

    /// Answers still to come are no longer wanted.
    fn fresh(&mut self) -> u64 {
        self.turn += 1;
        self.waiting = 0;
        self.turn
    }

    fn ask(&mut self, want: Want, url: String) {
        self.waiting += 1;
        self.asks.push(Ask { want, url });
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
                let url = format!("{base}/manifest.json");
                self.ask(Want::Manifest(base), url);
            }
            Link::Page(url) => self.ask(Want::Page, url),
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
        let Some(a) = self.place.chosen.and_then(|i| self.addons.get(i)).cloned() else {
            return;
        };
        if a.off || a.catalogs.is_empty() {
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

    fn ask_entries(&mut self, more: bool) {
        let turn = self.fresh();
        self.note.clear();
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(c) = b.addon.catalogs.get(b.catalog) else {
            return;
        };
        if !more {
            b.entries.clear();
            b.place = Place::default();
            b.end = false;
        }
        let search = if c.search { b.search.trim() } else { "" };
        if c.search_only && search.is_empty() {
            // i18n: Addons: a catalogue that only answers a search
            self.note = t("Type what to look for and press Search.").to_owned();
            return;
        }
        let genre = match b.genre {
            0 => "",
            n => c.genres.get(n - 1).map_or("", String::as_str),
        };
        let skip = if more { b.entries.len() } else { 0 };
        let url = addons::catalog_url(&b.addon.url, c, search, genre, skip);
        self.ask(Want::Entries(turn, more), url);
    }

    fn ask_videos(&mut self) {
        let turn = self.fresh();
        let View::Browse(b) = &mut self.view else {
            return;
        };
        let Some(e) = b.place.chosen.and_then(|i| b.entries.get(i)).cloned() else {
            return;
        };
        let url = addons::entry_url(&b.addon.url, &e);
        b.open = Some((e, Vec::new(), Place::default()));
        self.note.clear();
        self.ask(Want::Videos(turn), url);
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
        self.ask(Want::Titles(turn), url);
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
        f.lang = 0;
        f.place = Place::default();
        let turn = self.fresh();
        self.note.clear();
        let from: Vec<(String, String)> = self
            .addons
            .iter()
            .filter(|a| a.subtitles && !a.off)
            .map(|a| {
                (
                    a.name.clone(),
                    addons::subtitles_url(&a.url, &title, episode),
                )
            })
            .collect();
        if from.is_empty() {
            self.note =
                t("Add an addon that has subtitles first (Back, then paste its link).").to_owned();
        }
        for (name, url) in from {
            self.ask(Want::Subtitles(turn, name), url);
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

    fn save_chosen(&mut self) {
        let View::Finding(f) = &self.view else {
            return;
        };
        let chosen = f
            .place
            .chosen
            .and_then(|i| Self::listed(f).into_iter().nth(i));
        if let Some((s, _)) = chosen {
            let (turn, url) = (self.turn, s.url.clone());
            self.note.clear();
            self.ask(Want::File(turn, s), url);
        }
    }

    /// An answer the app fetched, or why it couldn't.
    pub fn came(&mut self, want: Want, res: Result<Vec<u8>, String>) {
        let turn = match &want {
            Want::Page | Want::Manifest(_) | Want::Picture => None,
            Want::Entries(n, _) | Want::Videos(n) | Want::Titles(n) => Some(*n),
            Want::Subtitles(n, _) | Want::File(n, _) => Some(*n),
        };
        if turn.is_some_and(|n| n != self.turn) {
            return;
        }
        self.waiting = self.waiting.saturating_sub(1);
        let body = match res {
            Ok(b) => b,
            Err(e) => {
                self.note = e;
                return;
            }
        };
        let said = String::from_utf8_lossy(&body);
        if let Err(e) = self.take(want, &said, &body) {
            self.note = e;
        }
    }

    fn take(&mut self, want: Want, said: &str, body: &[u8]) -> Result<(), String> {
        match want {
            Want::Picture => {}
            Want::Page => match addons::link_on_page(said) {
                Some(base) => self.ask_link(Link::Addon(base)),
                // i18n: Addons: the page given doesn't name its addon's address
                None => return Err(t("That page doesn't give the addon's link.").to_owned()),
            },
            Want::Manifest(base) => {
                let a = addons::read(&base, said).map_err(|e| {
                    let host = base.trim_start_matches("https://");
                    format!("{host}: {e}")
                })?;
                self.offered.retain(|b| b.url != a.url);
                self.offered.push(a);
            }
            Want::Entries(_, more) => {
                let got = addons::entries(said)?;
                let none = got.is_empty();
                if let View::Browse(b) = &mut self.view {
                    let new: Vec<Entry> = got
                        .into_iter()
                        .filter(|e| !more || b.entries.iter().all(|o| o.id != e.id))
                        .collect();
                    b.end = new.is_empty();
                    b.entries.extend(new);
                }
                if none && !more {
                    // i18n: Addons: a catalogue or a search that gave nothing
                    return Err(t("Nothing found.").to_owned());
                }
            }
            Want::Videos(_) => {
                let got = match &self.view {
                    View::Browse(b) if addons::free(&b.addon.url) => {
                        let film = b.open.as_ref().map_or("", |(e, ..)| e.name.as_str());
                        addons::torrents(said, film)?
                    }
                    _ => addons::videos(said)?,
                };
                if got.is_empty() {
                    // i18n: Addons: a channel or a title with no videos listed
                    self.note = t("The addon lists no videos for it.").to_owned();
                }
                if let View::Browse(b) = &mut self.view
                    && let Some((_, videos, _)) = &mut b.open
                {
                    *videos = got;
                }
            }
            Want::Titles(_) => {
                let got = addons::entries(said)?;
                if got.is_empty() {
                    return Err(t("Nothing found.").to_owned());
                }
                if let View::Finding(f) = &mut self.view {
                    f.titles = got;
                    f.place.chosen = Some(0);
                }
            }
            Want::Subtitles(_, name) => {
                let got = addons::subtitles(said)?;
                if let View::Finding(f) = &mut self.view {
                    // The row chosen stays the same one as another addon's come in.
                    let was = f
                        .place
                        .chosen
                        .and_then(|i| Self::listed(f).into_iter().nth(i));
                    let lang = f
                        .lang
                        .checked_sub(1)
                        .map(|n| languages(&f.found)[n].clone());
                    f.found.extend(got.into_iter().map(|s| (s, name.clone())));
                    f.found.sort_by_cached_key(|(s, _)| language_name(&s.lang));
                    let all = languages(&f.found);
                    f.lang = lang
                        .and_then(|l| all.iter().position(|x| *x == l))
                        .map_or(0, |n| n + 1);
                    f.place.chosen = was.and_then(|w| Self::listed(f).iter().position(|x| *x == w));
                    if f.found.is_empty() && self.waiting == 0 {
                        return Err(t("Nothing found.").to_owned());
                    }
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
        }
        Ok(())
    }

    pub fn picture_came(&mut self, url: String, res: Result<egui::ColorImage, String>) {
        let p = match res {
            Ok(img) => Picture::Came(img),
            Err(e) => {
                tracing::debug!("addons: no picture: {e}");
                Picture::None
            }
        };
        self.pictures.insert(url, p);
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Act> {
        if let Some(file) = winui::picked(ctx, "addons-file") {
            self.add_file(&file);
        }
        let colors = *crate::theme::colors();
        window(
            ctx,
            "addons",
            // i18n: the Addons window's title
            "Addons",
            [W, H],
            true,
            colors.window,
            |ui, o| {
                let out = match &self.view {
                    View::List => self.show_list(ui, o),
                    View::Browse(b) if b.open.is_some() => self.show_videos(ui, o),
                    View::Browse(_) => self.show_entries(ui, o),
                    View::Finding(_) => self.show_finding(ui, o),
                };
                let said = if self.waiting > 0 {
                    // i18n: Addons: an addon's server is being asked
                    format!("{}...", t("Asking the addon"))
                } else {
                    self.note.clone()
                };
                let at = r(o, 12.0, H - 52.0, W - 24.0, 16.0);
                winui::readable_live(ui, at, "addons-note", &said);
                let p = ui.painter();
                let said = winui::ellipsize(p, &winui::tahoma(), &said, W - 24.0);
                winui::text(p, o.x + 12.0, o.y + H - 44.0, &said, colors.muted);
                let close = button(ui, o, W - 92.0, 80.0, "Close", true);
                if close || winui::escape_pressed(ui) {
                    return Outcome::Closed;
                }
                out
            },
        )
    }

    fn show_list(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let rc = r(o, 60.0, 14.0, W - 60.0 - 100.0 - 12.0, 22.0);
        // i18n: Addons: the label of the box an addon's link is pasted in
        label(ui, o, rc, "Link:");
        let edit = winui::edit(ui, rc, &mut self.link, true, false);
        // i18n: Addons: the button that adds the addon whose link is in the box
        let add = winui::button(
            ui,
            r(o, W - 92.0, 14.0, 80.0, 22.0),
            "Add",
            ButtonKind::Default,
            true,
            None,
        )
        .clicked();
        let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        winui::text(
            ui.painter(),
            o.x + 60.0,
            o.y + 54.0,
            // i18n: Addons: what may be pasted as an addon's link
            t("The addon's link, or its page on stremio-addons.net. Add only addons you trust."),
            colors.muted,
        );
        if (add || enter) && !self.link.trim().is_empty() {
            self.add_typed();
        }
        let area = r(o, 12.0, 66.0, W - 24.0, 18.0 * ROW_H);
        let offering = !self.offered.is_empty();
        let shown = if offering {
            &self.offered
        } else {
            &self.addons
        };
        let rows: Vec<(String, String)> = shown
            .iter()
            .map(|a| {
                let about = a.about.lines().next().unwrap_or_default();
                let name = if about.is_empty() || !offering {
                    a.name.clone()
                } else {
                    format!("{} - {about}", a.name)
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
            winui::text(ui.painter(), o.x + 12.0, o.y + H - 62.0, said, colors.text);
            // i18n: Addons: agrees to add the addons listed
            if button(ui, o, 12.0, 120.0, "Add these", true) {
                self.accept();
                self.link.clear();
            } else if button(ui, o, 140.0, 80.0, "Cancel", true) {
                self.offered.clear();
            }
            return Outcome::Open;
        }
        let chosen = self.place.chosen.and_then(|i| self.addons.get(i)).cloned();
        let can_open = chosen
            .as_ref()
            .is_some_and(|a| !a.off && !a.catalogs.is_empty());
        // i18n: Addons: opens the chosen addon's channels or titles
        let open = button(ui, o, 12.0, 90.0, "Open", can_open);
        let off = chosen.as_ref().is_some_and(|a| a.off);
        // i18n: Addons: turns the chosen addon on or off (off: kept, not used)
        let name = if off { "Turn on" } else { "Turn off" };
        let turn = button(ui, o, 110.0, 90.0, name, chosen.is_some());
        let remove = button(ui, o, 208.0, 90.0, "Remove", chosen.is_some());
        // i18n: Addons: adds the addons a file lists
        let file = button(ui, o, 322.0, 150.0, "Add from a file...", true);
        if open || opened {
            self.open_addon();
        } else if turn && let Some(a) = self.place.chosen.and_then(|i| self.addons.get_mut(i)) {
            a.off = !a.off;
            self.keep();
        } else if remove && let Some(i) = self.place.chosen.take() {
            self.addons.remove(i);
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

    fn show_entries(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        let names: Vec<String> = b
            .addon
            .catalogs
            .iter()
            .map(|c| match c.name.as_str() {
                "" => format!("{} ({})", c.id, c.kind),
                n => format!("{n} ({})", c.kind),
            })
            .collect();
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let mut asked = false;
        let rc = r(o, 12.0, 14.0, 180.0, 22.0);
        if let Some(n) = winui::combo_light(ui, rc, &names, b.catalog, true, "addons-catalog") {
            asked |= n != b.catalog;
            b.catalog = n;
            if asked {
                b.genre = 0;
            }
        }
        let c = b.addon.catalogs.get(b.catalog).cloned().unwrap_or_default();
        // i18n: Addons: a catalogue's genres: every one of them
        let mut genres = vec![t("All genres")];
        genres.extend(c.genres.iter().map(String::as_str));
        let rc = r(o, 200.0, 14.0, 180.0, 22.0);
        let some = genres.len() > 1;
        if let Some(n) = winui::combo_light(ui, rc, &genres, b.genre, some, "addons-genre") {
            asked |= n != b.genre;
            b.genre = n;
            // A genre is chosen or words are searched, not both.
            b.search.clear();
        }
        let rc = r(o, 392.0, 14.0, W - 392.0 - 104.0, 22.0);
        let edit = winui::edit(ui, rc, &mut b.search, c.search, false);
        let kind = if c.search {
            ButtonKind::Default
        } else {
            ButtonKind::Disabled
        };
        let go = winui::button(
            ui,
            r(o, W - 92.0, 14.0, 80.0, 22.0),
            "Search",
            kind,
            true,
            None,
        );
        let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        asked |= go.clicked() || (enter && c.search);

        let rows: Vec<(String, String)> = b
            .entries
            .iter()
            .map(|e| (e.name.clone(), e.year.clone()))
            .collect();
        let area = r(o, 12.0, 46.0, LIST_W, 19.0 * ROW_H);
        let opened = rows_in(ui, area, "addons-entries", &rows, &mut b.place, "");
        let shown = b.place.chosen.and_then(|i| b.entries.get(i)).cloned();
        let more = c.pages && !b.end && !b.entries.is_empty();
        if let Some(e) = &shown {
            self.panel(ui, o, e.picture.as_deref(), &e.name, &e.about);
        }
        // i18n: Addons: goes back to the list before
        let back = button(ui, o, 12.0, 90.0, "Back", true);
        // i18n: Addons: shows the chosen channel's or title's videos
        let videos = button(ui, o, 110.0, 110.0, "Show videos", shown.is_some());
        // i18n: Addons: lists the catalogue's next entries too
        let more = button(ui, o, 228.0, 90.0, "More", more && self.waiting == 0);
        if back {
            self.go(View::List);
        } else if asked {
            self.ask_entries(false);
        } else if more {
            self.ask_entries(true);
        } else if videos || opened {
            self.ask_videos();
        }
        Outcome::Open
    }

    fn show_videos(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let View::Browse(b) = &mut self.view else {
            return Outcome::Open;
        };
        let Some((entry, videos, place)) = &mut b.open else {
            return Outcome::Open;
        };
        let title = winui::ellipsize(ui.painter(), &winui::tahoma(), &entry.name, W - 24.0);
        winui::text(ui.painter(), o.x + 12.0, o.y + 30.0, &title, colors.text);
        let rows: Vec<(String, String)> = videos
            .iter()
            .map(|v| (v.title.clone(), v.date.clone()))
            .collect();
        let area = r(o, 12.0, 46.0, LIST_W, 19.0 * ROW_H);
        let opened = rows_in(ui, area, "addons-videos", &rows, place, "");
        let chosen = place.chosen.and_then(|i| videos.get(i)).cloned();
        let (picture, about) = match &chosen {
            Some(v) => (v.picture.clone().or(entry.picture.clone()), String::new()),
            None => (entry.picture.clone(), entry.about.clone()),
        };
        let name = chosen
            .as_ref()
            .map_or(entry.name.clone(), |v| v.title.clone());
        let page = chosen.as_ref().and_then(|v| v.page.clone());
        self.panel(ui, o, picture.as_deref(), &name, &about);
        let back = button(ui, o, 12.0, 90.0, "Back", true);
        let torrent = page.as_ref().is_some_and(|p| p.starts_with("magnet:"));
        // i18n: Addons: plays the chosen video, on its page in the browser (a film: in the player)
        let play = button(ui, o, 110.0, 90.0, "Play", page.is_some());
        let download = button(ui, o, 208.0, 110.0, "Download", page.is_some());
        if chosen.is_some() && page.is_none() && self.waiting == 0 {
            // i18n: Addons: the chosen video has no page MDM can play or download it from (only its name is listed)
            self.note = t("The addon only lists this one: there is nothing to play or download.")
                .to_owned();
        } else if torrent && self.waiting == 0 {
            let hash = page.as_deref().and_then(addons::film_hash);
            let film = self.films.iter().find(|(h, _)| Some(h) == hash.as_ref());
            self.note = match film {
                Some((_, said)) => said.clone(),
                // i18n: Addons: a film's torrent is chosen: what the Play button does
                None => {
                    t("Play downloads the film and opens it once enough of it is here.").to_owned()
                }
            };
        } else if page.is_some() && self.waiting == 0 {
            self.note.clear();
        }
        if back {
            self.fresh();
            self.note.clear();
            if let View::Browse(b) = &mut self.view {
                b.open = None;
            }
        } else if let Some(page) = page {
            if play || (opened && !torrent) {
                return Outcome::Done(Act::Play(page));
            }
            if download || opened {
                return Outcome::Done(Act::Download(page));
            }
        }
        Outcome::Open
    }

    fn show_finding(&mut self, ui: &mut Ui, o: Pos2) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        let View::Finding(f) = &mut self.view else {
            return Outcome::Open;
        };
        let file = f
            .video
            .file_name()
            .map(|n| n.to_string_lossy().into_owned());
        let file = file.unwrap_or_default();
        let file = winui::ellipsize(ui.painter(), &winui::tahoma(), &file, W - 24.0);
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
            r(o, W - 92.0, 36.0, 80.0, 22.0),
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
        let area = r(o, 12.0, 68.0, W - 24.0, 18.0 * ROW_H);
        // i18n: Addons, Find subtitles: before a search; what is sent, and to whom
        let empty = t(
            "Search sends the title to Stremio's list of titles, then its number to your addons.",
        );
        let empty = if self.waiting == 0 && self.note.is_empty() {
            empty
        } else {
            ""
        };
        let opened = rows_in(ui, area, "addons-finding", &rows, &mut f.place, empty);
        let chosen = f.place.chosen.is_some_and(|i| i < rows.len());
        let back = button(ui, o, 12.0, 90.0, "Back", true);
        let (next, langs) = if found {
            let all = languages(&f.found);
            // i18n: Addons, Find subtitles: subtitles in every language
            let mut items = vec![t("All languages")];
            items.extend(all.iter().map(String::as_str));
            let rc = r(o, 250.0, H - 34.0, 180.0, 22.0);
            let picked = winui::combo_light(ui, rc, &items, f.lang, true, "addons-lang");
            // i18n: Addons, Find subtitles: saves the chosen subtitle beside the video
            (button(ui, o, 110.0, 120.0, "Save subtitle", chosen), picked)
        } else {
            // i18n: Addons, Find subtitles: looks for the chosen title's subtitles
            (button(ui, o, 110.0, 120.0, "Find subtitles", chosen), None)
        };
        if let Some(n) = langs
            && n != f.lang
        {
            f.lang = n;
            f.place = Place::default();
        }
        if back {
            if found {
                f.of = None;
                f.place = Place {
                    first: 0,
                    chosen: Some(0),
                };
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
        let x = 12.0 + LIST_W + 12.0;
        let room = r(o, x, 46.0, W - x - 12.0, 200.0);
        if let Some(url) = url {
            if self.pictures.len() > PICTURES && !self.pictures.contains_key(url) {
                self.pictures.clear();
            }
            let asks = &mut self.asks;
            let p = self.pictures.entry(url.to_owned()).or_insert_with(|| {
                asks.push(Ask {
                    want: Want::Picture,
                    url: url.to_owned(),
                });
                Picture::Asked
            });
            if let Picture::Came(img) = p {
                let img = std::mem::take(img);
                *p = Picture::Shown(ui.ctx().load_texture(
                    "addons-picture",
                    img,
                    egui::TextureOptions::LINEAR,
                ));
            }
            if let Picture::Shown(tex) = p {
                let size = tex.size_vec2();
                let scale = (room.width() / size.x).min(room.height() / size.y).min(1.0);
                ui.painter().image(
                    tex.id(),
                    Rect::from_center_size(room.center(), size * scale),
                    Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                    egui::Color32::WHITE,
                );
            }
        }
        let p = ui.painter();
        let mut y = room.bottom() + 20.0;
        for (s, ink, most) in [(name, colors.text, 3), (about, colors.muted, 7)] {
            for line in winui::wrap_lines_font(p, winui::tahoma(), s, room.width())
                .iter()
                .take(most)
            {
                winui::text(p, room.left(), y, line, ink);
                y += 16.0;
            }
            y += 6.0;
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

/// A button of the window's bottom row.
fn button(ui: &mut Ui, o: Pos2, x: f32, w: f32, name: &str, on: bool) -> bool {
    let kind = if on {
        ButtonKind::Normal
    } else {
        ButtonKind::Disabled
    };
    let clicked = winui::button(ui, r(o, x, H - 34.0, w, 22.0), name, kind, false, None).clicked();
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
    let colors = *crate::theme::colors();
    let p = ui.painter().clone();
    p.rect_filled(area, 0.0, colors.list);
    let fit = (area.height() / ROW_H) as usize;
    let last = rows.len().saturating_sub(fit);
    if ui.rect_contains_pointer(area) {
        let by = (ui.input(|i| i.smooth_scroll_delta.y) / ROW_H) as i64;
        place.first = (place.first as i64 - by).max(0) as usize;
    }
    place.first = place.first.min(last);
    let bar = if last > 0 {
        crate::scrollbar::THICK + 1.0
    } else {
        0.0
    };
    let mut opened = false;
    for (k, (name, more)) in rows.iter().skip(place.first).take(fit).enumerate() {
        let i = place.first + k;
        let row = Rect::from_min_size(
            egui::pos2(area.left(), area.top() + k as f32 * ROW_H),
            egui::vec2(area.width() - bar, ROW_H),
        );
        let resp = ui.interact(row, egui::Id::unique((id, i)), Sense::click());
        if resp.clicked() || resp.double_clicked() {
            place.chosen = Some(i);
        }
        opened |= resp.double_clicked();
        let chosen = place.chosen == Some(i);
        let said = format!("{name}  {more}");
        winui::expose(&resp, egui::Role::ListBoxOption, &said, true, Some(chosen));
        if chosen {
            p.rect_filled(row, 0.0, colors.selection);
        } else if resp.hovered() {
            p.rect_filled(row, 0.0, colors.selection_inactive);
        }
        let (ink, soft) = if chosen {
            (colors.selection_text, colors.selection_muted)
        } else {
            (colors.text, colors.muted)
        };
        let font = FontId::proportional(12.0);
        let y = row.center().y;
        let more = winui::ellipsize(&p, &font, more, area.width() * 0.5);
        let end = p.text(
            egui::pos2(row.right() - 6.0, y),
            Align2::RIGHT_CENTER,
            more,
            font.clone(),
            soft,
        );
        let room = end.left() - row.left() - 18.0;
        let name = winui::ellipsize(&p, &font, name, room);
        p.text(
            egui::pos2(row.left() + 6.0, y),
            Align2::LEFT_CENTER,
            name,
            font,
            ink,
        );
    }
    if rows.is_empty() {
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
        let (n, page) = (rows.len() as f32, fit as f32);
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
            ..AddonsWindow::new()
        }
    }

    /// An addon read is only offered: nothing is added until the user says so.
    #[test]
    fn an_addon_is_offered_before_it_is_added() {
        let mut w = empty();
        w.add_link("https://a.example/manifest.json");
        assert_eq!(w.asks.len(), 1);
        let ask = w.asks.pop().unwrap();
        assert_eq!(ask.url, "https://a.example/manifest.json");
        let m = br#"{"name":"A","resources":["subtitles"],"catalogs":[]}"#;
        w.came(ask.want, Ok(m.to_vec()));
        assert!(w.addons.is_empty() && w.offered.len() == 1 && w.waiting == 0);
        // One of streams only isn't even offered.
        w.offered.clear();
        w.add_link("https://t.example");
        let ask = w.asks.pop().unwrap();
        w.came(
            ask.want,
            Ok(br#"{"name":"T","resources":["stream"]}"#.to_vec()),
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
}
