//! Addons (beyond IDM; this build only): web services that speak the Stremio addon protocol, which
//! the user adds by their link or from a file. An addon is an address: `<address>/manifest.json`
//! says what it has, and its answers are JSON.
//!
//! MDM uses three of the protocol's parts: catalogues (channels, titles), what is in one of their
//! entries (a channel's videos, a title's trailers), and subtitles. The `stream` part, where an
//! addon supplies torrents or film streams, is asked only of the addons in [`FREE`], whose films
//! are free to share: another with nothing else is refused, and one with more is taken without
//! it. Any other video is played or downloaded only when it is a YouTube one, through its own
//! page there.
//!
//! This file holds no window and asks nothing: addresses, answers read, files saved.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The catalogue a film's or an episode's number is looked up in (subtitles are asked by it).
pub const TITLES: &str = "https://v3-cinemeta.strem.io";
/// Addons whose torrents are used: each looked at, its list one of public domain films.
const FREE: [&str; 1] = ["https://caching.stremio.net"];
/// How many links one file may add.
const MAX_LINKS: usize = 50;
/// How large a list of addons is read.
pub const MAX_FILE: u64 = 2 * 1024 * 1024;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Addon {
    /// Its address, without `/manifest.json`.
    pub url: String,
    pub name: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub catalogs: Vec<Catalog>,
    #[serde(default)]
    pub subtitles: bool,
    /// It also supplies streams, which MDM leaves out.
    #[serde(default)]
    pub left_out: bool,
    #[serde(default)]
    pub off: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalog {
    pub kind: String,
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub search: bool,
    /// It answers a search only.
    #[serde(default)]
    pub search_only: bool,
    #[serde(default)]
    pub genres: Vec<String>,
    #[serde(default)]
    pub pages: bool,
}

/// A catalogue's entry: a channel, a film, a series.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub year: String,
    pub about: String,
    pub picture: Option<String>,
}

/// A video of an entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Video {
    pub title: String,
    pub date: String,
    /// Its page on YouTube, or a free film's magnet link; without one it is only listed.
    pub page: Option<String>,
    pub picture: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Subtitle {
    pub url: String,
    pub lang: String,
    pub name: String,
}

/// What a link the user gave leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// The addon itself: its address.
    Addon(String),
    /// Its page on a list of addons, whose text names it ([`link_on_page`]).
    Page(String),
}

fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], |a| a)
}

fn web(s: String) -> Option<String> {
    let u = url::Url::parse(&s).ok()?;
    matches!(u.scheme(), "http" | "https").then_some(s)
}

fn json(body: &str) -> Result<Value, String> {
    // i18n: Addons: an addon's server answered with something that isn't an addon's answer
    serde_json::from_str(body)
        .map_err(|_| crate::i18n::t("The addon's answer can't be read.").to_owned())
}

/// The link a user gives: the addon's address (with or without `/manifest.json` or `/configure`),
/// a `stremio://` one, or its page on stremio-addons.net. Secure addresses only, but for this
/// computer's own.
pub fn link(given: &str) -> Result<Link, String> {
    let given = given.trim();
    let given = match given.get(..10) {
        Some(s) if s.eq_ignore_ascii_case("stremio://") => format!("https://{}", &given[10..]),
        _ if !given.contains("://") => format!("https://{given}"),
        _ => given.to_owned(),
    };
    // i18n: Addons: the link typed isn't a web address
    let bad = || crate::i18n::t("That isn't an addon's link.").to_owned();
    let mut u = url::Url::parse(&given).map_err(|_| bad())?;
    let host = u.host_str().ok_or_else(bad)?.to_owned();
    let here = matches!(host.as_str(), "127.0.0.1" | "localhost" | "[::1]");
    if u.scheme() != "https" && !(here && u.scheme() == "http") {
        // i18n: Addons: the link typed isn't an https one
        return Err(crate::i18n::t("An addon's link must start with https://.").to_owned());
    }
    if matches!(
        host.as_str(),
        "stremio-addons.net" | "www.stremio-addons.net"
    ) {
        return Ok(Link::Page(u.into()));
    }
    u.set_query(None);
    u.set_fragment(None);
    let mut base = u.as_str().trim_end_matches('/');
    for end in ["/manifest.json", "/configure"] {
        base = base.strip_suffix(end).unwrap_or(base);
    }
    Ok(Link::Addon(base.trim_end_matches('/').to_owned()))
}

/// The addon named on its page of a list of addons: the first `…/manifest.json` address there.
pub fn link_on_page(page: &str) -> Option<String> {
    // A page's own scripts name "/manifest.json" too, with no address before it.
    page.match_indices("/manifest.json").find_map(|(end, _)| {
        let base = &page[page[..end].rfind("https://")?..end];
        let plain = !base.contains(|c: char| c.is_whitespace() || "\"'<>\\".contains(c));
        match link(base) {
            Ok(Link::Addon(a)) if plain => Some(a),
            _ => None,
        }
    })
}

/// The addons a file names: a list exported from a player (`transportUrl` of each), a list of
/// links, or a text with a link on each line.
pub fn links_in_file(content: &str) -> Result<Vec<String>, String> {
    let content = content.trim_start_matches('\u{feff}').trim();
    let mut found: Vec<String> = Vec::new();
    if let Ok(v) = serde_json::from_str::<Value>(content) {
        if v.get("resources").is_some() {
            // i18n: Addons: the file chosen is one addon's own description (manifest.json), which doesn't say where the addon is
            return Err(crate::i18n::t(
                "This file describes an addon but doesn't say its address. Paste the addon's link instead.",
            )
            .to_owned());
        }
        let all = match &v {
            Value::Array(a) => a.as_slice(),
            _ => list(&v, "addons"),
        };
        found.extend(all.iter().map(|a| match a {
            Value::String(s) => s.clone(),
            _ => text(a, "transportUrl"),
        }));
    } else {
        found.extend(content.lines().map(|l| l.trim().to_owned()));
    }
    let mut out: Vec<String> = Vec::new();
    for one in found.iter().filter(|s| s.contains("://")) {
        if link(one).is_ok() && !out.contains(one) && out.len() < MAX_LINKS {
            out.push(one.clone());
        }
    }
    if out.is_empty() {
        // i18n: Addons: the file chosen holds no addon's link
        return Err(crate::i18n::t("No addon links were found in that file.").to_owned());
    }
    Ok(out)
}

/// Whether this addon's films are free to share, so its torrents are used.
pub fn free(base: &str) -> bool {
    FREE.contains(&base)
}

/// An addon from its manifest, or why MDM can't use it.
pub fn read(base: &str, body: &str) -> Result<Addon, String> {
    let v = json(body)?;
    let has = |what: &str| {
        list(&v, "resources")
            .iter()
            .any(|r| r.as_str() == Some(what) || text(r, "name") == what)
    };
    let catalogs: Vec<Catalog> = list(&v, "catalogs").iter().filter_map(catalog).collect();
    let addon = Addon {
        url: base.to_owned(),
        name: text(&v, "name"),
        about: text(&v, "description"),
        catalogs,
        subtitles: has("subtitles"),
        left_out: has("stream") && !free(base),
        off: false,
    };
    if addon.name.is_empty() {
        // i18n: Addons: the address given answers, but not as an addon
        return Err(crate::i18n::t("There is no addon at that link.").to_owned());
    }
    if addon.catalogs.is_empty() && !addon.subtitles {
        return Err(if addon.left_out {
            // i18n: Addons: an addon refused: all it has are torrents or film streams
            crate::i18n::t(
                "This addon only supplies torrents or film streams, which MDM doesn't use.",
            )
        } else {
            // i18n: Addons: an addon refused: it has no catalogue and no subtitles
            crate::i18n::t("This addon has no channels, catalogues or subtitles for MDM to use.")
        }
        .to_owned());
    }
    Ok(addon)
}

fn catalog(v: &Value) -> Option<Catalog> {
    let (kind, id) = (text(v, "type"), text(v, "id"));
    if kind.is_empty() || id.is_empty() {
        return None;
    }
    let strings = |a: &[Value]| -> Vec<String> {
        a.iter()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let mut c = Catalog {
        kind,
        id,
        name: text(v, "name"),
        genres: strings(list(v, "genres")),
        ..Catalog::default()
    };
    // The older way of saying what it takes.
    for (key, required) in [("extraSupported", false), ("extraRequired", true)] {
        for name in strings(list(v, key)) {
            take_extra(&mut c, &name, required)?;
        }
    }
    for e in list(v, "extra") {
        let required = e.get("isRequired").and_then(Value::as_bool) == Some(true);
        take_extra(&mut c, &text(e, "name"), required)?;
        if text(e, "name") == "genre" && c.genres.is_empty() {
            c.genres = strings(list(e, "options"));
        }
    }
    Some(c)
}

/// None: the catalogue needs something MDM can't give.
fn take_extra(c: &mut Catalog, name: &str, required: bool) -> Option<()> {
    match name {
        "search" => {
            c.search = true;
            c.search_only |= required;
        }
        "skip" => c.pages = true,
        "genre" => {}
        _ if required => return None,
        _ => {}
    }
    Some(())
}

fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

pub fn catalog_url(base: &str, c: &Catalog, search: &str, genre: &str, skip: usize) -> String {
    let mut extra = Vec::new();
    if !search.trim().is_empty() {
        extra.push(format!("search={}", enc(search.trim())));
    } else if !genre.is_empty() {
        extra.push(format!("genre={}", enc(genre)));
    }
    if skip > 0 {
        extra.push(format!("skip={skip}"));
    }
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!("/{}", extra.join("&"))
    };
    format!("{base}/catalog/{}/{}{extra}.json", enc(&c.kind), enc(&c.id))
}

/// Where an entry's videos are asked: a free film's torrents ([`free`]), else what the addon
/// says of it.
pub fn entry_url(base: &str, e: &Entry) -> String {
    let what = if free(base) { "stream" } else { "meta" };
    format!("{base}/{what}/{}/{}.json", enc(&e.kind), enc(&e.id))
}

/// A free film's torrents ([`free`]).
pub fn torrents(body: &str, film: &str) -> Result<Vec<Video>, String> {
    let v = json(body)?;
    Ok(list(&v, "streams")
        .iter()
        .filter_map(|s| {
            let hash = text(s, "infoHash");
            let whole = hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit());
            let size = text(s, "title");
            let size = size.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
            whole.then(|| Video {
                title: format!("{film}  {}", text(s, "name")).trim_end().to_owned(),
                date: size.lines().next().unwrap_or_default().to_owned(),
                page: Some(format!("magnet:?xt=urn:btih:{hash}&dn={}", enc(film))),
                picture: None,
            })
        })
        .collect())
}

/// The subtitles of a film, or of a series' episode. Only its number is asked with: not the
/// file's name.
pub fn subtitles_url(base: &str, title: &Entry, episode: Option<(u32, u32)>) -> String {
    let id = match episode {
        Some((s, e)) => format!("{}:{s}:{e}", title.id),
        None => title.id.clone(),
    };
    format!("{base}/subtitles/{}/{}.json", enc(&title.kind), enc(&id))
}

pub fn entries(body: &str) -> Result<Vec<Entry>, String> {
    let v = json(body)?;
    Ok(list(&v, "metas")
        .iter()
        .map(|m| Entry {
            id: text(m, "id"),
            kind: text(m, "type"),
            name: text(m, "name"),
            year: text(m, "releaseInfo"),
            about: text(m, "description"),
            picture: web(text(m, "poster")),
        })
        .filter(|e| !e.id.is_empty() && !e.kind.is_empty() && !e.name.is_empty())
        .collect())
}

fn youtube(id: &str) -> Option<String> {
    let ok = id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| format!("https://www.youtube.com/watch?v={id}"))
}

/// An entry's videos: a channel's, the newest first; a title's trailers, then its episodes.
pub fn videos(body: &str) -> Result<Vec<Video>, String> {
    let v = json(body)?;
    let Some(m) = v.get("meta") else {
        return Ok(Vec::new());
    };
    let mut out: Vec<Video> = Vec::new();
    for (key, id) in [("trailerStreams", "ytId"), ("trailers", "source")] {
        for t in list(m, key) {
            let Some(page) = youtube(&text(t, id)) else {
                continue;
            };
            if out.iter().all(|o| o.page.as_ref() != Some(&page)) {
                out.push(Video {
                    // i18n: Addons: a film's or series' trailer, in the list of its videos
                    title: format!("{}: {}", crate::i18n::t("Trailer"), text(m, "name")),
                    date: String::new(),
                    page: Some(page),
                    picture: None,
                });
            }
        }
    }
    let mut all: Vec<Video> = list(m, "videos")
        .iter()
        .map(|x| {
            let id = text(x, "id");
            let of_channel = id
                .strip_prefix("yt_id:")
                .and_then(|rest| rest.rsplit(':').next())
                .and_then(youtube);
            let page = of_channel
                .or_else(|| youtube(&text(x, "ytId")))
                .or_else(|| {
                    list(x, "streams")
                        .iter()
                        .find_map(|s| youtube(&text(s, "ytId")))
                });
            let name = Some(text(x, "title")).filter(|t| !t.is_empty());
            let name = name.unwrap_or_else(|| text(x, "name"));
            let (s, e) = (text(x, "season"), text(x, "episode"));
            Video {
                title: if s.is_empty() || e.is_empty() {
                    name
                } else {
                    format!("{s}x{e:0>2}  {name}")
                },
                date: text(x, "released").chars().take(10).collect(),
                page,
                picture: web(text(x, "thumbnailHigh")).or_else(|| web(text(x, "thumbnail"))),
            }
        })
        .filter(|x| !x.title.is_empty())
        .collect();
    if text(m, "type") == "channel" {
        all.sort_by(|a, b| b.date.cmp(&a.date));
    }
    out.extend(all);
    Ok(out)
}

pub fn subtitles(body: &str) -> Result<Vec<Subtitle>, String> {
    let v = json(body)?;
    Ok(list(&v, "subtitles")
        .iter()
        .filter_map(|s| {
            let named = ["subtitleFileName", "movieReleaseName", "title", "id"]
                .iter()
                .map(|k| text(s, k))
                .find(|n| !n.is_empty());
            Some(Subtitle {
                url: web(text(s, "url"))?,
                lang: text(s, "lang"),
                name: named.unwrap_or_default(),
            })
        })
        .collect())
}

/// A subtitle language's name in English; its code when it isn't one of the common ones.
pub fn language(code: &str) -> &str {
    match code.to_ascii_lowercase().as_str() {
        "ara" | "ar" => "Arabic",
        "bul" | "bg" => "Bulgarian",
        "chi" | "zho" | "zh" | "zht" | "zhc" => "Chinese",
        "hrv" | "hr" => "Croatian",
        "cze" | "ces" | "cs" => "Czech",
        "dan" | "da" => "Danish",
        "dut" | "nld" | "nl" => "Dutch",
        "eng" | "en" => "English",
        "fin" | "fi" => "Finnish",
        "fre" | "fra" | "fr" => "French",
        "ger" | "deu" | "de" => "German",
        "gre" | "ell" | "el" => "Greek",
        "heb" | "he" => "Hebrew",
        "hin" | "hi" => "Hindi",
        "hun" | "hu" => "Hungarian",
        "ind" | "id" => "Indonesian",
        "ita" | "it" => "Italian",
        "jpn" | "ja" => "Japanese",
        "kor" | "ko" => "Korean",
        "may" | "msa" | "ms" => "Malay",
        "nor" | "nob" | "no" => "Norwegian",
        "per" | "fas" | "fa" => "Persian",
        "pol" | "pl" => "Polish",
        "por" | "pt" => "Portuguese",
        "pob" | "pb" | "pt-br" => "Portuguese (Brazil)",
        "rum" | "ron" | "ro" => "Romanian",
        "rus" | "ru" => "Russian",
        "srp" | "scc" | "sr" => "Serbian",
        "slo" | "slk" | "sk" => "Slovak",
        "slv" | "sl" => "Slovenian",
        "spa" | "es" => "Spanish",
        "swe" | "sv" => "Swedish",
        "tha" | "th" => "Thai",
        "tur" | "tr" => "Turkish",
        "ukr" | "uk" => "Ukrainian",
        "urd" | "ur" => "Urdu",
        "vie" | "vi" => "Vietnamese",
        _ => code,
    }
}

/// What a video's file name says it is: its title, and the season and episode of a series'.
pub fn guess(file: &str) -> (String, Option<(u32, u32)>) {
    let stem = Path::new(file)
        .file_stem()
        .map_or(file.to_owned(), |s| s.to_string_lossy().into_owned());
    let mut title: Vec<&str> = Vec::new();
    let mut episode = None;
    let words = stem.split(|c: char| c.is_whitespace() || "._[](){}".contains(c));
    for w in words.filter(|w| !w.is_empty()) {
        if let Some(e) = episode_of(w) {
            episode = Some(e);
            break;
        }
        let low = w.to_ascii_lowercase();
        let year = w.len() == 4
            && (w.starts_with("19") || w.starts_with("20"))
            && w.bytes().all(|b| b.is_ascii_digit());
        let quality = low.len() > 3
            && low.ends_with('p')
            && low[..low.len() - 1].bytes().all(|b| b.is_ascii_digit());
        let tag = matches!(
            low.as_str(),
            "bluray"
                | "blu-ray"
                | "bdrip"
                | "brrip"
                | "webrip"
                | "web-dl"
                | "webdl"
                | "web"
                | "hdtv"
                | "dvdrip"
                | "x264"
                | "x265"
                | "h264"
                | "hevc"
                | "remastered"
        );
        if !title.is_empty() && (year || quality || tag) {
            break;
        }
        title.push(w);
    }
    while title.last() == Some(&"-") {
        title.pop();
    }
    (title.join(" "), episode)
}

/// `S01E02` or `1x02`.
fn episode_of(w: &str) -> Option<(u32, u32)> {
    let w = w.to_ascii_lowercase();
    let (s, e) = match w.strip_prefix('s') {
        Some(rest) => rest.split_once('e')?,
        None => w.split_once('x')?,
    };
    let e: String = e.chars().take_while(char::is_ascii_digit).collect();
    let small = |n: &str| n.len() <= 3 && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit());
    (small(s) && small(&e)).then(|| (s.parse().unwrap_or(0), e.parse().unwrap_or(0)))
}

/// Saves a subtitle beside its video, named as it (`Film.eng.srt`), so players load it; never
/// over a file that is there.
pub fn save_subtitle(video: &Path, sub: &Subtitle, bytes: &[u8]) -> Result<PathBuf, String> {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
    let head = head.trim_start_matches('\u{feff}').trim_start();
    if head.is_empty() || head.starts_with("<!doctype") || head.starts_with("<html") {
        // i18n: Addons: the subtitle's link gave a web page or nothing
        return Err(crate::i18n::t("The subtitle's link didn't give a subtitle.").to_owned());
    }
    let ext = if head.starts_with("webvtt") {
        "vtt"
    } else if head.starts_with("[script info]") {
        "ass"
    } else {
        "srt"
    };
    let lang: String = sub
        .lang
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .take(12)
        .collect();
    let lang = if lang.is_empty() {
        "sub".to_owned()
    } else {
        lang
    };
    let stem = video
        .file_stem()
        .ok_or("no file name")?
        .to_string_lossy()
        .into_owned();
    for n in 1..100 {
        let more = if n == 1 {
            String::new()
        } else {
            format!(".{n}")
        };
        let to = video.with_file_name(format!("{stem}.{lang}{more}.{ext}"));
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to);
        match made {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, bytes).map_err(|e| e.to_string())?;
                return Ok(to);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e.to_string()),
        }
    }
    // i18n: Addons: a hundred subtitles of that name are beside the video already
    Err(crate::i18n::t("There are too many subtitles beside that video already.").to_owned())
}

fn file() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("addons.json"))
}

pub fn load() -> Vec<Addon> {
    file().map_or_else(Vec::new, |f| load_from(&f))
}

fn load_from(f: &Path) -> Vec<Addon> {
    let Ok(body) = std::fs::read(f) else {
        return Vec::new();
    };
    serde_json::from_slice(&body).unwrap_or_else(|e| {
        // Kept under another name: the next save would write over it.
        tracing::warn!("addons: the list can't be read, set aside: {e}");
        let _ = std::fs::rename(f, f.with_extension("json.corrupt"));
        Vec::new()
    })
}

pub fn save(all: &[Addon]) -> Result<(), String> {
    // i18n: MDM has no folder for its data
    let f = file().ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
    save_to(&f, all)
}

fn save_to(f: &Path, all: &[Addon]) -> Result<(), String> {
    let body = serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?;
    let new = f.with_extension("json.new");
    std::fs::write(&new, body).map_err(|e| e.to_string())?;
    std::fs::rename(&new, f).map_err(|e| e.to_string())
}

/// The torrent's hash in a film's magnet link ([`torrents`]), as MDM's list has it.
pub fn film_hash(magnet: &str) -> Option<String> {
    let rest = magnet.strip_prefix("magnet:?xt=urn:btih:")?;
    Some(rest.split('&').next()?.to_ascii_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    const YOUTUBE: &str = r#"{"id":"a","name":"YouTube","description":"d","resources":["catalog","meta"],"types":["channel"],
      "catalogs":[{"type":"channel","id":"top","extra":[{"name":"search","isRequired":false},{"name":"genre","options":["Music","News & Politics"]},{"name":"skip"}]},
      {"type":"channel","id":"videos","extra":[{"name":"search","isRequired":true}]},{"type":"x","id":"y","extra":[{"name":"odd","isRequired":true}]}]}"#;

    #[test]
    fn a_link_is_read_in_every_form_it_is_given() {
        let a = |s: &str| Ok(Link::Addon(s.to_owned()));
        for given in [
            "https://addon.example/manifest.json",
            " https://addon.example/ ",
            "addon.example",
            "stremio://addon.example/manifest.json",
            "https://addon.example/configure?x=1#top",
        ] {
            assert_eq!(link(given), a("https://addon.example"), "{given}");
        }
        assert_eq!(
            link("https://addon.example/set=1/manifest.json"),
            a("https://addon.example/set=1")
        );
        assert_eq!(
            link("http://127.0.0.1:7000/manifest.json"),
            a("http://127.0.0.1:7000")
        );
        assert!(matches!(
            link("https://stremio-addons.net/addons/x"),
            Ok(Link::Page(_))
        ));
        for bad in [
            "http://addon.example",
            "file:///c:/x",
            "",
            "ftp://a.example",
        ] {
            assert!(link(bad).is_err(), "{bad}");
        }
        let page = r#"<a href="https://t.example/x"><link href="/manifest.json"><b data-u="https://addon.example/manifest.json">"#;
        assert_eq!(link_on_page(page).as_deref(), Some("https://addon.example"));
        assert_eq!(link_on_page("nothing"), None);
    }

    #[test]
    fn a_file_gives_its_links() {
        let list = r#"[{"transportUrl":"https://a.example/manifest.json","manifest":{}},{"transportUrl":"https://a.example/manifest.json"},"https://b.example"]"#;
        assert_eq!(
            links_in_file(list).unwrap(),
            ["https://a.example/manifest.json", "https://b.example"]
        );
        assert_eq!(
            links_in_file("\u{feff}https://a.example\r\n\r\nstremio://b.example\r\nnot one")
                .unwrap(),
            ["https://a.example", "stremio://b.example"]
        );
        assert!(links_in_file(YOUTUBE).unwrap_err().contains("address"));
        assert!(links_in_file("{}").is_err());
    }

    #[test]
    fn an_addon_says_what_it_has() {
        let y = read("https://y.example", YOUTUBE).unwrap();
        assert_eq!(
            y.catalogs.len(),
            2,
            "one that needs what MDM can't give is left out"
        );
        assert!(y.catalogs[0].search && !y.catalogs[0].search_only && y.catalogs[0].pages);
        assert_eq!(y.catalogs[0].genres, ["Music", "News & Politics"]);
        assert!(y.catalogs[1].search_only && !y.subtitles && !y.left_out);
        let s = r#"{"name":"S","resources":[{"name":"subtitles","types":["movie"]},"stream"],"catalogs":[]}"#;
        let s = read("https://s.example", s).unwrap();
        assert!(s.subtitles && s.left_out);
    }

    /// Streams (torrents, films) are never used: an addon with nothing else isn't taken.
    #[test]
    fn an_addon_of_streams_only_is_refused() {
        for r in [r#"["stream"]"#, r#"[{"name":"stream","types":["movie"]}]"#] {
            let m = format!(r#"{{"name":"T","resources":{r},"catalogs":[]}}"#);
            assert!(
                read("https://t.example", &m)
                    .unwrap_err()
                    .contains("streams")
            );
        }
        assert!(read("https://t.example", "<html>").is_err());
        assert!(read("https://t.example", "{}").is_err());
    }

    /// Public domain films' torrents are used, from the addon known to list only those.
    #[test]
    fn a_free_film_gives_its_torrent() {
        let m = r#"{"name":"P","resources":["catalog","stream"],"catalogs":[{"type":"movie","id":"p"}]}"#;
        assert!(!read(FREE[0], m).unwrap().left_out);
        for other in ["https://t.example", "https://caching.stremio.net.t.example"] {
            assert!(read(other, m).unwrap().left_out);
        }
        let e = entries(r#"{"metas":[{"id":"tt1","type":"movie","name":"One Week"}]}"#).unwrap();
        assert!(entry_url(FREE[0], &e[0]).contains("/stream/movie/tt1"));
        assert!(entry_url("https://t.example", &e[0]).contains("/meta/movie/tt1"));
        let hash = "5d640678eae57c72c0d096904fd7d7405ece6653";
        let s = format!(
            r#"{{"streams":[{{"infoHash":"{hash}","title":"💾 1.5 GB","name":"1080p"}},{{"infoHash":"x"}},{{"url":"https://f.example"}}]}}"#
        );
        let v = torrents(&s, "One Week").unwrap();
        assert_eq!(v.len(), 1);
        assert_eq!(
            (v[0].title.as_str(), v[0].date.as_str()),
            ("One Week  1080p", "1.5 GB")
        );
        let link = format!("magnet:?xt=urn:btih:{hash}&dn=One%20Week");
        assert_eq!(film_hash(&link), Some(hash.to_ascii_lowercase()));
        assert_eq!(film_hash("https://www.youtube.com/watch?v=x"), None);
        assert_eq!(v[0].page.as_ref(), Some(&link));
    }

    #[test]
    fn addresses_are_written_as_addons_read_them() {
        let c = Catalog {
            kind: "channel".into(),
            id: "top".into(),
            ..Catalog::default()
        };
        let at = |s, g, n| catalog_url("https://y.example", &c, s, g, n);
        assert_eq!(at("", "", 0), "https://y.example/catalog/channel/top.json");
        assert_eq!(
            at("", "News & Politics", 100),
            "https://y.example/catalog/channel/top/genre=News%20%26%20Politics&skip=100.json"
        );
        assert_eq!(
            at("a+b c", "Music", 0),
            "https://y.example/catalog/channel/top/search=a%2Bb%20c.json"
        );
        let e = Entry {
            id: "tt1".into(),
            kind: "series".into(),
            name: "N".into(),
            year: String::new(),
            about: String::new(),
            picture: None,
        };
        assert_eq!(
            subtitles_url("https://s.example", &e, Some((1, 2))),
            "https://s.example/subtitles/series/tt1%3A1%3A2.json"
        );
    }

    #[test]
    fn a_channel_and_a_title_give_their_videos() {
        let c = r#"{"meta":{"type":"channel","name":"C","videos":[
          {"id":"yt_id:UC1:aaaaaaaaaaa","title":"Old","released":"2020-01-02T00:00:00.000Z","thumbnail":"https://i.example/1.jpg"},
          {"id":"yt_id:UC1:bbbbbbbbbbb","title":"New","released":"2022-01-02T00:00:00.000Z"}]}}"#;
        let v = videos(c).unwrap();
        assert_eq!(
            (v[0].title.as_str(), v[0].date.as_str()),
            ("New", "2022-01-02")
        );
        assert_eq!(
            v[0].page.as_deref(),
            Some("https://www.youtube.com/watch?v=bbbbbbbbbbb")
        );
        // An episode with a stream that isn't YouTube's is only listed.
        let s = r#"{"meta":{"type":"series","name":"S","trailers":[{"source":"ccccccccccc"}],"trailerStreams":[{"ytId":"ccccccccccc"}],
          "videos":[{"id":"tt1:1:2","season":1,"episode":2,"name":"Two","streams":[{"infoHash":"00"},{"url":"https://f.example/x.mp4"}]}]}}"#;
        let v = videos(s).unwrap();
        assert_eq!(v.len(), 2);
        assert!(v[0].page.is_some());
        assert_eq!((v[1].title.as_str(), &v[1].page), ("1x02  Two", &None));
        assert!(videos("{}").unwrap().is_empty());
    }

    #[test]
    fn a_file_name_gives_its_title_and_episode() {
        for (file, title, ep) in [
            (
                "Night.of.the.Living.Dead.1968.720p.BluRay.mkv",
                "Night of the Living Dead",
                None,
            ),
            ("Some Show - S01E02 - Pilot.mp4", "Some Show", Some((1, 2))),
            ("some_show_1x05.avi", "some show", Some((1, 5))),
            ("2012.2009.1080p.mkv", "2012", None),
            ("Metropolis (1927) [1080p].mp4", "Metropolis", None),
            ("clip 1920x1080.mp4", "clip 1920x1080", None),
        ] {
            assert_eq!(guess(file), (title.to_owned(), ep), "{file}");
        }
    }

    #[test]
    fn a_subtitle_goes_beside_its_video_over_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let video = dir.path().join("Film.2020.mkv");
        let s = r#"{"subtitles":[{"id":"1","url":"https://s.example/1","lang":"eng"},{"id":"2","url":"file:///c:/x","lang":"eng"}]}"#;
        let mut subs = subtitles(s).unwrap();
        assert_eq!(subs.len(), 1);
        let name = |p: PathBuf| p.file_name().unwrap().to_string_lossy().into_owned();
        let srt = b"1\n00:00:01,000 --> 00:00:02,000\nHi\n";
        assert_eq!(
            name(save_subtitle(&video, &subs[0], srt).unwrap()),
            "Film.2020.eng.srt"
        );
        assert_eq!(
            name(save_subtitle(&video, &subs[0], srt).unwrap()),
            "Film.2020.eng.2.srt"
        );
        subs[0].lang = "../../x".into();
        assert_eq!(
            name(save_subtitle(&video, &subs[0], b"WEBVTT\n").unwrap()),
            "Film.2020.x.vtt"
        );
        assert!(save_subtitle(&video, &subs[0], b"<!DOCTYPE html>").is_err());
        assert!(save_subtitle(&video, &subs[0], b"").is_err());
    }

    #[test]
    fn the_list_is_kept_and_a_broken_one_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("addons.json");
        assert!(load_from(&f).is_empty());
        let all = vec![read("https://y.example", YOUTUBE).unwrap()];
        save_to(&f, &all).unwrap();
        save_to(&f, &all).unwrap();
        assert_eq!(load_from(&f), all);
        std::fs::write(&f, "[{").unwrap();
        assert!(load_from(&f).is_empty());
        assert!(f.with_extension("json.corrupt").exists());
    }
}
