//! The one column header of every table with columns (#3000): its shade, its titles (cut with
//! "..." and whole on hover) and the lines between its columns, each line dragged to resize the
//! column on its left, double-clicked to fit that column to what it holds, as the download
//! list's. The widths the user gives a table are kept under its name and come back after a
//! restart (`Settings::column_widths`). Laid out in English, as the windows are: in a
//! right-to-left interface the columns, their lines and the drag mirror (`winui::rect`,
//! `winui::mcol`). The download list keeps its own header (list.rs: its columns are also
//! moved, hidden and sorted); every other table goes through here, which a test holds.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use egui::{Color32, Painter, Rect, Sense, Ui, pos2};

use crate::winui;

/// The narrowest a column is dragged to, and the widest.
const NARROWEST: f32 = 24.0;
const WIDEST: f32 = 2000.0;

/// How near a column's line the pointer takes it (English px either side).
const GRAB: f32 = 4.0;

/// One column of a table's header.
#[derive(Clone, Copy, Debug)]
pub struct Col<'a> {
    /// Its title, as shown (translated by the caller).
    pub title: &'a str,
    /// Its width before the user gives it one.
    pub width: f32,
    /// Where its title starts, from its left edge.
    pub inset: f32,
}

impl<'a> Col<'a> {
    pub fn new(title: &'a str, width: f32) -> Self {
        Col {
            title,
            width,
            inset: 6.0,
        }
    }

    pub fn inset(mut self, inset: f32) -> Self {
        self.inset = inset;
        self
    }
}

/// The widths users gave the tables, by table: loaded from the settings at start
/// ([`load`]), handed back to be saved when one changes ([`take_changed`]).
static WIDTHS: Mutex<BTreeMap<String, Vec<u32>>> = Mutex::new(BTreeMap::new());
static CHANGED: AtomicBool = AtomicBool::new(false);

/// The widths kept in the settings, from now on the tables'.
pub fn load(saved: &BTreeMap<String, Vec<u32>>) {
    *WIDTHS.lock().unwrap() = saved.clone();
}

/// Every table's widths, once one changed since the last call: for the settings to keep.
pub fn take_changed() -> Option<BTreeMap<String, Vec<u32>>> {
    CHANGED
        .swap(false, Ordering::Relaxed)
        .then(|| WIDTHS.lock().unwrap().clone())
}

/// Table `id`'s widths as the user left them, when there are `n` (a table whose columns changed
/// since starts from its own again).
fn kept(id: &str, n: usize) -> Option<Vec<f32>> {
    WIDTHS
        .lock()
        .unwrap()
        .get(id)
        .filter(|w| w.len() == n)
        .map(|w| w.iter().map(|&x| x as f32).collect())
}

fn keep(id: &str, widths: &[f32]) {
    let w: Vec<u32> = widths.iter().map(|x| x.round().max(0.0) as u32).collect();
    let mut all = WIDTHS.lock().unwrap();
    if all.get(id) != Some(&w) {
        all.insert(id.to_owned(), w);
        CHANGED.store(true, Ordering::Relaxed);
    }
}

/// Each column's left and right edge, one after another from `left`.
pub fn edges(left: f32, widths: &[f32]) -> Vec<(f32, f32)> {
    let mut x = left;
    widths
        .iter()
        .map(|w| {
            let from = x;
            x += w;
            (from, x)
        })
        .collect()
}

/// The column whose right edge is within [`GRAB`] of English `x`, the last of them when lines
/// meet (a column dragged to its narrowest).
fn line_at(edges: &[(f32, f32)], x: f32) -> Option<usize> {
    edges
        .iter()
        .rposition(|(_, right)| (x - right).abs() <= GRAB)
}

/// A width dragged by `dx` from `w0`, within [`NARROWEST`] and [`WIDEST`], in whole pixels.
fn dragged(w0: f32, dx: f32) -> f32 {
    (w0 + dx).round().clamp(NARROWEST, WIDEST)
}

/// The width that shows `widest` (the widest of a column's title and cells, its padding
/// included) whole.
fn fitted(widest: f32) -> f32 {
    widest.ceil().clamp(NARROWEST, WIDEST)
}

/// Table `id`'s header in `strip` (English rect: the columns from its left, its height the
/// header's), drawn on `p` with titles on `baseline` in `ink` and lines in `line`, and resizable: each
/// column's left and right edge (English). `fit(c)`: the width that shows column `c` whole (its
/// title and every cell, padding included), for a double click on its line; None leaves it.
#[allow(clippy::too_many_arguments)]
pub fn header(
    ui: &mut Ui,
    p: &Painter,
    strip: Rect,
    baseline: f32,
    id: &str,
    cols: &[Col],
    ink: Color32,
    line: Color32,
    fit: impl Fn(usize) -> Option<f32>,
) -> Vec<(f32, f32)> {
    let mut widths = kept(id, cols.len()).unwrap_or_else(|| cols.iter().map(|c| c.width).collect());
    let resp = ui.interact(
        winui::rect(strip),
        egui::Id::unique(("table-head", id)),
        Sense::click_and_drag(),
    );
    let english = |sx: f32| winui::mcol(sx);
    let at = edges(strip.left(), &widths);
    let near = |sx: f32| line_at(&at, english(sx));
    if resp.hover_pos().is_some_and(|pp| near(pp.x).is_some()) || resp.dragged() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let drag_key = egui::Id::unique(("table-head-drag", id));
    if resp.drag_started()
        && let Some(pp) = ui.input(|i| i.pointer.press_origin())
        && let Some(c) = near(pp.x)
    {
        ui.data_mut(|d| d.insert_temp(drag_key, (c, widths[c], english(pp.x))));
    }
    if resp.dragged()
        && let Some((c, w0, x0)) = ui.data(|d| d.get_temp::<(usize, f32, f32)>(drag_key))
        && let Some(pp) = resp.interact_pointer_pos()
        && c < widths.len()
    {
        widths[c] = dragged(w0, english(pp.x) - x0);
        keep(id, &widths);
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.remove::<(usize, f32, f32)>(drag_key));
    }
    if resp.double_clicked()
        && let Some(pp) = resp.interact_pointer_pos()
        && let Some(c) = near(pp.x)
        && let Some(w) = fit(c)
    {
        widths[c] = fitted(w);
        keep(id, &widths);
    }
    let at = edges(strip.left(), &widths);
    winui::fill_l(
        p,
        strip.left(),
        strip.top(),
        strip.right(),
        strip.bottom(),
        winui::LIST_HEADER(),
    );
    winui::header_shade(p, strip.left(), strip.right(), strip.bottom(), false);
    // Columns past the table's right edge are cut there.
    let hp = p.with_clip_rect(winui::rect(strip).intersect(p.clip_rect()));
    for (c, (col, &(x0, x1))) in cols.iter().zip(&at).enumerate() {
        // Each title cut to its own column, as the cells ("File NaSize" on narrow columns).
        let own = hp.with_clip_rect(
            winui::rect(Rect::from_min_max(
                pos2(x0, strip.top()),
                pos2(x1 - 1.0, strip.bottom()),
            ))
            .intersect(hp.clip_rect()),
        );
        winui::fit(
            ui,
            &own,
            x0 + col.inset,
            baseline,
            col.title,
            ink,
            x1 - 3.0,
            ("table-title", id, c),
        );
        winui::header_divider(&hp, x1, strip.top(), strip.bottom(), line);
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The columns one after another; a line is taken within its grab, the last of lines that
    /// meet; a drag keeps the width within its bounds, a fit too.
    #[test]
    fn columns_are_laid_out_and_resized() {
        let at = edges(10.0, &[100.0, 50.0, 30.0]);
        assert_eq!(at, [(10.0, 110.0), (110.0, 160.0), (160.0, 190.0)]);
        assert_eq!(line_at(&at, 112.0), Some(0));
        assert_eq!(line_at(&at, 157.0), Some(1));
        assert_eq!(line_at(&at, 135.0), None);
        let met = edges(0.0, &[24.0, 0.0, 30.0]);
        assert_eq!(line_at(&met, 24.0), Some(1), "the last of lines that meet");
        assert_eq!(dragged(100.0, 40.4), 140.0);
        assert_eq!(dragged(100.0, -500.0), NARROWEST);
        assert_eq!(dragged(100.0, 1e6), WIDEST);
        assert_eq!(fitted(73.2), 74.0);
        assert_eq!(fitted(3.0), NARROWEST);
    }

    /// A width the user gave comes back for the same table with as many columns, and is handed
    /// over to be saved once; another number of columns starts from the table's own.
    #[test]
    fn widths_are_kept_by_table() {
        let id = "table-test-kept";
        assert_eq!(kept(id, 2), None);
        keep(id, &[120.4, 60.0]);
        assert_eq!(kept(id, 2), Some(vec![120.0, 60.0]));
        assert_eq!(kept(id, 3), None, "its columns changed");
        let saved = take_changed().expect("a change to save");
        assert_eq!(saved.get(id), Some(&vec![120, 60]));
        keep(id, &[120.0, 60.0]);
        assert!(kept(id, 2).is_some());
    }

    /// #3000: every table with columns draws its header here (the download list keeps its own,
    /// whose columns also move, hide and sort): a window that draws a header of its own fails.
    #[test]
    fn every_table_draws_its_header_here() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut own = Vec::new();
        let mut dirs = vec![src.clone()];
        while let Some(dir) = dirs.pop() {
            for entry in std::fs::read_dir(&dir).unwrap().flatten() {
                let path = entry.path();
                if path.is_dir() {
                    dirs.push(path);
                    continue;
                }
                let name = path
                    .strip_prefix(&src)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/");
                if !name.ends_with(".rs")
                    || ["winui.rs", "table.rs", "list.rs"].contains(&name.as_str())
                {
                    continue;
                }
                let text = std::fs::read_to_string(&path).unwrap();
                if text.contains("header_divider(") || text.contains("header_shade(") {
                    own.push(name);
                }
            }
        }
        assert!(
            own.is_empty(),
            "these draw a column header of their own; use crate::table::header: {own:?}"
        );
    }
}
