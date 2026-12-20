//! The Torrent search window (beyond IDM): type what you are after, the providers answer, and what
//! they found is a list. Adding a result opens Add torrent on it, exactly as any magnet link or
//! .torrent address does — nothing is added without the user's yes.
//!
//! The window owns nothing of the app's: it asks (`Act`) and the app does (fetches, opens Add
//! torrent). Results arrive through [`SearchWindow::found`], one provider at a time.

use egui::{Align2, FontId, Sense, Stroke, Ui};

use crate::dialogs::{Outcome, window};
use crate::search::{Hit, Provider};
use crate::winui::{self, ButtonKind, r};

/// What the window asks of the app.
pub enum Act {
    /// Ask these providers for this query.
    Search(String, Vec<Provider>),
    /// Open Add torrent on this result's link (a magnet or a .torrent's address).
    Download(String),
    /// Show the folder provider files go in, so one can be added.
    OpenSources,
    /// Fetch this cover picture (the chosen result's).
    Cover(String),
}

const ROW_H: f32 = 20.0;
/// The window's width: the list (736 px) and the chosen result's cover beside it.
const W: f32 = 920.0;
// The columns' right edges (Source: its left edge), from the list's right.
const SIZE_X: f32 = 286.0;
const SEEDS_X: f32 = 230.0;
const PEERS_X: f32 = 180.0;
const SOURCE_X: f32 = 166.0;
const ROWS: usize = 17;

pub struct SearchWindow {
    pub query: String,
    providers: Vec<Provider>,
    hits: Vec<Hit>,
    selected: Option<usize>,
    first: usize,
    /// How many providers are still to answer.
    waiting: usize,
    /// One line per provider: how many it gave, or what went wrong.
    notes: Vec<String>,
    searched: bool,
    /// "Add a source...": the form in place of the list.
    adding: Option<NewSource>,
    /// The column the results are sorted by, and whether the other way round (largest first).
    sort: Option<(Col, bool)>,
    /// The sources unticked in "Search in:" (by id): not asked, until ticked again. Kept in the
    /// search folder's `off.txt`.
    off: std::collections::HashSet<String>,
    /// The chosen results' cover pictures, by address: asked, come (a picture, then its
    /// texture), or none.
    covers: std::collections::HashMap<String, Cover>,
}

/// The results list's columns, for sorting.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Col {
    Name,
    Size,
    Seeds,
    Peers,
    Source,
}

enum Cover {
    Asked,
    Came(egui::ColorImage),
    Shown(egui::TextureHandle),
    None,
}

/// A source being added: its name, its search address, its kind, and why Save refused it.
#[derive(Default)]
struct NewSource {
    name: String,
    url: String,
    kind: crate::search::SourceKind,
    /// A web page source: what its result pages' addresses contain.
    follow: String,
    error: Option<String>,
}

impl SearchWindow {
    pub fn new(providers: Vec<Provider>) -> Self {
        SearchWindow {
            query: String::new(),
            providers,
            hits: Vec::new(),
            selected: None,
            first: 0,
            waiting: 0,
            notes: Vec::new(),
            searched: false,
            adding: None,
            sort: None,
            covers: Default::default(),
            off: crate::search::off().into_iter().collect(),
        }
    }

    /// A provider's answer, as it comes in: its hits appended and a line saying what it gave.
    pub fn found(&mut self, provider: &str, result: Result<Vec<Hit>, String>) {
        self.waiting = self.waiting.saturating_sub(1);
        match result {
            Ok(hits) => {
                // i18n: torrent search: how many results a source gave ("Internet Archive: 12 results")
                let count = crate::i18n::tn(hits.len() as u64, "{n} result", "{n} results");
                self.notes.push(format!("{provider}: {count}"));
                self.hits.extend(hits);
                self.resort();
            }
            Err(e) => self.notes.push(format!("{provider}: {e}")),
        }
    }

    /// A heading clicked: sorted by its column, or that column the other way round. Numbers
    /// (size, seeds, peers) go largest first, names A to Z; a result without the value last.
    fn sort_by(&mut self, col: Col) {
        let down = match self.sort {
            Some((by, down)) if by == col => !down,
            _ => matches!(col, Col::Size | Col::Seeds | Col::Peers),
        };
        self.sort = Some((col, down));
        self.selected = None;
        self.first = 0;
        self.resort();
    }

    fn resort(&mut self) {
        let Some((col, down)) = self.sort else { return };
        let way = |o: std::cmp::Ordering| if down { o.reverse() } else { o };
        let number = |a: Option<u64>, b: Option<u64>| match (a, b) {
            (Some(a), Some(b)) => way(a.cmp(&b)),
            (Some(_), None) => std::cmp::Ordering::Less,
            (None, Some(_)) => std::cmp::Ordering::Greater,
            (None, None) => std::cmp::Ordering::Equal,
        };
        self.hits.sort_by(|a, b| match col {
            Col::Name => way(a.name.to_lowercase().cmp(&b.name.to_lowercase())),
            Col::Source => way(a.source.to_lowercase().cmp(&b.source.to_lowercase())),
            Col::Size => number(a.size, b.size),
            Col::Seeds => number(a.seeds.map(u64::from), b.seeds.map(u64::from)),
            Col::Peers => number(a.peers.map(u64::from), b.peers.map(u64::from)),
        });
    }

    /// A cover picture the app fetched (or why it couldn't).
    pub fn cover_came(&mut self, url: String, res: Result<egui::ColorImage, String>) {
        let cover = match res {
            Ok(img) => Cover::Came(img),
            Err(e) => {
                tracing::debug!("search: no cover picture: {e}");
                Cover::None
            }
        };
        self.covers.insert(url, cover);
    }

    /// The panel beside the list: the chosen result's cover, then its whole name, size, seeds
    /// and peers, and source; a hint while none is chosen. Returns a cover to fetch.
    fn panel(&mut self, ui: &Ui, area: egui::Rect) -> Option<String> {
        let colors = *crate::theme::colors();
        let p = ui.painter().clone();
        p.rect_filled(area, 0.0, colors.list);
        p.rect_stroke(
            area,
            0.0,
            Stroke::new(1.0, colors.list_frame),
            egui::StrokeKind::Inside,
        );
        let inner = area.shrink(8.0);
        let Some(hit) = self.selected.and_then(|i| self.hits.get(i)).cloned() else {
            // i18n: torrent search: the panel beside the results while none is chosen
            let hint = crate::i18n::t("Choose a result to see its picture and details.");
            let g = p.layout(
                hint.to_owned(),
                FontId::proportional(12.0),
                colors.muted,
                inner.width(),
            );
            let at = egui::pos2(
                inner.center().x - g.size().x / 2.0,
                inner.center().y - g.size().y / 2.0,
            );
            p.galley(at, g, colors.muted);
            return None;
        };
        let picture = egui::Rect::from_min_size(inner.min, egui::vec2(inner.width(), 170.0));
        let ask = self.cover(ui, picture);
        // Its whole name, at most four lines, then what it is.
        let clip = p.with_clip_rect(egui::Rect::from_min_max(
            egui::pos2(inner.left(), picture.bottom() + 8.0),
            egui::pos2(inner.right(), picture.bottom() + 8.0 + 4.0 * 16.0),
        ));
        let name = clip.layout(
            hit.name.clone(),
            FontId::proportional(13.0),
            colors.text,
            inner.width(),
        );
        let name_h = name.size().y.min(4.0 * 16.0);
        clip.galley(
            egui::pos2(inner.left(), picture.bottom() + 8.0),
            name,
            colors.text,
        );
        let mut y = picture.bottom() + 8.0 + name_h + 10.0;
        let mut line = |label: &str, value: String, color: egui::Color32| {
            if value.is_empty() {
                return;
            }
            p.text(
                egui::pos2(inner.left(), y),
                Align2::LEFT_TOP,
                format!("{}: ", crate::i18n::t(label)),
                FontId::proportional(12.0),
                colors.muted,
            );
            p.text(
                egui::pos2(inner.right(), y),
                Align2::RIGHT_TOP,
                value,
                FontId::proportional(12.0),
                color,
            );
            y += 18.0;
        };
        line(
            "Size",
            hit.size.map(crate::model::size).unwrap_or_default(),
            colors.text,
        );
        let seeds_color = if hit.seeds.unwrap_or(0) > 0 {
            colors.success
        } else {
            colors.text
        };
        line(
            "Seeds",
            hit.seeds.map(|n| n.to_string()).unwrap_or_default(),
            seeds_color,
        );
        line(
            "Peers",
            hit.peers.map(|n| n.to_string()).unwrap_or_default(),
            colors.text,
        );
        chip(
            &p,
            egui::pos2(inner.left(), y + 2.0),
            &hit.source,
            inner.width(),
            false,
        );
        ask
    }

    /// The chosen result's cover in `area`, fitted; "No picture" when it has none. Returns a
    /// cover to fetch, the first time one is shown.
    fn cover(&mut self, ui: &Ui, area: egui::Rect) -> Option<String> {
        let colors = *crate::theme::colors();
        let p = ui.painter();
        let url = self
            .selected
            .and_then(|i| self.hits.get(i))
            .and_then(|h| h.cover.clone());
        let mut ask = None;
        let state = url.as_ref().map(|u| {
            self.covers.entry(u.clone()).or_insert_with(|| {
                ask = Some(u.clone());
                Cover::Asked
            })
        });
        if let Some(c @ Cover::Came(_)) = state {
            let Cover::Came(img) = std::mem::replace(c, Cover::None) else {
                unreachable!()
            };
            *c = Cover::Shown(ui.ctx().load_texture(
                "search-cover",
                img,
                egui::TextureOptions::LINEAR,
            ));
        }
        let shown = url.as_ref().and_then(|u| match self.covers.get(u) {
            Some(Cover::Shown(t)) => Some(t.clone()),
            _ => None,
        });
        if let Some(t) = shown {
            let room = area.shrink(6.0);
            let size = t.size_vec2();
            let scale = (room.width() / size.x).min(room.height() / size.y).min(1.0);
            let rect = egui::Rect::from_center_size(room.center(), size * scale);
            p.image(
                t.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        } else {
            let said = match url.as_ref().and_then(|u| self.covers.get(u)) {
                // i18n: torrent search: the chosen result's cover picture is being fetched
                Some(Cover::Asked) => crate::i18n::t("Loading the picture..."),
                // i18n: torrent search: the chosen result has no cover picture (or none is chosen)
                _ => crate::i18n::t("No picture"),
            };
            p.text(
                area.center(),
                Align2::CENTER_CENTER,
                said,
                FontId::proportional(12.0),
                colors.muted,
            );
        }
        ask
    }

    /// The providers are asking: the old answer is gone.
    pub fn searching(&mut self, count: usize) {
        self.hits.clear();
        self.selected = None;
        self.first = 0;
        self.notes.clear();
        self.waiting = count;
        self.searched = true;
    }

    pub fn show(&mut self, ctx: &egui::Context) -> Outcome<Act> {
        let colors = *crate::theme::colors();
        window(
            ctx,
            "torrent-search",
            // i18n: torrent search window: its title
            "Torrent search",
            [W, 500.0],
            true,
            colors.window,
            |ui, o| {
                let p = ui.painter().clone();
                // ---- the query ----
                // i18n: torrent search: the label beside its search box
                winui::text(
                    &p,
                    o.x + 12.0,
                    o.y + 32.0,
                    crate::i18n::t("Search for:"),
                    colors.text,
                );
                let edit_rect = r(o, 84.0, 18.0, W - 84.0 - 96.0 - 24.0, 22.0);
                let edit = winui::edit(ui, edit_rect, &mut self.query, true, false);
                // i18n: torrent search: the button that asks the sources
                let go = winui::button(
                    ui,
                    r(o, W - 96.0 - 12.0, 18.0, 96.0, 22.0),
                    "Search",
                    ButtonKind::Default,
                    true,
                    None,
                )
                .clicked();
                let enter = edit.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if self.adding.is_none() && self.sources_row(ui, o) {
                    self.adding = Some(NewSource {
                        kind: crate::search::SourceKind::Torznab,
                        ..NewSource::default()
                    });
                }
                if (go || enter) && !self.query.trim().is_empty() {
                    let asked: Vec<Provider> = self
                        .providers
                        .iter()
                        .filter(|p| !self.off.contains(&p.id))
                        .cloned()
                        .collect();
                    if asked.is_empty() {
                        // i18n: torrent search: Search with every source unticked in "Search in:"
                        self.notes = vec![crate::i18n::t("Tick a source to search in.").to_owned()];
                        self.searched = true;
                        return Outcome::Open;
                    }
                    return Outcome::Done(Act::Search(self.query.trim().to_owned(), asked));
                }

                // ---- the results ----
                // Column headers, in the ink a column heading has.
                let head = o.y + 80.0;
                // i18n: torrent search: the results list's columns
                if self.adding.is_some() {
                    return self.add_form(ui, o);
                }
                let right = o.x + 12.0 + 736.0;
                // The headings' band, as the download list's: its own shade and a line under it.
                let band = egui::Rect::from_min_max(
                    egui::pos2(o.x + 12.0, o.y + 68.0),
                    egui::pos2(right, o.y + 88.0),
                );
                p.rect_filled(band, 0.0, colors.header);
                p.line_segment(
                    [band.left_bottom(), band.right_bottom()],
                    Stroke::new(1.0, colors.header_line),
                );
                let mut heads = vec![(
                    Col::Name,
                    winui::text(&p, o.x + 18.0, head, crate::i18n::t("Name"), colors.text),
                )];
                // i18n: torrent search: the results list's columns (Seeds: computers sharing the whole torrent; Peers: computers downloading it)
                for (col, x, title) in [
                    (Col::Size, SIZE_X, "Size"),
                    (Col::Seeds, SEEDS_X, "Seeds"),
                    (Col::Peers, PEERS_X, "Peers"),
                ] {
                    let drawn = p.text(
                        egui::pos2(right - x, head),
                        Align2::RIGHT_CENTER,
                        crate::i18n::t(title),
                        FontId::proportional(12.0),
                        colors.text,
                    );
                    heads.push((col, drawn));
                }
                // i18n: torrent search: the column naming where a result came from
                let source = winui::text(
                    &p,
                    right - SOURCE_X,
                    head,
                    crate::i18n::t("Source"),
                    colors.text,
                );
                heads.push((Col::Source, source));
                // A click on a column's heading sorts by it (again: the other way round); its
                // heading carries a small triangle pointing the way it is sorted.
                let edges = [
                    o.x + 12.0,
                    right - 350.0,
                    right - 282.0,
                    right - 226.0,
                    right - 170.0,
                    right,
                ];
                // Dividers between the headings.
                for x in &edges[1..edges.len() - 1] {
                    p.line_segment(
                        [
                            egui::pos2(*x, band.top() + 4.0),
                            egui::pos2(*x, band.bottom() - 4.0),
                        ],
                        Stroke::new(1.0, colors.header_sep),
                    );
                }
                for (k, (col, drawn)) in heads.iter().enumerate() {
                    let area = egui::Rect::from_min_max(
                        egui::pos2(edges[k], o.y + 70.0),
                        egui::pos2(edges[k + 1], o.y + 88.0),
                    );
                    let id = egui::Id::unique(("search-head", k));
                    if ui.interact(area, id, Sense::click()).clicked() {
                        self.sort_by(*col);
                    }
                    if let Some((by, down)) = self.sort
                        && by == *col
                    {
                        let x = if matches!(col, Col::Name | Col::Source) {
                            drawn.right() + 8.0
                        } else {
                            drawn.left() - 8.0
                        };
                        let y = drawn.center().y;
                        let (tip, base) = if down { (3.0, -3.0) } else { (-3.0, 3.0) };
                        p.add(egui::Shape::convex_polygon(
                            vec![
                                egui::pos2(x - 4.0, y + base),
                                egui::pos2(x + 4.0, y + base),
                                egui::pos2(x, y + tip),
                            ],
                            colors.sort_arrow,
                            Stroke::NONE,
                        ));
                    }
                }
                let list = r(o, 12.0, 88.0, 736.0, ROWS as f32 * ROW_H);
                p.rect_filled(list, 0.0, colors.list);
                self.list(ui, list);
                // Nothing listed: what to do, or what is happening, in the list's middle.
                if self.hits.is_empty() {
                    let said = if self.waiting > 0 {
                        format!("{}…", crate::i18n::t("Asking the sources"))
                    } else if !self.searched {
                        crate::i18n::t("Type what you are looking for and press Search.").to_owned()
                    } else {
                        // i18n: torrent search: a search that found nothing
                        crate::i18n::t(
                            "Nothing found. Try other words, or tick more sources under Search in.",
                        )
                        .to_owned()
                    };
                    p.text(
                        list.center(),
                        Align2::CENTER_CENTER,
                        said,
                        FontId::proportional(13.0),
                        colors.muted,
                    );
                }
                // The list and its headings in one frame, as the download list's.
                p.rect_stroke(
                    band.union(list),
                    0.0,
                    Stroke::new(1.0, colors.list_frame),
                    egui::StrokeKind::Inside,
                );
                // The chosen result beside the list: its cover, then what it is.
                let side = egui::Rect::from_min_max(
                    egui::pos2(o.x + 760.0, band.top()),
                    egui::pos2(o.x + W - 12.0, list.bottom()),
                );
                if let Some(url) = self.panel(ui, side) {
                    return Outcome::Done(Act::Cover(url));
                }

                // ---- what each provider said ----
                let note = if self.waiting > 0 {
                    // i18n: torrent search: the sources are still being asked
                    format!("{}…", crate::i18n::t("Asking the sources"))
                } else if self.notes.is_empty() && !self.searched {
                    // i18n: torrent search: what to do before anything is searched
                    crate::i18n::t("Type what you are looking for and press Search.").to_owned()
                } else {
                    self.notes.join("     ·     ")
                };
                winui::text(&p, o.x + 12.0, list.bottom() + 19.0, &note, colors.muted);

                // ---- the buttons ----
                // i18n: torrent search: opens Add torrent on the chosen result
                let add = winui::button(
                    ui,
                    r(o, W - 200.0, 466.0, 100.0, 22.0),
                    "Download",
                    if self
                        .selected
                        .and_then(|i| self.hits.get(i))
                        .and_then(|h| h.link())
                        .is_some()
                    {
                        ButtonKind::Default
                    } else {
                        ButtonKind::Disabled
                    },
                    false,
                    None,
                )
                .clicked();
                // i18n: torrent search: opens the form that adds a site to search
                let folder = winui::button(
                    ui,
                    r(o, 12.0, 466.0, 136.0, 22.0),
                    "Add a source...",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                // i18n: the dialog's Close button
                let close = winui::button(
                    ui,
                    r(o, W - 92.0, 466.0, 80.0, 22.0),
                    "Close",
                    ButtonKind::Normal,
                    false,
                    None,
                )
                .clicked();
                if close || winui::escape_pressed(ui) {
                    Outcome::Closed
                } else if folder {
                    self.adding = Some(NewSource {
                        kind: crate::search::SourceKind::Torznab,
                        ..NewSource::default()
                    });
                    Outcome::Open
                } else if add {
                    match self
                        .selected
                        .and_then(|i| self.hits.get(i))
                        .and_then(|h| h.link())
                    {
                        Some(link) => Outcome::Done(Act::Download(link.to_owned())),
                        None => Outcome::Open,
                    }
                } else {
                    Outcome::Open
                }
            },
        )
    }

    /// "Search in:": a tick box for each source (unticked ones aren't asked; kept for the next
    /// start), then "Add...". Returns whether "Add..." was clicked.
    fn sources_row(&mut self, ui: &mut Ui, o: egui::Pos2) -> bool {
        let colors = *crate::theme::colors();
        let p = ui.painter().clone();
        let add_w = 70.0;
        let limit = o.x + W - 12.0 - add_w - 8.0;
        let mut x = o.x + 84.0;
        let mut changed = false;
        for src in &self.providers {
            let end = winui::checkbox_caption_end(&p, x, &src.name);
            if end > limit {
                break;
            }
            let was = !self.off.contains(&src.id);
            let mut on = was;
            let _ = winui::checkbox(ui, egui::pos2(x, o.y + 50.0), &mut on, &src.name, true);
            if on != was {
                if on {
                    self.off.remove(&src.id);
                } else {
                    self.off.insert(src.id.clone());
                }
                changed = true;
            }
            x = end + 16.0;
        }
        if changed {
            let off: Vec<String> = self.off.iter().cloned().collect();
            if let Err(e) = crate::search::set_off(&off) {
                tracing::warn!("search: the sources' choice wasn't kept: {e}");
            }
        }
        // i18n: torrent search: opens the form that adds a site to search (beside the sources' tick boxes)
        let add_rect = r(o, x - o.x, 46.0, add_w, 22.0);
        // i18n: torrent search: the label before the sources' tick boxes
        winui::text(
            &p,
            o.x + 12.0,
            winui::label_beside(add_rect),
            crate::i18n::t("Search in:"),
            colors.text,
        );
        winui::button(ui, add_rect, "Add...", ButtonKind::Normal, false, None).clicked()
    }

    /// "Add a source...": a site's name, its search address and what it answers with (a
    /// Torznab indexer, an RSS feed, or the site's own search page, with what its result pages'
    /// addresses contain), saved as a source file in the data folder's `search` directory and
    /// searched from then on; and the sources added so far, each with Remove.
    fn add_form(&mut self, ui: &mut Ui, o: egui::Pos2) -> Outcome<Act> {
        use crate::search::SourceKind;
        let colors = *crate::theme::colors();
        let p = ui.painter().clone();
        let Some(f) = self.adding.as_mut() else {
            return Outcome::Open;
        };
        // i18n: torrent search, adding a source: the source's name
        let name_rect = r(o, 160.0, 76.0, 576.0, 22.0);
        winui::text(
            &p,
            o.x + 12.0,
            winui::label_beside(name_rect),
            crate::i18n::t("Name:"),
            colors.text,
        );
        winui::edit(ui, name_rect, &mut f.name, true, false);
        // i18n: torrent search, adding a source: the web address that searches the site
        let url_rect = r(o, 160.0, 108.0, 576.0, 22.0);
        winui::text(
            &p,
            o.x + 12.0,
            winui::label_beside(url_rect),
            crate::i18n::t("Search address:"),
            colors.text,
        );
        winui::edit(ui, url_rect, &mut f.url, true, false);
        // i18n: torrent search, adding a source: how to write its address; keep {query} and {page} as they are
        let hint = crate::i18n::t(
            "Write {query} where the words you search for go, and {page} where a page number goes (pages 1 to 5 are read).",
        );
        winui::text(&p, o.x + 160.0, o.y + 148.0, hint, colors.muted);
        // What the site answers with: one of three, ticked like radio buttons.
        let mut x = o.x + 160.0;
        for (kind, caption) in [
            // i18n: torrent search, adding a source: what the address answers with (a Torznab indexer)
            (SourceKind::Torznab, "Torznab (Jackett, Prowlarr)"),
            // i18n: torrent search, adding a source: what the address answers with (a feed)
            (SourceKind::Rss, "RSS feed"),
            // i18n: torrent search, adding a source: what the address answers with (the site's own search page)
            (SourceKind::Page, "Web page"),
        ] {
            let mut on = f.kind == kind;
            let _ = winui::checkbox(ui, egui::pos2(x, o.y + 160.0), &mut on, caption, true);
            if on {
                f.kind = kind;
            }
            x = winui::checkbox_caption_end(&p, x, caption) + 24.0;
        }
        let about = match f.kind {
            // i18n: torrent search, adding a source: what a Torznab source is
            SourceKind::Torznab => crate::i18n::t(
                "Jackett and Prowlarr give a Torznab address for each site they search; it brings seeds, peers and covers.",
            ),
            // i18n: torrent search, adding a source: what an RSS source is
            SourceKind::Rss => {
                crate::i18n::t("A feed of torrents (RSS or Atom) that takes a search.")
            }
            // i18n: torrent search, adding a source: what a web page source is
            SourceKind::Page => crate::i18n::t(
                "The site's own search page: its magnet and .torrent links are taken, and its results' own pages are read for theirs.",
            ),
        };
        winui::text(&p, o.x + 160.0, o.y + 196.0, about, colors.muted);
        let mut y = 212.0;
        if f.kind == SourceKind::Page {
            let follow_rect = r(o, 160.0, y, 300.0, 22.0);
            // i18n: torrent search, adding a web page source: the text each result page's address contains
            winui::text(
                &p,
                o.x + 12.0,
                winui::label_beside(follow_rect),
                crate::i18n::t("Result links contain:"),
                colors.text,
            );
            winui::edit(ui, follow_rect, &mut f.follow, true, false);
            // i18n: torrent search, adding a web page source: what to write in "Result links contain"
            let how = crate::i18n::t(
                "Part of each result's own page address (look at one on the site). Empty: only links on the search page itself.",
            );
            winui::text(&p, o.x + 160.0, o.y + 252.0, how, colors.muted);
            y = 264.0;
        }
        if let Some(why) = &f.error {
            winui::text(&p, o.x + 160.0, o.y + y + 18.0, why, colors.text);
        }
        // The sources added so far, each with Remove (a built-in one is only unticked).
        let builtins: Vec<String> = crate::search::builtins()
            .into_iter()
            .map(|b| b.id)
            .collect();
        let mine: Vec<(String, String)> = self
            .providers
            .iter()
            .filter(|s| !builtins.contains(&s.id))
            .map(|s| (s.id.clone(), s.name.clone()))
            .take(5)
            .collect();
        let mut removed = None;
        for (k, (id, name)) in mine.iter().enumerate() {
            let row = r(o, W - 12.0 - 100.0, 316.0 + k as f32 * 28.0, 100.0, 22.0);
            if k == 0 {
                // i18n: torrent search, adding a source: the list of sources added so far
                winui::text(
                    &p,
                    o.x + 12.0,
                    winui::label_beside(row),
                    crate::i18n::t("Your sources:"),
                    colors.text,
                );
            }
            winui::text(&p, o.x + 160.0, winui::label_beside(row), name, colors.text);
            // i18n: torrent search, adding a source: removes one of the sources added so far
            if winui::button(ui, row, "Remove", ButtonKind::Normal, false, None).clicked() {
                removed = Some(id.clone());
            }
        }
        if let Some(id) = removed {
            match crate::search::remove_source(&id) {
                Ok(()) => {
                    self.providers.retain(|s| s.id != id);
                    self.off.remove(&id);
                }
                Err(why) => {
                    if let Some(f) = self.adding.as_mut() {
                        f.error = Some(why);
                    }
                }
            }
            return Outcome::Open;
        }
        let Some(f) = self.adding.as_mut() else {
            return Outcome::Open;
        };
        // i18n: torrent search, adding a source: shows the folder its file is saved in
        let folder = winui::button(
            ui,
            r(o, 12.0, 466.0, 136.0, 22.0),
            "Sources folder...",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        // i18n: torrent search, adding a source: saves it
        let save = winui::button(
            ui,
            r(o, W - 200.0, 466.0, 100.0, 22.0),
            "Save",
            ButtonKind::Default,
            false,
            None,
        )
        .clicked();
        let cancel = winui::button(
            ui,
            r(o, W - 92.0, 466.0, 80.0, 22.0),
            "Cancel",
            ButtonKind::Normal,
            false,
            None,
        )
        .clicked();
        if cancel || winui::escape_pressed(ui) {
            self.adding = None;
        } else if folder {
            return Outcome::Done(Act::OpenSources);
        } else if save || winui::enter_pressed(ui) {
            match crate::search::save_source(&f.name, &f.url, f.kind, &f.follow) {
                Ok(source) => {
                    // i18n: torrent search: a source was added ("Example: added")
                    self.notes = vec![format!("{}: {}", source.name, crate::i18n::t("added"))];
                    self.providers.push(source);
                    self.adding = None;
                }
                Err(why) => f.error = Some(why),
            }
        }
        Outcome::Open
    }

    /// The list: one row per hit, the chosen one filled, the wheel scrolling through the rest.
    fn list(&mut self, ui: &mut Ui, area: egui::Rect) {
        let colors = *crate::theme::colors();
        let p = ui.painter().clone();
        if ui.rect_contains_pointer(area) {
            let wheel = ui.input(|i| i.smooth_scroll_delta.y);
            let rows = (wheel / ROW_H) as i32;
            if rows != 0 {
                let last = (self.hits.len() as i32 - ROWS as i32).max(0);
                self.first = (self.first as i32 - rows).clamp(0, last) as usize;
            }
        }
        let shown: Vec<(usize, Hit)> = self
            .hits
            .iter()
            .skip(self.first)
            .take(ROWS)
            .cloned()
            .enumerate()
            .map(|(i, h)| (self.first + i, h))
            .collect();
        for (k, (index, hit)) in shown.iter().enumerate() {
            let top = area.top() + k as f32 * ROW_H;
            let row = egui::Rect::from_min_size(
                egui::pos2(area.left(), top),
                egui::vec2(area.width(), ROW_H),
            );
            let response =
                ui.interact(row, egui::Id::unique(("search-hit", index)), Sense::click());
            if self.selected == Some(*index) {
                p.rect_filled(row, 0.0, colors.selection);
            } else if response.hovered() {
                p.rect_filled(row, 0.0, colors.selection_inactive);
            }
            if response.clicked() {
                self.selected = Some(*index);
            }
            if response.double_clicked()
                && let Some(link) = hit.link()
            {
                // The list's own double-click, as every list in the app: act on the row.
                self.selected = Some(*index);
                let _ = link;
            }
            let chosen = self.selected == Some(*index);
            let text_color = if chosen {
                colors.selection_text
            } else {
                colors.text
            };
            let middle = top + ROW_H / 2.0;
            let name = fit(&p, &hit.name, area.width() - SIZE_X - 80.0);
            p.text(
                egui::pos2(area.left() + 6.0, middle),
                Align2::LEFT_CENTER,
                name,
                FontId::proportional(12.0),
                text_color,
            );
            let muted = if chosen {
                colors.selection_muted
            } else {
                colors.muted
            };
            let count = |n: Option<u32>| n.map(|n| n.to_string()).unwrap_or_default();
            // Seeds in the colour of something going well when there are any.
            let seeds_color = if chosen {
                muted
            } else if hit.seeds.unwrap_or(0) > 0 {
                colors.success
            } else {
                colors.muted
            };
            for (x, value, color) in [
                (
                    SIZE_X,
                    hit.size.map(crate::model::size).unwrap_or_default(),
                    muted,
                ),
                (SEEDS_X, count(hit.seeds), seeds_color),
                (PEERS_X, count(hit.peers), muted),
            ] {
                p.text(
                    egui::pos2(area.right() - x, middle),
                    Align2::RIGHT_CENTER,
                    value,
                    FontId::proportional(12.0),
                    color,
                );
            }
            chip(
                &p,
                egui::pos2(area.right() - SOURCE_X, middle - 8.0),
                &hit.source,
                SOURCE_X - 12.0 - crate::scrollbar::THICK,
                chosen,
            );
            // A faint line under each row, as the download list's grid.
            p.line_segment(
                [
                    egui::pos2(row.left() + 1.0, row.bottom() - 0.5),
                    egui::pos2(row.right() - 1.0, row.bottom() - 0.5),
                ],
                Stroke::new(1.0, colors.list_grid),
            );
        }
        // The app's own scroll bar: drag its thumb, click its arrows or its track.
        if self.hits.len() > ROWS {
            let track = egui::Rect::from_min_max(
                egui::pos2(
                    area.right() - 1.0 - crate::scrollbar::THICK,
                    area.top() + 1.0,
                ),
                egui::pos2(area.right() - 1.0, area.bottom() - 1.0),
            );
            let mut pos = self.first as f32;
            if crate::scrollbar::bar(
                ui,
                egui::Id::unique("search-hits-bar"),
                track,
                true,
                self.hits.len() as f32,
                ROWS as f32,
                1.0,
                &mut pos,
            ) {
                self.first = (pos.round().max(0.0) as usize).min(self.hits.len() - ROWS);
                ui.ctx().request_repaint();
            }
        }
    }
}

/// A source's name as a small rounded chip (as the download list's Web and Torrent chips), at
/// most `width` px wide; `chosen`: on a selected row.
fn chip(p: &egui::Painter, at: egui::Pos2, text: &str, width: f32, chosen: bool) {
    let colors = *crate::theme::colors();
    let font = FontId::proportional(11.0);
    let shown = fit(p, text, width - 14.0);
    let g = p.layout_no_wrap(shown, font, colors.chip_text);
    let rect = egui::Rect::from_min_size(at, egui::vec2(g.size().x + 14.0, 16.0));
    let fill = if chosen {
        colors.selection_muted
    } else {
        colors.chip_torrent
    };
    p.rect_filled(rect, 8.0, fill);
    p.galley(
        egui::pos2(rect.left() + 7.0, rect.center().y - g.size().y / 2.0),
        g,
        colors.chip_text,
    );
}

/// `text` cut to fit `width` px, with an ellipsis.
fn fit(p: &egui::Painter, text: &str, width: f32) -> String {
    let font = FontId::proportional(12.0);
    let width_of = |s: &str| {
        p.layout_no_wrap(s.to_owned(), font.clone(), egui::Color32::WHITE)
            .rect
            .width()
    };
    if width_of(text) <= width {
        return text.to_owned();
    }
    let mut out = text.to_owned();
    while !out.is_empty() && width_of(&format!("{out}…")) > width {
        out.pop();
    }
    format!("{out}…")
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A heading clicked sorts by its column, numbers largest first and the missing ones last;
    /// again, the other way round.
    #[test]
    fn a_heading_sorts_its_column() {
        let hit = |name: &str, seeds: Option<u32>| Hit {
            name: name.into(),
            seeds,
            ..Hit::default()
        };
        let mut w = SearchWindow::new(Vec::new());
        w.hits = vec![hit("b", Some(3)), hit("a", None), hit("c", Some(9))];
        let names = |w: &SearchWindow| w.hits.iter().map(|h| h.name.clone()).collect::<Vec<_>>();
        w.sort_by(Col::Seeds);
        assert_eq!(names(&w), ["c", "b", "a"]);
        w.sort_by(Col::Seeds);
        assert_eq!(names(&w), ["b", "c", "a"]);
        w.sort_by(Col::Name);
        assert_eq!(names(&w), ["a", "b", "c"]);
        w.found("x", Ok(vec![hit("0", None)]));
        assert_eq!(names(&w)[0], "0", "new results take the order too");
    }
}
