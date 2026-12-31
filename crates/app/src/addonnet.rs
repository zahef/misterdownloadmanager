//! What addons' servers answer ([`crate::addons`]), fetched through MDM's own network settings:
//! each request given up after [`WAIT`], so a slow or dead addon holds nobody up, and the answers
//! that keep (manifests, catalogues, what is in an entry) kept in memory and on the disk. An
//! addon that is down is answered for by its last kept answer.
//!
//! An addon's address may hold its user's own settings or key: the log names its host only.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

/// How long one addon is waited for.
pub const WAIT: Duration = Duration::from_secs(8);
/// How long a kept answer is given without asking again.
pub const MANIFEST: Duration = Duration::from_secs(24 * 3600);
pub const CATALOG: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(24 * 3600);
pub const META: Duration = Duration::from_secs(6 * 3600);
/// How old a kept answer may be when the addon doesn't answer; older ones are removed.
const OLDEST: Duration = Duration::from_secs(30 * 24 * 3600);
/// Answers kept in memory.
const IN_MEMORY: usize = 64;

/// Answers by their address, each with when it came.
type Memory = HashMap<String, (SystemTime, Arc<Vec<u8>>)>;

/// Kept answers: in memory, and as files in `dir`.
struct Kept {
    memory: Mutex<Memory>,
    dir: Option<PathBuf>,
}

impl Kept {
    fn new(dir: Option<PathBuf>) -> Kept {
        if let Some(dir) = &dir {
            sweep(dir);
        }
        Kept {
            memory: Mutex::default(),
            dir,
        }
    }

    fn file(&self, url: &str) -> Option<PathBuf> {
        use md5::Digest;
        let name = md5::Md5::digest(url.as_bytes());
        let name: String = name.iter().map(|b| format!("{b:02x}")).collect();
        Some(self.dir.as_ref()?.join(format!("{name}.json")))
    }

    /// The answer kept for `url`, when it is no older than `most`.
    fn get(&self, url: &str, most: Duration) -> Option<Vec<u8>> {
        let young = |at: SystemTime| at.elapsed().unwrap_or_default() <= most;
        if let Some((at, body)) = self.memory.lock().unwrap().get(url) {
            return young(*at).then(|| body.to_vec());
        }
        let file = self.file(url)?;
        let at = std::fs::metadata(&file).ok()?.modified().ok()?;
        if !young(at) {
            return None;
        }
        let body = std::fs::read(&file).ok()?;
        // One cut short by a full disk or a crash isn't an answer.
        if !is_whole(url, &body) {
            let _ = std::fs::remove_file(&file);
            return None;
        }
        self.remember(url, at, &body);
        Some(body)
    }

    /// The list kept for `url`, no older than a day, and whether it needn't be asked for again.
    fn at_once(&self, url: &str) -> Option<(Vec<u8>, bool)> {
        let young = self.get(url, CATALOG);
        let is = young.is_some();
        young.or_else(|| self.get(url, DAY)).map(|b| (b, is))
    }

    fn put(&self, url: &str, body: &[u8]) {
        self.remember(url, SystemTime::now(), body);
        let Some(file) = self.file(url) else { return };
        let saved = file
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&file, body));
        if let Err(e) = saved {
            tracing::warn!("addons: an answer can't be kept on the disk: {e}");
        }
    }

    fn remember(&self, url: &str, at: SystemTime, body: &[u8]) {
        let mut all = self.memory.lock().unwrap();
        if all.len() >= IN_MEMORY {
            all.clear();
        }
        all.insert(url.to_owned(), (at, Arc::new(body.to_vec())));
    }
}

/// Removes the answers too old to be given.
fn sweep(dir: &Path) {
    for f in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let old = f
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|at| at.elapsed().unwrap_or_default() > OLDEST);
        if old && f.path().extension().is_some_and(|e| e == "json") {
            let _ = std::fs::remove_file(f.path());
        }
    }
}

fn is_json(body: &[u8]) -> bool {
    serde_json::from_slice::<serde::de::IgnoredAny>(body).is_ok()
}

/// Whether `body` is all of an answer of `url`: JSON, or a page to its end from the one site
/// whose pages are read.
fn is_whole(url: &str, body: &[u8]) -> bool {
    let page =
        || url.starts_with(crate::addons::MAL) && body.trim_ascii_end().ends_with(b"</html>");
    is_json(body) || page()
}

fn kept() -> &'static Kept {
    static KEPT: std::sync::OnceLock<Kept> = std::sync::OnceLock::new();
    KEPT.get_or_init(|| Kept::new(mdm_ipc::data_dir().map(|d| d.join("addon-cache"))))
}

pub fn host(url: &str) -> String {
    let host = url::Url::parse(url).ok();
    host.and_then(|u| u.host_str().map(str::to_owned))
        .unwrap_or_default()
}

/// What `url` answers. An answer that keeps (`keep`) is JSON, given from the kept
/// one while that is younger, and from an older one when the addon fails.
pub async fn get(url: &str, keep: Option<Duration>) -> Result<Vec<u8>, String> {
    // A list of a day is shown at once, and is the new one the next time.
    if keep == Some(CATALOG)
        && let Some((old, young)) = kept().at_once(url)
    {
        if !young {
            let url = url.to_owned();
            tokio::spawn(async move { get_with(&url, Some((CATALOG, kept())), WAIT).await });
        }
        return Ok(old);
    }
    get_with(url, keep.map(|k| (k, kept())), WAIT).await
}

/// Leaves in `c` a stream whose server gives it: the one chosen, or the first of the others that
/// does. Why the chosen one isn't given, when none is. A server slow to say is taken at its word:
/// the player waits for it.
pub async fn playable(c: &mut crate::addonsdlg::Chosen) -> Result<(), String> {
    let mut why = None;
    for s in std::iter::once(c.stream.clone()).chain(std::mem::take(&mut c.others)) {
        match given(&s).await {
            Ok(()) => {
                c.stream = s;
                return Ok(());
            }
            Err(e) => {
                tracing::warn!("addons: a stream can't be played: {e}");
                why.get_or_insert(e);
            }
        }
    }
    Err(why.unwrap_or_default())
}

/// Whether the stream's server gives it to a player: only the head of its answer is read.
async fn given(s: &crate::addonstreams::Stream) -> Result<(), String> {
    let crate::addonstreams::Source::Web(url, _) = &s.source else {
        return Ok(());
    };
    let mut ask = crate::pictures::client(url)?.get(url);
    for (name, value) in &s.headers {
        ask = ask.header(name, value);
    }
    let said = |what: String| format!("{} {what}", host(url));
    match tokio::time::timeout(WAIT, ask.send()).await {
        Ok(Ok(got)) if got.status().is_success() => Ok(()),
        // i18n: Addons: after a server's name: what it answered, such as "404 Not Found"
        Ok(Ok(got)) => Err(said(crate::i18n::fmt(
            crate::i18n::t("answered {status}"),
            &[("status", &got.status().to_string())],
        ))),
        // i18n: Addons: after a server's name
        Ok(Err(e)) if e.is_connect() => Err(said(crate::i18n::t("can't be reached").to_owned())),
        _ => Ok(()),
    }
}

/// A subtitle's file: its own, or that of the next of its language when its own can't be had.
pub async fn subtitle(sub: &crate::addons::Subtitle) -> Result<Vec<u8>, String> {
    let mut why = None;
    for url in std::iter::once(&sub.url).chain(&sub.others) {
        let got = get(url, None).await;
        match got.and_then(|b| crate::addons::read_subtitle(sub, &b).map(|_| b)) {
            Ok(body) => return Ok(body),
            Err(e) => _ = why.get_or_insert(e),
        }
    }
    Err(why.unwrap_or_default())
}

async fn get_with(
    url: &str,
    keep: Option<(Duration, &Kept)>,
    wait: Duration,
) -> Result<Vec<u8>, String> {
    if let Some(body) = keep.and_then(|(most, k)| k.get(url, most)) {
        return Ok(body);
    }
    let started = std::time::Instant::now();
    let res = ask(url, wait).await.and_then(|body| {
        if keep.is_some() && !is_whole(url, &body) {
            return Err(crate::i18n::t("The addon's answer can't be read.").to_owned());
        }
        Ok(body)
    });
    let ms = started.elapsed().as_millis() as u64;
    match (&res, keep) {
        (Ok(body), _) => {
            tracing::debug!(host = host(url), ms, bytes = body.len(), "addons: answered");
            if let Some((_, k)) = keep {
                k.put(url, body);
            }
        }
        (Err(e), Some((_, k))) => {
            let old = k.get(url, OLDEST);
            let old_used = old.is_some();
            tracing::warn!(host = host(url), ms, old_used, "addons: failed: {e}");
            if let Some(old) = old {
                return Ok(old);
            }
        }
        (Err(e), None) => tracing::warn!(host = host(url), ms, "addons: failed: {e}"),
    }
    res
}

/// [`ask`] of ThePornDB, with the user's key: it goes to no other server.
async fn ask_performers(url: &str, wait: Duration) -> Result<Vec<u8>, String> {
    let key = format!("Bearer {}", crate::addons::load_key());
    let mut key = mdm_engine::header_value(&key).map_err(|e| e.to_string())?;
    key.set_sensitive(true);
    let ask = crate::pictures::client(url)?
        .get(url)
        .header("Authorization", key)
        .header("Accept", "application/json");
    let got = async { ask.send().await?.error_for_status()?.bytes().await };
    match tokio::time::timeout(wait, got).await {
        Ok(got) => got.map(|b| b.to_vec()).map_err(|e| match e.status() {
            Some(status) => crate::i18n::fmt(
                crate::i18n::t("answered {status}"),
                &[("status", &status.to_string())],
            ),
            None => e.without_url().to_string(),
        }),
        Err(_) => Err(crate::i18n::t("no answer in time").to_owned()),
    }
}

async fn ask(url: &str, wait: Duration) -> Result<Vec<u8>, String> {
    if url.starts_with(crate::addons::PERFORMERS) {
        return ask_performers(url, wait).await;
    }
    let parsed = url::Url::parse(url).map_err(|_| "invalid addon URL".to_owned())?;
    let mut opts = crate::settings::own_net();
    // Someone waits: a server that errs is asked once more, not until the time is up.
    opts.max_retries = 1;
    let remote = crate::torrents::Remote {
        url: parsed,
        parts: crate::app::RequestParts {
            headers: Default::default(),
            opts,
        },
    };
    crate::torrents::fetch_within(remote, crate::search::MAX_ANSWER, wait)
        .await
        .map_err(|e| scrub_url(&e, url))?
        .ok_or_else(|| crate::i18n::t("too large an answer to read").to_owned())
}

fn scrub_url(msg: &str, url: &str) -> String {
    let redacted = crate::addons::redact_url(url);
    let mut out = msg.replace(url, &redacted);
    if let Ok(u) = url::Url::parse(url) {
        if let Some(q) = u.query()
            && !q.is_empty()
        {
            out = out.replace(q, "••••");
        }
        let path = u.path().trim_end_matches('/');
        if path.len() > 1 && crate::addons::looks_private(url) {
            out = out.replace(path, "/••••");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::sync::atomic::{AtomicUsize, Ordering};

    /// A list some hours old is given at once and asked for again; one of days isn't given.
    #[test]
    fn an_old_list_is_given_at_once() {
        let k = Kept::new(None);
        let url = "https://a.example/catalog";
        assert_eq!(k.at_once(url), None);
        for (hours, given) in [(0, Some(true)), (5, Some(false)), (50, None)] {
            let at = SystemTime::now() - Duration::from_secs(hours * 3600);
            k.remember(url, at, b"{}");
            assert_eq!(k.at_once(url).map(|x| x.1), given, "{hours}");
        }
    }

    /// Play gives the player a stream its server gives: the next one when the one chosen is
    /// refused, and none when all are.
    #[test]
    fn a_stream_refused_gives_way_to_the_next() {
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server.local_addr().unwrap();
        std::thread::spawn(move || {
            for mut s in server.incoming().flatten() {
                let mut ask = [0; 4096];
                let n = s.read(&mut ask).unwrap_or(0);
                let ask = String::from_utf8_lossy(&ask[..n]).to_lowercase();
                let good = ask.starts_with("get /good") && ask.contains("x-key: a");
                let said = if good { "200 OK" } else { "404 Not Found" };
                let _ = write!(
                    s,
                    "HTTP/1.1 {said}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                );
            }
        });
        let stream = |path: &str| {
            let body = format!(
                r#"{{"streams":[{{"url":"http://{at}/{path}","behaviorHints":{{"proxyHeaders":{{"request":{{"X-Key":"a"}}}}}}}}]}}"#
            );
            let read = crate::addonstreams::read(&body, "http://127.0.0.1:9", "A", "movie", "F");
            read.unwrap().streams.remove(0)
        };
        let rt = tokio::runtime::Runtime::new().unwrap();
        for (others, given) in [(vec!["bad2", "good"], true), (vec!["bad2"], false)] {
            let mut c = crate::addonsdlg::Chosen {
                stream: stream("bad"),
                title: "Film".into(),
                subtitles: Vec::new(),
                play: true,
                others: others.into_iter().map(stream).collect(),
            };
            let got = rt.block_on(playable(&mut c));
            assert_eq!(got.is_ok(), given);
            match got {
                Ok(()) => assert_eq!(c.stream.source, stream("good").source),
                Err(e) => assert_eq!(e, "127.0.0.1 answered 404 Not Found"),
            }
        }
    }

    #[test]
    fn an_answer_is_kept_in_memory_and_on_the_disk() {
        let dir = tempfile::tempdir().unwrap();
        let k = Kept::new(Some(dir.path().join("c")));
        let hour = Duration::from_secs(3600);
        assert_eq!(k.get("https://a.example/1", hour), None);
        k.put("https://a.example/1", b"{}");
        assert_eq!(k.get("https://a.example/1", hour).unwrap(), b"{}");
        // The next start reads it from the disk; another address isn't it.
        let k = Kept::new(k.dir);
        assert_eq!(k.get("https://a.example/1", hour).unwrap(), b"{}");
        assert_eq!(k.get("https://a.example/2", hour), None);
        // One cut short is no answer, and goes.
        let k = Kept::new(k.dir);
        let file = k.file("https://a.example/1").unwrap();
        std::fs::write(&file, b"{\"metas\":[").unwrap();
        assert_eq!(k.get("https://a.example/1", hour), None);
        assert!(!file.exists());
        // Too old for its use, then too old to be there at all.
        k.put("https://a.example/3", b"[]");
        let file = k.file("https://a.example/3").unwrap();
        let age = |by: Duration| {
            let f = std::fs::File::options().write(true).open(&file).unwrap();
            f.set_modified(SystemTime::now() - by).unwrap();
        };
        age(2 * hour);
        let k = Kept::new(k.dir);
        assert_eq!(k.get("https://a.example/3", hour), None);
        assert_eq!(k.get("https://a.example/3", OLDEST).unwrap(), b"[]");
        age(2 * OLDEST);
        Kept::new(k.dir);
        assert!(!file.exists());
    }

    /// A page is an answer only of the site whose pages are read, and only to its end.
    #[test]
    fn only_whole_pages_of_myanimelist_are_answers() {
        let mal = format!("{}/anime/1", crate::addons::MAL);
        assert!(is_whole(&mal, b"<html>a</html>\n"));
        assert!(!is_whole(&mal, b"<html>a"));
        assert!(!is_whole("https://a.example/1", b"<html>a</html>"));
        assert!(is_whole("https://a.example/1", b"{}"));
    }

    /// A server that answers the first `good` requests, then fails; `/slow` never answers.
    fn server(good: usize) -> (String, Arc<AtomicUsize>) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}", l.local_addr().unwrap());
        let asked = Arc::new(AtomicUsize::new(0));
        let n = asked.clone();
        std::thread::spawn(move || {
            for s in l.incoming().flatten() {
                let n = n.clone();
                std::thread::spawn(move || {
                    let mut s = s;
                    let mut head = [0u8; 4096];
                    let got = s.read(&mut head).unwrap_or(0);
                    let head = String::from_utf8_lossy(&head[..got]).into_owned();
                    if head.starts_with("GET /slow") {
                        std::thread::sleep(Duration::from_secs(20));
                        return;
                    }
                    let up = n.fetch_add(1, Ordering::SeqCst) < good;
                    let (status, body) = if up {
                        ("200 OK", r#"{"a":1}"#)
                    } else {
                        ("404 Not Found", "gone")
                    };
                    let _ = write!(
                        s,
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                        body.len()
                    );
                });
            }
        });
        (at, asked)
    }

    #[test]
    fn a_dead_addon_is_answered_for_and_a_slow_one_given_up() {
        let rt = tokio::runtime::Runtime::new().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let k = Kept::new(Some(dir.path().to_owned()));
        let (at, asked) = server(1);
        let url = format!("{at}/catalog.json");
        let ten = Duration::from_secs(10);
        let hour = Duration::from_secs(3600);
        rt.block_on(async {
            let one = get_with(&url, Some((hour, &k)), ten).await;
            assert_eq!(one.unwrap(), br#"{"a":1}"#);
            let after = asked.load(Ordering::SeqCst);
            assert!(get_with(&url, Some((hour, &k)), ten).await.is_ok());
            assert_eq!(asked.load(Ordering::SeqCst), after, "the kept one");
            // No longer young, and the server fails now: the old answer all the same.
            let none = Duration::ZERO;
            assert!(get_with(&url, Some((none, &k)), ten).await.is_ok());
            assert!(asked.load(Ordering::SeqCst) > after);
            assert!(get_with(&url, None, ten).await.is_err());

            // Two slow ones side by side are given up in the time of one.
            let slow = format!("{at}/slow");
            let started = std::time::Instant::now();
            let second = Duration::from_secs(1);
            let (a, b) = tokio::join!(get_with(&slow, None, second), get_with(&slow, None, second));
            assert!(a.is_err() && b.is_err());
            assert!(started.elapsed() < Duration::from_secs(6));
        });
    }
}
