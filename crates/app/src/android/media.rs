//! Android's media library (what the gallery and the photo picker show) told of MDM's files at
//! once: it finds a new one by itself only at its next scan, seconds to minutes later (#2736).
//!
//! The downloads' files are compared at each tick ([`Files`]), so one that finished, was renamed
//! or was moved is seen however that came about; a deletion and an extraction tell it themselves
//! ([`changed`]).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// How often the list is compared while nothing started or ended: it may hold thousands.
const EVERY: Duration = Duration::from_secs(1);

/// The finished downloads' files as last seen, by download.
#[derive(Default)]
pub struct Files {
    seen: Option<HashMap<u64, PathBuf>>,
    at: Option<Instant>,
}

impl Files {
    /// Whether to compare now: a download started or ended (`moved`), or it is a while ago.
    pub fn due(&mut self, moved: bool, now: Instant) -> bool {
        let due = moved
            || self
                .at
                .is_none_or(|at| now.saturating_duration_since(at) >= EVERY);
        if due {
            self.at = Some(now);
        }
        due
    }

    /// What the library is to look at: each newly finished file, and one that has another place
    /// now under both (the old one goes from the gallery). Nothing at the first look: those were
    /// finished before this start. A download taken off the list keeps its file.
    pub fn news<'a>(&mut self, finished: impl Iterator<Item = (u64, &'a Path)>) -> Vec<PathBuf> {
        let Some(seen) = &mut self.seen else {
            self.seen = Some(finished.map(|(id, p)| (id, p.to_owned())).collect());
            return Vec::new();
        };
        let mut news = Vec::new();
        let mut now = HashMap::with_capacity(seen.len());
        for (id, path) in finished {
            // What is no longer finished (it downloads again) or left the list stays behind.
            match seen.remove(&id) {
                Some(was) if was == path => {
                    now.insert(id, was);
                    continue;
                }
                Some(was) => news.push(was),
                None => {}
            }
            news.push(path.to_owned());
            now.insert(id, path.to_owned());
        }
        *seen = now;
        news
    }
}

/// Files, or folders with all they hold, that came, changed or went: Android looks at each now, on
/// a thread of its own. Off the phone's shared storage and its drives there is nothing to tell.
pub fn changed(paths: &[PathBuf]) {
    let Some(list) = lines(paths) else { return };
    let Some(host) = super::host() else { return };
    if let Err(e) = host.query("mediaChanged", Some(&list)) {
        tracing::warn!("Android's media library wasn't told of a file: {e}");
    }
}

/// `paths` as `Platform.kt` takes them, one a line: those the library can know.
fn lines(paths: &[PathBuf]) -> Option<String> {
    let shared: Vec<&str> = paths
        .iter()
        .filter_map(|p| p.to_str())
        .filter(|p| (p.starts_with("/storage/") || p.starts_with("/sdcard/")) && !p.contains('\n'))
        .collect();
    (!shared.is_empty()).then(|| shared.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn news(files: &mut Files, list: &[(u64, &str)]) -> Vec<String> {
        files
            .news(list.iter().map(|(id, p)| (*id, Path::new(*p))))
            .iter()
            .map(|p| p.to_str().unwrap().to_owned())
            .collect()
    }

    /// #2736: a file is told once when it is finished, again under both places when it was renamed
    /// or moved, and those finished before this start aren't.
    #[test]
    fn a_finished_file_is_told_once_and_again_when_it_moves() {
        let mut f = Files::default();
        assert!(news(&mut f, &[(1, "/storage/a.mp4")]).is_empty(), "before");
        let two = [(1, "/storage/a.mp4"), (2, "/storage/b.mp4")];
        assert_eq!(news(&mut f, &two), ["/storage/b.mp4"]);
        assert!(news(&mut f, &two).is_empty(), "once");
        let renamed = [(1, "/storage/a.mp4"), (2, "/storage/c.mp4")];
        assert_eq!(news(&mut f, &renamed), ["/storage/b.mp4", "/storage/c.mp4"]);
        assert!(news(&mut f, &renamed).is_empty());
    }

    /// Downloaded again, a file is told again; one taken off the list while another finishes hides
    /// nothing.
    #[test]
    fn a_file_downloaded_again_is_told_again() {
        let mut f = Files::default();
        let both = [(1, "/storage/a.mp4"), (2, "/storage/b.mp4")];
        news(&mut f, &both);
        assert!(news(&mut f, &both[..1]).is_empty(), "2 downloads again");
        assert_eq!(news(&mut f, &both), ["/storage/b.mp4"]);
        let other = [(2, "/storage/b.mp4"), (3, "/storage/c.mp4")];
        assert_eq!(news(&mut f, &other), ["/storage/c.mp4"], "1 left, 3 came");
        assert!(news(&mut f, &other).is_empty());
        assert_eq!(
            news(&mut f, &[other[0], other[1], both[0]]),
            ["/storage/a.mp4"]
        );
    }

    #[test]
    fn the_list_is_compared_when_a_download_ends_and_once_a_second() {
        let mut f = Files::default();
        let t = Instant::now();
        assert!(f.due(false, t));
        assert!(!f.due(false, t + EVERY / 2));
        assert!(f.due(true, t + EVERY / 2));
        assert!(!f.due(false, t + EVERY));
        assert!(f.due(false, t + EVERY / 2 + EVERY));
    }

    /// Only the phone's shared storage and its drives: the app's own folder is in no gallery.
    #[test]
    fn only_shared_storage_is_told() {
        let p = |s: &str| PathBuf::from(s);
        assert_eq!(
            lines(&[
                p("/storage/emulated/0/Download/a.mp4"),
                p("/data/user/0/app/files/b"),
                p("/storage/1234-5678/c.mp4"),
            ])
            .as_deref(),
            Some("/storage/emulated/0/Download/a.mp4\n/storage/1234-5678/c.mp4")
        );
        assert_eq!(lines(&[p("/data/user/0/app/files/b")]), None);
    }
}
