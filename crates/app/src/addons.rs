//! Addons (beyond IDM; this build only): web services that speak the Stremio addon protocol, which
//! the user adds by their link or from a file. An addon is an address: `<address>/manifest.json`
//! says what it has, and its answers are JSON.
//!
//! MDM uses the protocol's four parts: catalogues (channels, titles), what is in one of their
//! entries (a channel's videos, a series' episodes, a title's trailers), the streams of a video
//! ([`crate::addonstreams`]), and subtitles. Each is asked of every addon that says it has it for
//! that type and number ([`Addon::has`]). Both public and private (configured/tokenized) addons
//! are supported; private addon URLs are sealed on disk and masked in the UI and logs.
//!
//! This file holds no window and asks nothing: addresses, answers read, files saved. What is
//! asked goes through [`crate::addonnet`].

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::addonstreams::Stream;

/// The catalogue a film's or an episode's number is looked up in (subtitles and stream-only
/// addons' searches are asked by it).
pub const TITLES: &str = "https://v3-cinemeta.strem.io";
/// The catalogue that knows an anime by MyAnimeList's number and others', and gives its episodes
/// the numbers streams are asked by.
pub const ANIME: &str = "https://anime-kitsu.strem.fun";
/// MyAnimeList, whose pages list anime and say all there is of each.
pub const MAL: &str = "https://myanimelist.net";
/// The type that stands for all that addons for adults have.
pub const ADULT: &str = "+18";
/// The list of what airs now.
pub const AIRING: &str = "Airing Now";
/// The order of a search by when they began.
const NEWEST: u8 = 2;
/// Its lists: their name, its ranking of them, and what a search of it is narrowed by (type,
/// status) and ordered by. 0: nothing. What airs now has no ranking but by score, which the same
/// old ones lead: it is a search, the newest first.
/// shortcut: a search has no order by favourites, so with a genre too it is by members.
const MAL_LISTS: [(&str, &str, [u8; 3]); 10] = [
    ("TV", "tv", [1, 0, 0]),
    ("Movie", "movie", [3, 0, 0]),
    ("OVA", "ova", [2, 0, 0]),
    ("ONA", "ona", [5, 0, 0]),
    ("Special", "special", [4, 0, 0]),
    ("Top Anime", "", [0, 0, 3]),
    (AIRING, "", [0, 1, NEWEST]),
    ("Upcoming", "upcoming", [0, 3, 7]),
    ("Most Popular", "bypopularity", [0, 0, 7]),
    ("Most Favorited", "favorite", [0, 0, 7]),
];
/// Its genres, by its numbers of them.
const MAL_GENRES: [(&str, u8); 18] = [
    ("Action", 1),
    ("Adventure", 2),
    ("Avant Garde", 5),
    ("Award Winning", 46),
    ("Boys Love", 28),
    ("Comedy", 4),
    ("Drama", 8),
    ("Fantasy", 10),
    ("Girls Love", 26),
    ("Gourmet", 47),
    ("Horror", 14),
    ("Mystery", 7),
    ("Romance", 22),
    ("Sci-Fi", 24),
    ("Slice of Life", 36),
    ("Sports", 30),
    ("Supernatural", 37),
    ("Suspense", 41),
];
/// What else it says an anime is about, by the same numbers: the tags of its information.
const MAL_TAGS: [(&str, u8); 56] = [
    ("Adult Cast", 50),
    ("Anthropomorphic", 51),
    ("CGDCT", 52),
    ("Childcare", 53),
    ("Combat Sports", 54),
    ("Crossdressing", 81),
    ("Delinquents", 55),
    ("Detective", 39),
    ("Ecchi", 9),
    ("Educational", 56),
    ("Erotica", 49),
    ("Gag Humor", 57),
    ("Gore", 58),
    ("Harem", 35),
    ("High Stakes Game", 59),
    ("Historical", 13),
    ("Isekai", 62),
    ("Iyashikei", 63),
    ("Josei", 43),
    ("Love Polygon", 64),
    ("Love Status Quo", 74),
    ("Magical Sex Shift", 65),
    ("Mahou Shoujo", 66),
    ("Martial Arts", 17),
    ("Mecha", 18),
    ("Medical", 67),
    ("Military", 38),
    ("Music", 19),
    ("Mythology", 6),
    ("Organized Crime", 68),
    ("Otaku Culture", 69),
    ("Parody", 20),
    ("Performing Arts", 70),
    ("Pets", 71),
    ("Psychological", 40),
    ("Racing", 3),
    ("Reincarnation", 72),
    ("Reverse Harem", 73),
    ("Samurai", 21),
    ("School", 23),
    ("Seinen", 42),
    ("Shoujo", 25),
    ("Shounen", 27),
    ("Showbiz", 75),
    ("Space", 29),
    ("Strategy Game", 11),
    ("Super Power", 31),
    ("Survival", 76),
    ("Team Sports", 77),
    ("Time Travel", 78),
    ("Urban Fantasy", 82),
    ("Vampire", 32),
    ("Video Game", 79),
    ("Villainess", 83),
    ("Visual Arts", 80),
    ("Workplace", 48),
];
/// Its genre for children.
pub const KIDS: &str = "Kids";
/// How many links one file may add.
const MAX_LINKS: usize = 50;
/// How large a list of addons is read.
pub const MAX_FILE: u64 = 2 * 1024 * 1024;

#[derive(Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Addon {
    /// Its address, without `/manifest.json` (may include a query string for private addons).
    pub url: String,
    pub name: String,
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub catalogs: Vec<Catalog>,
    /// What it has. Empty in a list saved before this was kept, until its manifest is read again.
    #[serde(default)]
    pub resources: Vec<Resource>,
    /// The types and the numbers' beginnings it has them for, where a resource doesn't say.
    #[serde(default)]
    pub types: Vec<String>,
    #[serde(default)]
    pub prefixes: Vec<String>,
    #[serde(default)]
    pub off: bool,
    /// Private/configured addon: its address is sealed on disk and masked in the UI and logs.
    #[serde(default)]
    pub private: bool,
    /// What it has is for adults: it says so, or its types do.
    #[serde(default)]
    pub adult: bool,
}

impl std::fmt::Debug for Addon {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let shown = if self.private {
            redact_url(&self.url)
        } else {
            self.url.clone()
        };
        f.debug_struct("Addon")
            .field("url", &shown)
            .field("name", &self.name)
            .field("version", &self.version)
            .field("off", &self.off)
            .field("private", &self.private)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Resource {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub types: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub prefixes: Option<Vec<String>>,
}

impl Addon {
    /// Whether it is on and has `what` (`meta`, `stream`, `subtitles`) at all.
    pub fn gives(&self, what: &str) -> bool {
        !self.off && self.resources.iter().any(|r| r.name == what)
    }

    /// Whether it is on and has `what` for the video numbered `id` of type `kind`.
    pub fn has(&self, what: &str, kind: &str, id: &str) -> bool {
        let fits = |r: &Resource| {
            let types = r.types.as_ref().unwrap_or(&self.types);
            let prefixes = r.prefixes.as_ref().unwrap_or(&self.prefixes);
            (types.is_empty() || types.iter().any(|t| t == kind))
                && (prefixes.is_empty() || prefixes.iter().any(|p| id.starts_with(p.as_str())))
        };
        !self.off && self.resources.iter().any(|r| r.name == what && fits(r))
    }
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
    /// It answers only for one of its genres.
    #[serde(default)]
    pub genre_only: bool,
    #[serde(default)]
    pub pages: bool,
}

/// A catalogue's entry: a channel, a film, a series.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub kind: String,
    pub name: String,
    pub year: String,
    pub genres: Vec<String>,
    /// "IMDb 7.8", or empty.
    pub rating: String,
    /// Its actors, the first few or none in a list of entries.
    pub cast: Vec<String>,
    pub about: String,
    pub picture: Option<String>,
}

impl Entry {
    /// Its year, genres and rating on a line, then its description.
    pub fn said(&self) -> String {
        let genres = self.genres.join(", ");
        lines([&self.year, &genres, &self.rating], &self.about)
    }

    /// Whether it is of `genre`, however an addon writes it.
    pub fn is_of(&self, genre: &str) -> bool {
        self.genres.iter().any(|g| g.eq_ignore_ascii_case(genre))
    }
}

/// A video of an entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Video {
    /// The number its streams and subtitles are asked by; empty for a trailer.
    pub id: String,
    pub title: String,
    pub date: String,
    pub about: String,
    /// Its page on YouTube; without one its streams are asked for.
    pub page: Option<String>,
    pub picture: Option<String>,
    /// The streams named with it: no addon is asked for others then.
    pub streams: Vec<Stream>,
}

/// An actor, and their photo's address when the addon gives one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CastMember {
    pub name: String,
    pub photo: Option<String>,
}

/// What an addon says of an entry.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub about: String,
    pub videos: Vec<Video>,
    pub cast: Vec<CastMember>,
    pub director: Vec<String>,
    /// As the addon writes it: "142 min".
    pub runtime: String,
    pub genres: Vec<String>,
    /// As an [`Entry`]'s.
    pub rating: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Subtitle {
    pub url: String,
    pub lang: String,
    pub name: String,
    /// Where others of its language are, should its own server not give it ([`with_others`]).
    pub others: Vec<String>,
}

/// What a link the user gave leads to.
#[derive(Clone, Debug, PartialEq)]
pub enum Link {
    /// The addon itself: its address.
    Addon(String),
    /// Its page on a list of addons, whose text names it ([`link_on_page`]).
    Page(String),
}

pub fn text(v: &Value, key: &str) -> String {
    match v.get(key) {
        Some(Value::String(s)) => s.trim().to_owned(),
        Some(Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

pub fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    v.get(key).and_then(Value::as_array).map_or(&[], |a| a)
}

fn web(s: String) -> Option<String> {
    let u = url::Url::parse(&s).ok()?;
    matches!(u.scheme(), "http" | "https").then_some(s)
}

/// `url` when it is a web address the addon at `base` may name: not one of this computer or its
/// network, unless the addon is there too.
pub fn reachable(url: &str, base: &str) -> Option<String> {
    mdm_ipc::capture::web_target_allowed(url, base).then(|| url.to_owned())
}

pub fn json(body: &str) -> Result<Value, String> {
    // i18n: Addons: an addon's server answered with something that isn't an addon's answer
    serde_json::from_str(body)
        .map_err(|_| crate::i18n::t("The addon's answer can't be read.").to_owned())
}

/// Whether `host` is this computer or a private local network address (RFC 1918, ULA, `.local`).
fn is_local_host(host: &str) -> bool {
    let bare = host.trim_matches(['[', ']']);
    if bare.eq_ignore_ascii_case("localhost") || bare.to_ascii_lowercase().ends_with(".local") {
        return true;
    }
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return match ip {
            std::net::IpAddr::V4(v4) => v4.is_loopback() || v4.is_private() || v4.is_link_local(),
            std::net::IpAddr::V6(v6) => {
                v6.is_loopback()
                    || (v6.segments()[0] & 0xfe00) == 0xfc00
                    || (v6.segments()[0] & 0xffc0) == 0xfe80
            }
        };
    }
    false
}

/// Heuristic: does this addon base URL carry embedded user configuration or credentials
/// (debrid API keys, base64 config segments, query tokens, or basic auth)?
pub fn looks_private(base: &str) -> bool {
    let Ok(u) = url::Url::parse(base) else {
        return false;
    };
    if !u.username().is_empty() || u.password().is_some() {
        return true;
    }
    if u.query().is_some_and(|q| !q.is_empty()) {
        return true;
    }
    for seg in u.path().split('/').filter(|s| !s.is_empty()) {
        if seg == "manifest.json" {
            continue;
        }
        let lower = seg.to_ascii_lowercase();
        if seg.contains('=')
            || seg.contains('|')
            || seg.contains(':')
            || lower.contains("%3d")
            || lower.contains("%7c")
            || seg.len() >= 24
        {
            return true;
        }
    }
    false
}

/// Mask userinfo, configuration path segments, and query parameters in an addon address for safe
/// display in errors, lists, and logs.
pub fn redact_url(raw: &str) -> String {
    let Ok(u) = url::Url::parse(raw) else {
        return "••••".to_owned();
    };
    let mut out = format!("{}://", u.scheme());
    if !u.username().is_empty() || u.password().is_some() {
        out.push_str("••••@");
    }
    if let Some(h) = u.host_str() {
        out.push_str(h);
    }
    if let Some(p) = u.port() {
        out.push(':');
        out.push_str(&p.to_string());
    }
    let path = u
        .path()
        .strip_suffix("/manifest.json")
        .unwrap_or(u.path())
        .trim_end_matches('/');
    if !path.is_empty() {
        out.push_str("/••••");
    }
    if u.query().is_some_and(|q| !q.is_empty()) {
        out.push_str("?••••");
    }
    out
}

/// Append a resource path `suffix` (starting with `/`) to an addon `base`, preserving any query
/// string at the end (for private addons that authenticate with `?token=…`).
pub fn with_path(base: &str, suffix: &str) -> String {
    match base.split_once('?') {
        Some((path, query)) if !query.is_empty() => {
            format!("{}{suffix}?{query}", path.trim_end_matches('/'))
        }
        _ => format!("{}{suffix}", base.trim_end_matches('/')),
    }
}

/// The addon's `manifest.json` address, preserving any query parameters.
pub fn manifest_url(base: &str) -> String {
    with_path(base, "/manifest.json")
}

/// Recognize a direct content ID typed in Search (e.g. `tt0133093`, `tt0903747:1:2`, `kitsu:1`).
pub fn parse_direct_id(raw: &str) -> Option<(String, Option<&'static str>)> {
    let s = raw.trim();
    if s.is_empty() || s.contains(char::is_whitespace) {
        return None;
    }
    if let Some(rest) = s.strip_prefix("tt") {
        let mut parts = rest.split(':');
        let digits = parts.next()?;
        if digits.len() >= 5 && digits.bytes().all(|b| b.is_ascii_digit()) {
            let tail: Vec<&str> = parts.collect();
            if tail.is_empty() {
                return Some((s.to_owned(), None));
            }
            if tail.len() == 2
                && tail
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            {
                return Some((s.to_owned(), Some("series")));
            }
        }
    }
    for prefix in ["kitsu:", "tmdb:", "mal:", "anilist:"] {
        if let Some(rest) = s.strip_prefix(prefix) {
            let parts: Vec<&str> = rest.split(':').collect();
            if (1..=3).contains(&parts.len())
                && parts
                    .iter()
                    .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
            {
                return Some((s.to_owned(), (parts.len() >= 2).then_some("series")));
            }
        }
    }
    None
}

/// The link a user gives: the addon's address (with or without `/manifest.json` or `/configure`),
/// a `stremio://` one, or its page on stremio-addons.net. Preserves query tokens on private
/// addons and allows local/LAN `http://` servers alongside `https://`.
pub fn link(given: &str) -> Result<Link, String> {
    let given = given.trim();
    let given = match given.get(..10) {
        Some(s) if s.eq_ignore_ascii_case("stremio://") => {
            let rest = &given[10..];
            let authority = rest
                .split(['/', '?', '#'])
                .next()
                .unwrap_or("")
                .rsplit('@')
                .next()
                .unwrap_or("");
            let host = if let Some(h) = authority.strip_prefix('[') {
                h.split(']').next().unwrap_or("")
            } else {
                authority.split(':').next().unwrap_or("")
            };
            let scheme = if is_local_host(host) {
                "http://"
            } else {
                "https://"
            };
            format!("{scheme}{rest}")
        }
        _ if !given.contains("://") => format!("https://{given}"),
        _ => given.to_owned(),
    };
    // i18n: Addons: the link typed isn't a web address
    let bad = || crate::i18n::t("That isn't an addon's link.").to_owned();
    let mut u = url::Url::parse(&given).map_err(|_| bad())?;
    let host = u.host_str().ok_or_else(bad)?.to_owned();
    let local = is_local_host(&host);
    if u.scheme() != "https" && !(local && u.scheme() == "http") {
        // i18n: Addons: the link typed isn't an https one
        return Err(crate::i18n::t("An addon's link must start with https://.").to_owned());
    }
    if matches!(
        host.as_str(),
        "stremio-addons.net" | "www.stremio-addons.net"
    ) {
        return Ok(Link::Page(u.into()));
    }
    // Stremio Web install links carry the real addon URL in `addon=...` (fragment or query),
    // e.g. `https://web.stremio.com/#/addons?addon=https%3A%2F%2F...%2Fmanifest.json`.
    if let Some(embedded) = embedded_addon_param(&u) {
        return link(&embedded);
    }
    if matches!(
        host.to_ascii_lowercase().as_str(),
        "web.stremio.com" | "app.strem.io" | "staging.strem.io"
    ) {
        // i18n: Addons: the user pasted Stremio Web's own address instead of an addon link
        return Err(crate::i18n::t(
            "That is Stremio Web's address, not an addon. Paste the addon's manifest.json or stremio:// link.",
        )
        .to_owned());
    }
    u.set_fragment(None);
    let path = u.path().trim_end_matches('/').to_owned();
    if let Some(stripped) = path.strip_suffix("/configure") {
        u.set_path(stripped.trim_end_matches('/'));
        u.set_query(None);
    } else if let Some(stripped) = path.strip_suffix("/manifest.json") {
        u.set_path(stripped.trim_end_matches('/'));
    } else {
        u.set_path(&path);
    }
    let query = u.query().map(str::to_owned);
    u.set_query(None);
    let base = u.as_str().trim_end_matches('/');
    let out = match query.filter(|q| !q.is_empty()) {
        Some(q) => format!("{base}?{q}"),
        None => base.to_owned(),
    };
    Ok(Link::Addon(out))
}

fn embedded_addon_param(u: &url::Url) -> Option<String> {
    let find_in = |qs: &str| {
        url::form_urlencoded::parse(qs.as_bytes())
            .find(|(k, _)| k == "addon")
            .map(|(_, v)| v.into_owned())
            .filter(|v| !v.trim().is_empty())
    };
    if let Some(frag) = u.fragment()
        && let Some((_, qs)) = frag.split_once('?')
        && let Some(found) = find_in(qs)
    {
        return Some(found);
    }
    u.query().and_then(find_in)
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

/// An addon from its manifest, or why MDM can't use it.
pub fn read(base: &str, body: &str) -> Result<Addon, String> {
    let v = json(body)?;
    let addon = Addon {
        url: base.to_owned(),
        name: text(&v, "name"),
        id: text(&v, "id"),
        version: text(&v, "version"),
        about: text(&v, "description"),
        catalogs: list(&v, "catalogs").iter().filter_map(catalog).collect(),
        resources: list(&v, "resources").iter().filter_map(resource).collect(),
        types: strings(list(&v, "types")),
        prefixes: strings(list(&v, "idPrefixes")),
        off: false,
        private: looks_private(base),
        adult: is_adult(&v),
    };
    if addon.name.is_empty() {
        // i18n: Addons: the address given answers, but not as an addon
        return Err(crate::i18n::t("There is no addon at that link.").to_owned());
    }
    let some = ["meta", "stream", "subtitles"]
        .iter()
        .any(|w| addon.gives(w));
    if addon.catalogs.is_empty() && !some {
        // i18n: Addons: an addon refused: it has nothing of what MDM asks addons for
        return Err(crate::i18n::t(
            "This addon has no catalogues, streams or subtitles for MDM to use.",
        )
        .to_owned());
    }
    Ok(addon)
}

impl Addon {
    /// [`Self::adult`], or its name says so.
    pub fn for_adults(&self) -> bool {
        let name = self.name.to_lowercase();
        self.adult || ["porn", "hentai", "xxx"].iter().any(|w| name.contains(w))
    }
}

fn is_adult(manifest: &Value) -> bool {
    let hint = manifest.pointer("/behaviorHints/adult") == Some(&Value::Bool(true));
    let types = strings(list(manifest, "types"));
    let named = |t: &String| matches!(t.as_str(), "porn" | "hentai" | "adult" | "xxx");
    hint || types.iter().any(named)
}

fn strings(a: &[Value]) -> Vec<String> {
    a.iter()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

/// `"stream"`, or `{"name":"stream","types":["movie"],"idPrefixes":["tt"]}`.
fn resource(v: &Value) -> Option<Resource> {
    let some = |key: &str| v.get(key)?.as_array().map(|a| strings(a));
    let name = v.as_str().map_or_else(|| text(v, "name"), str::to_owned);
    (!name.is_empty()).then(|| Resource {
        name,
        types: some("types"),
        prefixes: some("idPrefixes"),
    })
}

fn catalog(v: &Value) -> Option<Catalog> {
    let (kind, id) = (text(v, "type"), text(v, "id"));
    if kind.is_empty() || id.is_empty() {
        return None;
    }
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
        "genre" => c.genre_only |= required,
        _ if required => return None,
        _ => {}
    }
    Some(())
}

pub fn enc(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes())
        .collect::<String>()
        .replace('+', "%20")
}

pub fn catalog_url(base: &str, c: &Catalog, search: &str, genre: &str, skip: usize) -> String {
    let mut extra = Vec::new();
    let first = c.genres.first().filter(|_| c.genre_only);
    let genre = if genre.is_empty() {
        first.map_or("", String::as_str)
    } else {
        genre
    };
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
    let suffix = format!("/catalog/{}/{}{extra}.json", enc(&c.kind), enc(&c.id));
    with_path(base, &suffix)
}

/// Where `what` (`meta`, `stream`, `subtitles`) is asked for the video numbered `id`, with
/// `extra` as [`subtitle_extra`] writes it.
pub fn asked(base: &str, what: &str, kind: &str, id: &str, extra: &str) -> String {
    let extra = if extra.is_empty() {
        String::new()
    } else {
        format!("/{extra}")
    };
    let suffix = format!("/{what}/{}/{}{extra}.json", enc(kind), enc(id));
    with_path(base, &suffix)
}

/// What a video's file is known by, for subtitles that fit it: what isn't known isn't said.
pub fn subtitle_extra(file: &str, size: Option<u64>, hash: &str) -> String {
    let mut all = Vec::new();
    if !hash.is_empty() {
        all.push(format!("videoHash={}", enc(hash)));
    }
    all.extend(size.map(|n| format!("videoSize={n}")));
    if !file.is_empty() {
        all.push(format!("filename={}", enc(file)));
    }
    all.join("&")
}

/// The hash subtitle sites know a video's file by (OpenSubtitles'): its size and the 64-bit words
/// of its first and last 64 KB, added up. With its size; none for a file too small.
pub fn video_hash(file: &Path) -> std::io::Result<Option<(String, u64)>> {
    use std::io::{Read, Seek, SeekFrom};
    const PART: u64 = 64 * 1024;
    let mut f = std::fs::File::open(file)?;
    let size = f.metadata()?.len();
    if size < 2 * PART {
        return Ok(None);
    }
    let mut sum = size;
    for at in [0, size - PART] {
        f.seek(SeekFrom::Start(at))?;
        let mut part = Vec::new();
        Read::by_ref(&mut f).take(PART).read_to_end(&mut part)?;
        for w in part.as_chunks().0 {
            sum = sum.wrapping_add(u64::from_le_bytes(*w));
        }
    }
    Ok(Some((format!("{sum:016x}"), size)))
}

pub fn entries(body: &str) -> Result<Vec<Entry>, String> {
    let v = json(body)?;
    Ok(list(&v, "metas")
        .iter()
        .map(entry)
        .filter(|e| !e.id.is_empty() && !e.kind.is_empty() && !e.name.is_empty())
        .collect())
}

/// The entry an addon's page of it is about: a search often lists it without genres or rating.
pub fn entry_of(body: &str) -> Result<Entry, String> {
    Ok(entry(json(body)?.get("meta").unwrap_or(&Value::Null)))
}

fn entry(m: &Value) -> Entry {
    Entry {
        id: text(m, "id"),
        kind: text(m, "type"),
        name: text(m, "name"),
        year: text(m, "releaseInfo"),
        genres: genres(m),
        rating: rating(m),
        cast: cast(m).into_iter().map(|c| c.name).collect(),
        about: text(m, "description"),
        picture: first_web(m, &["poster", "thumbnailHigh", "thumbnail", "background"]),
    }
}

/// `"cast":["A","B"]`, or `"A, B"`: each once.
fn names(m: &Value, key: &str) -> Vec<String> {
    let mut all = strings(list(m, key));
    if all.is_empty() {
        all = text(m, key).split(',').map(str::to_owned).collect();
    }
    let mut seen = std::collections::HashSet::new();
    let all = all.iter().map(|g| g.trim().to_owned());
    all.filter(|g| !g.is_empty() && seen.insert(g.clone()))
        .collect()
}

/// `genres`, or `genre` in its place.
fn genres(m: &Value) -> Vec<String> {
    Some(names(m, "genres"))
        .filter(|g| !g.is_empty())
        .unwrap_or_else(|| names(m, "genre"))
}

/// The actors from every place addons name them in: `cast`, then the longer lists some add, which
/// have photos (`"app_extras":{"cast":[{"name":"A","photo":"https://…"}]}`, or as The Movie
/// Database has them), then the links.
fn cast(m: &Value) -> Vec<CastMember> {
    let plain = |name: String| CastMember { name, photo: None };
    let mut all = Vec::new();
    add_cast(&mut all, names(m, "cast").into_iter().map(plain));
    let extras = m.get("app_extras").unwrap_or(&Value::Null);
    let more = [
        list(extras, "cast"),
        list(m, "credits_cast"),
        list(m, "cast"),
    ];
    let more = more.into_iter().flatten().map(|x| {
        let photo = first_web(x, &["photo", "image", "thumbnail"]).or_else(|| {
            let path = text(x, "profile_path");
            path.starts_with('/')
                .then(|| format!("https://image.tmdb.org/t/p/w185{path}"))
        });
        CastMember {
            name: text(x, "name"),
            photo,
        }
    });
    add_cast(&mut all, more);
    let links = linked(m, &["cast", "actors", "actor"]);
    add_cast(&mut all, links.into_iter().map(plain));
    all
}

/// Adds those of `more` who aren't in `all`, after them, and the photos of those who are.
pub fn add_cast(all: &mut Vec<CastMember>, more: impl IntoIterator<Item = CastMember>) {
    for mut c in more {
        // "Judith O&apos;Dea": some addons write names as a page does.
        if c.name.contains('&') {
            c.name = said(&c.name);
        }
        c.name = c.name.trim().to_owned();
        let low = c.name.to_lowercase();
        match all.iter_mut().find(|o| o.name.to_lowercase() == low) {
            _ if low.is_empty() => {}
            Some(o) => o.photo = o.photo.take().or(c.photo),
            None => all.push(c),
        }
    }
}

/// Where Wikidata says who is in the title of that IMDb number, voices too.
pub fn cast_url(id: &str) -> Option<String> {
    is_imdb(id).then(|| {
        let query = format!(
            r#"SELECT ?name ?nameLabel ?known (SAMPLE(?p) AS ?photo) WHERE {{ ?t wdt:P345 "{id}"; wdt:P161|wdt:P725 ?name. ?name wikibase:sitelinks ?known. OPTIONAL {{ ?name wdt:P18 ?p }} SERVICE wikibase:label {{ bd:serviceParam wikibase:language "en,mul" }} }} GROUP BY ?name ?nameLabel ?known LIMIT 500"#
        );
        format!("https://query.wikidata.org/sparql?format=json&query={}", enc(&query))
    })
}

/// Where Wikidata says which performers of films for adults `title` names: its neighbouring words
/// are looked for as their very names. [`cast_of`] reads the answer.
pub fn named_url(title: &str) -> Option<String> {
    let mut names: Vec<String> = Vec::new();
    // Nothing else may get into the query.
    for run in title.split(|c: char| !c.is_alphabetic() && !matches!(c, '\'' | '.' | '-' | ' ')) {
        let words: Vec<&str> = run.split_whitespace().collect();
        for two in words.windows(2) {
            if !two.iter().all(|w| w.starts_with(char::is_uppercase)) {
                continue;
            }
            let name = format!("{} {}", unshouted(two[0]), unshouted(two[1]));
            if !names.contains(&name) && names.len() < 40 {
                names.push(name);
            }
        }
    }
    if names.is_empty() {
        return None;
    }
    let names: Vec<String> = names.iter().map(|n| format!("\"{n}\"@en")).collect();
    let query = format!(
        r#"SELECT ?name ?nameLabel ?known (SAMPLE(?p) AS ?photo) WHERE {{ VALUES ?nameLabel {{ {} }} ?name rdfs:label ?nameLabel; wdt:P106 wd:Q488111; wikibase:sitelinks ?known. OPTIONAL {{ ?name wdt:P18 ?p }} }} GROUP BY ?name ?nameLabel ?known LIMIT 50"#,
        names.join(" ")
    );
    Some(format!(
        "https://query.wikidata.org/sparql?format=json&query={}",
        enc(&query)
    ))
}

/// "Ann" of "ANN"; an initial stays.
fn unshouted(word: &str) -> String {
    if word.chars().any(char::is_lowercase) {
        return word.to_owned();
    }
    let mut all = word.chars();
    let first = all.next().into_iter();
    first.chain(all.flat_map(char::to_lowercase)).collect()
}

/// The actors of an answer to [`cast_url`]. It has no order of its own: the best known lead.
pub fn cast_of(body: &str) -> Result<Vec<CastMember>, String> {
    let v = json(body)?;
    let rows = list(v.get("results").unwrap_or(&Value::Null), "bindings");
    let of = |x: &Value, k: &str| x.get(k).map(|v| text(v, "value")).unwrap_or_default();
    let mut all: Vec<(u32, CastMember)> = rows
        .iter()
        .map(|x| {
            let photo = of(x, "photo");
            let photo = photo.split_once("/Special:FilePath/").map(|(_, file)| {
                format!("https://commons.wikimedia.org/wiki/Special:FilePath/{file}?width=250")
            });
            let name = of(x, "nameLabel");
            (
                of(x, "known").parse().unwrap_or(0),
                CastMember { name, photo },
            )
        })
        // One without a name is given by its number: "Q42".
        .filter(|(_, c)| !numbered(&c.name, "Q"))
        .collect();
    all.sort_by_key(|(known, _)| std::cmp::Reverse(*known));
    Ok(all.into_iter().map(|(_, c)| c).collect())
}

fn numbered(s: &str, prefix: &str) -> bool {
    s.strip_prefix(prefix)
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

pub fn is_imdb(id: &str) -> bool {
    numbered(id, "tt")
}

/// The titles' own catalogue's poster of the title of that IMDb number.
pub fn poster_url(id: &str) -> Option<String> {
    is_imdb(id).then(|| format!("https://images.metahub.space/poster/small/{id}/img"))
}

/// The first of `keys` that holds a web address.
fn first_web(m: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|k| web(text(m, k)))
}

/// Where IMDb's own search box looks for `key`: an actor's name, or a title's number.
pub fn imdb_url(key: &str) -> String {
    let key = enc(&key.trim().to_lowercase());
    format!("https://v3.sg.media-imdb.com/suggestion/x/{key}.json")
}

/// The picture in an answer to [`imdb_url`]: that very title's poster, or the photo of the best
/// known of that very name, as a search also finds others.
pub fn imdb_picture(body: &str, key: &str) -> Option<String> {
    let v = json(body).ok()?;
    let name = plain(key);
    let theirs = list(&v, "d").iter().find(|x| {
        let id = text(x, "id");
        id == key || (id.starts_with("nm") && plain(&text(x, "l")) == name)
    })?;
    let whole = web(text(theirs.get("i")?, "imageUrl"))?;
    // As large as it is shown: the whole one may be several megabytes.
    Some(match whole.strip_suffix("._V1_.jpg") {
        Some(start) => format!("{start}._V1_UX300.jpg"),
        None => whole,
    })
}

/// A name to compare: its letters and digits.
fn plain(s: &str) -> String {
    let s = s.to_lowercase();
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Where Wikipedia is searched for who `name` is: their page has another title, or it is a list
/// of those of that name.
pub fn person_search_url(name: &str) -> String {
    let name = enc(&format!("{} actor", name.trim()));
    format!(
        "https://en.wikipedia.org/w/api.php?action=query&generator=search&gsrsearch={name}&gsrlimit=3&prop=pageimages%7Cdescription&piprop=thumbnail&pithumbsize=200&format=json"
    )
}

/// The photo in an answer to [`person_search_url`]: of the first who acts and has that very name,
/// as a search also finds others.
pub fn photo_found(body: &str, name: &str) -> Option<String> {
    let v = json(body).ok()?;
    let pages = v.get("query")?.get("pages")?.as_object()?;
    let mut pages: Vec<&Value> = pages.values().collect();
    pages.sort_by_key(|p| p.get("index").and_then(Value::as_u64));
    let name = plain(name);
    // "Ann Lee (actress)"
    let titled = |p: &Value| plain(text(p, "title").split(" (").next().unwrap_or_default());
    let theirs = |p: &&Value| acts(p) && titled(p) == name;
    let mut theirs = pages.into_iter().filter(theirs);
    theirs.find_map(|p| web(text(p.get("thumbnail")?, "source")))
}

/// Where ThePornDB is searched for performers: it answers those who have a key of their own.
pub const PERFORMERS: &str = "https://api.theporndb.net/performers?q=";

pub fn performer_url(name: &str) -> String {
    format!("{PERFORMERS}{}", enc(name.trim()))
}

/// The photo in an answer to [`performer_url`]: of the first of that very name, or known by it.
pub fn performer_photo(body: &str, name: &str) -> Option<String> {
    let v = json(body).ok()?;
    let name = plain(name);
    let photo = |p: &Value| {
        let poster = || web(text(list(p, "posters").first()?, "url"));
        first_web(p, &["face", "image", "thumbnail"]).or_else(poster)
    };
    let named = |p: &&Value| plain(&text(p, "name")) == name;
    let known = |p: &&Value| {
        let also = strings(list(p, "aliases"));
        also.iter().any(|a| plain(a) == name)
    };
    let all = list(&v, "data");
    let mut theirs = all.iter().filter(named).chain(all.iter().filter(known));
    theirs.find_map(photo)
}

/// Whether a page of Wikipedia is of someone who acts.
fn acts(page: &Value) -> bool {
    let is = text(page, "description").to_lowercase();
    let acts = [
        "actor",
        "actress",
        "comedian",
        "film",
        "television",
        "performer",
        "entertainer",
        "singer",
    ];
    acts.iter().any(|a| is.contains(a))
}

/// Those under `key`, or in the links.
fn people(m: &Value, key: &str, categories: &[&str]) -> Vec<String> {
    let all = names(m, key);
    if !all.is_empty() {
        return all;
    }
    linked(m, categories)
}

/// Those newer addons give as `"links":[{"name":"A","category":"Cast"}]`.
fn linked(m: &Value, categories: &[&str]) -> Vec<String> {
    let of = |l: &&Value| categories.contains(&text(l, "category").to_lowercase().as_str());
    let links = list(m, "links").iter().filter(of);
    links
        .map(|l| text(l, "name"))
        .filter(|n| !n.is_empty())
        .collect()
}

fn rating(m: &Value) -> String {
    match text(m, "imdbRating") {
        r if r.is_empty() => r,
        r => format!("IMDb {r}"),
    }
}

/// `facts` on a line, those there are, then `about`.
fn lines<const N: usize>(facts: [&str; N], about: &str) -> String {
    let some = |all: &[&str], by: &str| {
        let all: Vec<&str> = all.iter().copied().filter(|s| !s.is_empty()).collect();
        all.join(by)
    };
    some(&[some(&facts, " - ").as_str(), about], "\n")
}

pub fn youtube(id: &str) -> Option<String> {
    let ok = id.len() == 11
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_');
    ok.then(|| format!("https://www.youtube.com/watch?v={id}"))
}

/// What the addon named `from` at `base` says of `entry`, and its videos: a channel's, the newest
/// first; a title's trailers, then its episodes, or the title itself, whose streams can be asked
/// for.
pub fn meta(body: &str, base: &str, from: &str, entry: &Entry) -> Result<Meta, String> {
    let v = json(body)?;
    let Some(m) = v.get("meta").filter(|m| m.is_object()) else {
        return Ok(Meta::default());
    };
    let mut trailers: Vec<Video> = Vec::new();
    for (key, id) in [("trailerStreams", "ytId"), ("trailers", "source")] {
        for t in list(m, key) {
            let Some(page) = youtube(&text(t, id)) else {
                continue;
            };
            if trailers.iter().all(|o| o.page.as_ref() != Some(&page)) {
                trailers.push(Video {
                    // i18n: Addons: a film's or series' trailer, in the list of its videos
                    title: format!(
                        "{}: {}",
                        crate::i18n::t("Trailer"),
                        crate::i18n::isolate(&entry.name)
                    ),
                    page: Some(page),
                    ..Video::default()
                });
            }
        }
    }
    let mut videos: Vec<Video> = list(m, "videos")
        .iter()
        .map(|x| video(x, base, from, entry))
        .filter(|x| !x.title.is_empty())
        .collect();
    if entry.kind == "channel" {
        videos.sort_by(|a, b| b.date.cmp(&a.date));
    }
    let hints = m.get("behaviorHints").unwrap_or(&Value::Null);
    let id = Some(text(hints, "defaultVideoId")).filter(|i| !i.is_empty());
    let many = match entry.kind.as_str() {
        "channel" | "series" => true,
        // A film or a series whose episodes were left out: MyAnimeList says which.
        "anime" => id.is_none(),
        _ => false,
    };
    if videos.is_empty() && !many {
        let mut whole = itself(entry);
        whole.id = id.unwrap_or(whole.id);
        videos.push(whole);
    }
    // A film is what is looked for; a series' trailers stand before its many episodes.
    if videos.len() == 1 {
        videos.append(&mut trailers);
    } else {
        trailers.append(&mut videos);
        videos = trailers;
    }
    Ok(Meta {
        about: about(m),
        videos,
        cast: cast(m),
        director: people(m, "director", &["directors", "director"]),
        runtime: text(m, "runtime"),
        genres: genres(m),
        rating: rating(m),
    })
}

/// What an anime's catalogue is browsed by: MyAnimeList's lists, then its genres and the addons'
/// `own`, sorted, each once.
pub fn anime_genres(own: &[String]) -> Vec<String> {
    let lists = MAL_LISTS.iter().map(|(name, ..)| (*name).to_owned());
    let mut all: Vec<String> = MAL_GENRES.iter().map(|(g, _)| (*g).to_owned()).collect();
    all.extend(own.iter().cloned());
    all.retain(|g| mal_list(g).is_none() && !g.eq_ignore_ascii_case(KIDS));
    all.sort_by_key(|g| g.to_lowercase());
    all.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
    lists.chain(all).collect()
}

/// What these genres are about, each once: some addons write how many there are of one, or its
/// order, after it ("Comedy (12)").
pub fn tags(genres: &[String]) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for tag in genres.iter().map(|g| tag_of(g)) {
        if !tag.is_empty() && !all.iter().any(|t| t.eq_ignore_ascii_case(tag)) {
            all.push(tag.to_owned());
        }
    }
    all
}

pub fn tag_of(genre: &str) -> &str {
    let bare = genre.strip_suffix(')').and_then(|g| g.rsplit_once(" ("));
    bare.map_or(genre, |(g, _)| g).trim()
}

/// The names of MyAnimeList's lists: its rankings, then its types.
pub fn anime_lists() -> impl Iterator<Item = &'static str> {
    let (types, rankings) = MAL_LISTS.split_at(5);
    rankings.iter().chain(types).map(|l| l.0)
}

fn mal_list(name: &str) -> Option<&'static (&'static str, &'static str, [u8; 3])> {
    MAL_LISTS.iter().find(|l| l.0.eq_ignore_ascii_case(name))
}

/// Where MyAnimeList lists the anime `search` finds that are of all of `chosen` (some of
/// [`anime_genres`]), after the first `skip`. None when it has no such list.
pub fn mal_url(chosen: &[&str], search: &str, skip: usize) -> Option<String> {
    let search = search.trim();
    if chosen.is_empty() && search.is_empty() {
        return None;
    }
    if let ([one], "") = (chosen, search)
        && let Some((_, ranking, [.., order])) = mal_list(one)
        && *order != NEWEST
    {
        return Some(format!("{MAL}/topanime.php?type={ranking}&limit={skip}"));
    }
    let [mut kind, mut status, mut order] = [0; 3];
    let mut genres = String::new();
    for g in chosen {
        if let Some((.., [k, s, o])) = mal_list(g) {
            // None is of two types, or both airing and upcoming.
            if (*k > 0 && kind > 0) || (*s > 0 && status > 0) {
                return None;
            }
            (kind, status) = (kind.max(*k), status.max(*s));
            order = if order == 0 { *o } else { order };
        } else {
            let mut all = MAL_GENRES.iter().chain(&MAL_TAGS);
            let (_, n) = all.find(|x| x.0.eq_ignore_ascii_case(g))?;
            genres.push_str(&format!("&genre%5B%5D={n}"));
        }
    }
    // Without those for adults alone (genre 12), which its rankings leave out too, and, but by
    // name, for children (15).
    if order == NEWEST {
        genres.push_str("&genre_ex%5B%5D=12");
    }
    if search.is_empty() {
        genres.push_str("&genre_ex%5B%5D=15");
    }
    // A search's best matches lead; the others' most watched.
    if order == 0 && search.is_empty() {
        order = 7;
    }
    let order = if order == 0 {
        String::new()
    } else {
        format!("&o={order}&w=1")
    };
    // The columns read: the score and when it began.
    Some(format!(
        "{MAL}/anime.php?cat=anime&q={}&type={kind}&status={status}{genres}{order}&show={skip}&c%5B%5D=c&c%5B%5D=d",
        enc(search)
    ))
}

/// What stands between `a` and the next `b`; empty when it isn't there.
fn between<'a>(s: &'a str, a: &str, b: &str) -> &'a str {
    let after = s.split_once(a).map_or("", |(_, after)| after);
    after.split_once(b).map_or("", |(said, _)| said)
}

/// The text of a piece of a page, on one line.
fn said(html: &str) -> String {
    use crate::search::{collapse, decode, strip_tags};
    collapse(&decode(&strip_tags(html)))
}

/// The whole of a picture MyAnimeList's page shows small; none for its question mark.
fn mal_picture(html: &str) -> Option<String> {
    let src = between(html, "data-src=\"", "\"");
    let src = src.split('?').next().unwrap_or_default();
    let whole = match src.split_once("/r/") {
        Some((host, sized)) => format!("{host}/{}", sized.split_once('/')?.1),
        None => src.to_owned(),
    };
    web(whole).filter(|u| !u.contains("questionmark") && !u.contains("/qm_"))
}

/// The number in a link to an anime's page.
fn mal_linked(html: &str) -> Option<u32> {
    between(html, "myanimelist.net/anime/", "/").parse().ok()
}

fn mal_rating(score: &str) -> String {
    match score.trim().parse::<f32>() {
        Ok(_) => format!("MAL {}", score.trim()),
        Err(_) => String::new(),
    }
}

/// The anime of a page of [`mal_url`]: a ranking's, or a search's, which with one result is that
/// one's own page.
pub fn mal_entries(page: &str) -> Vec<Entry> {
    let blank = |id: u32| Entry {
        id: format!("mal:{id}"),
        kind: "anime".to_owned(),
        name: String::new(),
        year: String::new(),
        genres: Vec::new(),
        rating: String::new(),
        cast: Vec::new(),
        about: String::new(),
        picture: None,
    };
    let address = crate::search::meta_content(page, "og:url").unwrap_or_default();
    if let Some(id) = mal_linked(&address) {
        let one = mal_info(page, &blank(id)).map(|(e, _)| e);
        return one.into_iter().collect();
    }
    let row = |row: &str| {
        let mut e = blank(mal_linked(row)?);
        let found = said(between(row, "<strong>", "</strong>"));
        let ranked = !row.contains("<strong>");
        e.picture = mal_picture(row);
        if ranked {
            let title = between(row, "anime_ranking_h3", "</h3>");
            // The rest of the heading's own tag stands first.
            e.name = said(title.split_once('>').map_or("", |(_, t)| t));
            e.rating = mal_rating(&said(&format!(
                "<{}",
                between(row, "score-label", "</span>")
            )));
            // "TV (28 eps)<br> Sep 2023 - Mar 2024<br> 1,000 members"
            let facts = between(row, "class=\"information", "</div>");
            let began = facts.split("<br>").nth(1).unwrap_or_default();
            let mut years = began.split(|c: char| !c.is_ascii_digit());
            e.year = years.find(|y| y.len() == 4).unwrap_or_default().to_owned();
        } else {
            e.name = found;
            let about = between(row, "class=\"pt4\">", "</div>");
            e.about = said(about.split("<a").next().unwrap_or_default());
            let mut cells = row.rsplit("<td").map(|c| said(&format!("<td{c}")));
            // "09-29-23"
            let began = cells.next().unwrap_or_default();
            let year = began.rsplit('-').next().unwrap_or_default();
            if year.len() == 2
                && let Ok(y) = year.parse::<u32>()
            {
                e.year = (y + if y > 50 { 1900 } else { 2000 }).to_string();
            }
            e.rating = mal_rating(&cells.next().unwrap_or_default());
        }
        Some(e).filter(|e| !e.name.is_empty())
    };
    page.split("<tr").skip(1).filter_map(row).collect()
}

/// Whether MyAnimeList knows it: an anime, or one by a number only anime have.
pub fn is_anime(e: &Entry) -> bool {
    e.kind == "anime" || is_anime_id(&e.id)
}

pub fn is_anime_id(id: &str) -> bool {
    ["mal:", "kitsu:", "anilist:", "anidb:"]
        .iter()
        .any(|p| id.starts_with(p))
}

/// MyAnimeList's number in `mal:52991`, or in an episode's `mal:52991:1`.
pub fn mal_id(id: &str) -> Option<u32> {
    id.strip_prefix("mal:")?.split(':').next()?.parse().ok()
}

/// The number of the video `video` by its entry's own `id`, when the addon that listed it gave
/// it Kitsu's: `mal:52991:1` for `kitsu:46474:1`.
pub fn own_number(id: &str, video: &str) -> Option<String> {
    let rest = video.strip_prefix("kitsu:")?;
    if !is_anime_id(id) || id.starts_with("kitsu:") {
        return None;
    }
    Some(match rest.split_once(':') {
        Some((_, episode)) => format!("{id}:{episode}"),
        None => id.to_owned(),
    })
}

/// Where MyAnimeList says which anime `name` may be.
pub fn mal_find_url(name: &str) -> String {
    // It answers nothing to a longer one.
    let name: String = name.trim().chars().take(100).collect();
    format!("{MAL}/search/prefix.json?type=anime&keyword={}", enc(&name))
}

/// The number of `e` in an answer to [`mal_find_url`]: of that very name, then of its year, then
/// the best match. One that isn't said to be an anime has to have that very name.
pub fn mal_found(body: &str, e: &Entry) -> Result<Option<u32>, String> {
    let v = json(body)?;
    let name = plain(&e.name);
    let all = list(&v, "categories").iter();
    let all = all.filter(|c| text(c, "type") == "anime");
    let like = |x: &&Value| {
        let year = text(x.get("payload").unwrap_or(&Value::Null), "start_year");
        let same_year = !year.is_empty() && e.year.starts_with(&year);
        // The least is the best, and the first of those.
        (plain(&text(x, "name")) != name, !same_year)
    };
    let all = all.flat_map(|c| list(c, "items"));
    let all = all.filter(|x| is_anime(e) || plain(&text(x, "name")) == name);
    let best = all.min_by_key(like);
    Ok(best.and_then(|x| text(x, "id").parse().ok()))
}

pub fn mal_page_url(id: u32) -> String {
    format!("{MAL}/anime/{id}")
}

/// Any word stands for the title in the address of a part of its page.
pub fn mal_cast_url(id: u32) -> String {
    format!("{MAL}/anime/{id}/_/characters")
}

/// What an anime's page on MyAnimeList says of `entry`: as a list has it, and all of it. The
/// episodes are numbered after the entry's own number, which its streams are asked by.
pub fn mal_info(page: &str, entry: &Entry) -> Result<(Entry, Meta), String> {
    let meta = |name: &str| crate::search::meta_content(page, name).unwrap_or_default();
    let name = meta("og:title");
    if name.is_empty() || !page.contains("Episodes:</span>") {
        return Err(crate::i18n::t("The addon's answer can't be read.").to_owned());
    }
    let fact = |label: &str| said(between(page, &format!("{label}:</span>"), "</div>"));
    let score = between(page, "itemprop=\"ratingValue\"", "</span>");
    let score = score.rsplit('>').next().unwrap_or_default();
    let about = between(page, "itemprop=\"description\">", "</p>");
    let about: Vec<String> = about
        .split("<br />")
        .map(said)
        .filter(|l| !l.is_empty())
        .collect();
    let genres = page.split("itemprop=\"genre\"").skip(1);
    let genres = genres.map(|g| said(&format!("<{}", g.split("</span>").next().unwrap_or(""))));
    let mut more = Entry {
        name,
        year: String::new(),
        genres: genres.filter(|g| !g.is_empty()).collect(),
        rating: mal_rating(score),
        about: about.join("\n"),
        picture: web(meta("og:image")),
        ..entry.clone()
    };
    let aired = fact("Aired");
    let mut years = aired.split(|c: char| !c.is_ascii_digit());
    more.year = years.find(|y| y.len() == 4).unwrap_or_default().to_owned();
    let count: u32 = fact("Episodes").parse().unwrap_or(0);
    let long = fact("Duration");
    let long = long.trim_end_matches(" per ep.").trim_end_matches('.');
    let long = if long == "Unknown" { "" } else { long };
    let runtime = match (count, long) {
        (2.., "") => format!("{count} x"),
        (2.., _) => format!("{count} x {long}"),
        _ => long.to_owned(),
    };
    let videos = if count > 1 {
        // An addon's number of a title in IMDb's numbers has its season.
        let season = if is_imdb(&entry.id) { "1:" } else { "" };
        (1..=count.min(5000))
            .map(|n| Video {
                id: format!("{}:{season}{n}", entry.id),
                // i18n: Addons: an episode whose title isn't known; {n} = its number
                title: crate::i18n::fmt(crate::i18n::t("Episode {n}"), &[("n", &n.to_string())]),
                ..Video::default()
            })
            .collect()
    } else {
        Vec::new()
    };
    let facts = [&more.year, &runtime, &more.genres.join(", "), &more.rating];
    let meta = Meta {
        about: lines(facts.map(String::as_str), &more.about),
        videos,
        runtime,
        genres: more.genres.clone(),
        rating: more.rating.clone(),
        ..Meta::default()
    };
    Ok((more, meta))
}

/// The voices on an anime's page of characters ([`mal_cast_url`]), the main characters' first:
/// the original's, not the dubs'.
pub fn mal_cast(page: &str) -> Vec<CastMember> {
    let mut main = Vec::new();
    let mut others = Vec::new();
    for character in page.split("js-anime-character-table").skip(1) {
        let (who, voices) = character
            .split_once("js-anime-character-va\"")
            .unwrap_or((character, ""));
        let of = voices.split("js-anime-character-va-lang").skip(1);
        let of = of.filter(|v| {
            let language = between(v, "js-anime-character-language", "</div>");
            language.trim_end().ends_with("Japanese")
        });
        let of = of.map(|v| {
            // "Ichinose, Kana"
            let link = between(v, "myanimelist.net/people/", "</a>");
            let name = said(link.split_once('>').map_or("", |(_, n)| n));
            let name = match name.split_once(", ") {
                Some((family, given)) => format!("{given} {family}"),
                None => name,
            };
            CastMember {
                name,
                photo: mal_picture(v),
            }
        });
        let leads = who.contains("Main&nbsp;");
        add_cast(if leads { &mut main } else { &mut others }, of);
    }
    add_cast(&mut main, others);
    main
}

/// An entry as its own one video: a film, a station, a song.
pub fn itself(e: &Entry) -> Video {
    Video {
        id: e.id.clone(),
        title: e.name.clone(),
        date: e.year.clone(),
        picture: e.picture.clone(),
        ..Video::default()
    }
}

fn video(x: &Value, base: &str, from: &str, entry: &Entry) -> Video {
    let id = text(x, "id");
    let of_channel = id
        .strip_prefix("yt_id:")
        .and_then(|rest| rest.rsplit(':').next())
        .and_then(youtube);
    let name = Some(text(x, "title")).filter(|t| !t.is_empty());
    let name = name.unwrap_or_else(|| text(x, "name"));
    let (s, e) = (text(x, "season"), text(x, "episode"));
    let title = if s.is_empty() || e.is_empty() {
        name
    } else {
        format!("{s}x{e:0>2}  {name}")
    };
    let given = list(x, "streams");
    let streams = crate::addonstreams::of_list(given, base, from, &entry.kind, &title).streams;
    let about = Some(text(x, "overview")).filter(|t| !t.is_empty());
    Video {
        title,
        date: text(x, "released").chars().take(10).collect(),
        about: about.unwrap_or_else(|| text(x, "description")),
        page: of_channel.or_else(|| youtube(&text(x, "ytId"))),
        picture: first_web(x, &["thumbnailHigh", "thumbnail"]),
        streams,
        id,
    }
}

/// When it came out, how long it is, its genres and its rating on a line, then its description.
fn about(m: &Value) -> String {
    lines(
        [
            &text(m, "releaseInfo"),
            &text(m, "runtime"),
            &genres(m).join(", "),
            &rating(m),
        ],
        &text(m, "description"),
    )
}

pub fn subtitles(body: &str, base: &str) -> Result<Vec<Subtitle>, String> {
    Ok(subtitle_list(list(&json(body)?, "subtitles"), base))
}

pub fn subtitle_list(all: &[Value], base: &str) -> Vec<Subtitle> {
    all.iter()
        .filter_map(|s| {
            let named = ["subtitleFileName", "movieReleaseName", "title", "id"]
                .iter()
                .map(|k| text(s, k))
                .find(|n| !n.is_empty());
            Some(Subtitle {
                url: reachable(&text(s, "url"), base)?,
                lang: text(s, "lang"),
                name: named.unwrap_or_default(),
                ..Subtitle::default()
            })
        })
        .collect()
}

/// The subtitles found, each once, by language, and in a language those named most like the
/// video's file `file` first; else in the order they came.
pub fn ranked_subtitles(found: &mut Vec<(Subtitle, String)>, file: &str) {
    let mut seen = std::collections::HashSet::new();
    found.retain(|(s, _)| seen.insert(s.url.clone()));
    let words = |s: &str| -> std::collections::HashSet<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let of_file = words(file);
    found.sort_by_cached_key(|(s, _)| {
        let alike = words(&s.name).intersection(&of_file).count();
        (language(&s.lang).to_owned(), std::cmp::Reverse(alike))
    });
}

/// `sub`, with where the others of its language in `all` are (best first, those on its own server
/// last: one that refuses it likely refuses them too). Not those `chosen` themselves.
/// shortcut: two chosen of one language that both fail get the same one, if anyone chooses so.
pub fn with_others(sub: &Subtitle, all: &[(Subtitle, String)], chosen: &[Subtitle]) -> Subtitle {
    let like = |s: &&Subtitle| language(&s.lang) == language(&sub.lang) && !chosen.contains(s);
    let mut others: Vec<_> = all.iter().map(|(s, _)| s).filter(like).collect();
    let own = crate::addonnet::host(&sub.url);
    others.sort_by_key(|s| crate::addonnet::host(&s.url) == own);
    Subtitle {
        others: others.into_iter().take(4).map(|s| s.url.clone()).collect(),
        ..sub.clone()
    }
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

/// A subtitle's file, its text UTF-8 whatever it came in.
pub fn read_subtitle(sub: &Subtitle, bytes: &[u8]) -> Result<mdm_tools::subtext::Subtitle, String> {
    mdm_tools::subtext::read(bytes, &sub.lang).ok_or_else(|| {
        // i18n: Addons: the subtitle's link gave a web page or nothing
        crate::i18n::t("The subtitle's link didn't give a subtitle.").to_owned()
    })
}

/// A subtitle's language as its file's name says it.
pub fn lang_tag(sub: &Subtitle) -> String {
    let lang = sub.lang.chars();
    let lang = lang.filter(|c| c.is_ascii_alphanumeric() || *c == '-');
    let lang: String = lang.take(12).collect();
    if lang.is_empty() {
        "sub".to_owned()
    } else {
        lang
    }
}

/// Saves a subtitle beside its video, named as it (`Film.eng.srt`), so players load it; never
/// over a file that is there.
pub fn save_subtitle(video: &Path, sub: &Subtitle, bytes: &[u8]) -> Result<PathBuf, String> {
    let read = read_subtitle(sub, bytes)?;
    let lang = lang_tag(sub);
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
        let to = video.with_file_name(format!("{stem}.{lang}{more}.{}", read.ext));
        let made = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&to);
        match made {
            Ok(mut f) => {
                std::io::Write::write_all(&mut f, read.text.as_bytes())
                    .map_err(|e| e.to_string())?;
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
    let mut all: Vec<Addon> = serde_json::from_slice(&body).unwrap_or_else(|e| {
        // Kept under another name: the next save would write over it.
        tracing::warn!("addons: the list can't be read, set aside: {e}");
        let _ = std::fs::rename(f, f.with_extension("json.corrupt"));
        Vec::new()
    });
    for a in &mut all {
        if a.private {
            a.url = crate::settings::sealed::open(&a.url);
        } else if looks_private(&a.url) {
            // Migrate previously saved configured/tokenized addons to private automatically.
            a.private = true;
        }
    }
    all.retain(|a| !a.url.is_empty());
    all
}

pub fn save(all: &[Addon]) -> Result<(), String> {
    // The window's tests save too: never over the list of whoever runs them.
    if cfg!(test) {
        return Ok(());
    }
    // i18n: MDM has no folder for its data
    let f = file().ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
    save_to(&f, all)
}

fn save_to(f: &Path, all: &[Addon]) -> Result<(), String> {
    let disk: Vec<Addon> = all
        .iter()
        .cloned()
        .map(|mut a| {
            if a.private {
                a.url = crate::settings::sealed::seal(&a.url);
            }
            a
        })
        .collect();
    write_to(f, &disk)
}

/// Writes `all` beside `f`, then in its place: never half of it.
fn write_to(f: &Path, all: &impl Serialize) -> Result<(), String> {
    let body = serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?;
    let new = f.with_extension("json.new");
    std::fs::write(&new, body).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&new, std::fs::Permissions::from_mode(0o600));
    }
    std::fs::rename(&new, f).map_err(|e| e.to_string())
}

/// What was played last of an entry: the Board's first row goes on from it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Watched {
    pub entry: Entry,
    /// The film or episode: its number, title, and page when it is played there.
    pub video: String,
    pub title: String,
    pub page: Option<String>,
    /// How far through a series' episodes it is (0 to 1). A film's isn't known: a player of its
    /// own plays it.
    pub part: Option<f32>,
}

/// Entries kept in [`Watched`]'s list.
const WATCHED: usize = 30;

/// `now` leads the list, which has each entry once.
pub fn watch(all: &mut Vec<Watched>, mut now: Watched) {
    now.entry.cast.clear();
    now.entry.about.clear();
    if let Some(at) = all.iter().position(|w| w.entry.id == now.entry.id) {
        let was = all.remove(at);
        now.part = now.part.or(was.part);
    }
    all.insert(0, now);
    all.truncate(WATCHED);
}

/// What a file of the data folder keeps; nothing when there is none or it can't be read.
fn kept<T: Default + serde::de::DeserializeOwned>(name: &str) -> T {
    if cfg!(test) {
        return T::default();
    }
    let body = mdm_ipc::data_dir().and_then(|d| std::fs::read(d.join(name)).ok());
    body.and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

fn keep(name: &str, what: &impl Serialize) {
    if cfg!(test) {
        return;
    }
    if let Some(Err(e)) = mdm_ipc::data_dir().map(|d| write_to(&d.join(name), what)) {
        tracing::warn!("addons: {name} isn't kept: {e}");
    }
}

const WATCHED_FILE: &str = "addons-watched.json";
const ROWS_FILE: &str = "addons-board.json";

/// The user's key of ThePornDB, sealed as a private addon's address is.
const KEY_FILE: &str = "addons-performers-key.json";

pub fn load_key() -> String {
    crate::settings::sealed::open(&kept::<String>(KEY_FILE))
}

pub fn save_key(key: &str) {
    keep(KEY_FILE, &crate::settings::sealed::seal(key));
}

pub fn load_watched() -> Vec<Watched> {
    kept(WATCHED_FILE)
}

pub fn save_watched(all: &[Watched]) {
    keep(WATCHED_FILE, &without_secrets(all));
}

/// A picture's address may hold what a private addon was configured with: it is asked for again.
fn without_secrets(all: &[Watched]) -> Vec<Watched> {
    let mut all = all.to_vec();
    for w in &mut all {
        w.entry.picture = w.entry.picture.take().filter(|url| !is_secret(url));
    }
    all
}

/// [`looks_private`] of a picture's address, whose file may have a long name.
fn is_secret(url: &str) -> bool {
    let named = |file: &str| {
        let end = file.rsplit('.').next().unwrap_or_default();
        let picture = ["jpg", "jpeg", "png", "webp", "gif", "avif"];
        !file.contains(['?', '=', '|', ':', '%']) && picture.contains(&&*end.to_ascii_lowercase())
    };
    let folder = url.rsplit_once('/').filter(|(_, file)| named(file));
    looks_private(folder.map_or(url, |(folder, _)| folder))
}

/// How the user laid out the Board's rows, by their names.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Rows {
    /// Those not in it come after it.
    pub order: Vec<String>,
    pub hidden: Vec<String>,
    pub added: Vec<Added>,
}

/// A row the user added: one genre of the list of the row of that name.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Added {
    pub row: String,
    pub genre: String,
}

impl Added {
    pub fn name(&self) -> String {
        format!("{}|{}", self.row, self.genre)
    }
}

impl Rows {
    pub fn load() -> Rows {
        kept::<Rows>(ROWS_FILE).renamed()
    }

    /// The row of what airs now keeps its place under its name of today.
    fn renamed(mut self) -> Rows {
        let of_old = "MyAnimeList|anime|Top Airing";
        let added = self.added.iter_mut().map(|a| &mut a.row);
        for name in self.order.iter_mut().chain(&mut self.hidden).chain(added) {
            if let Some(genre) = name.strip_prefix(of_old) {
                *name = format!("MyAnimeList|anime|{AIRING}{genre}");
            }
        }
        self
    }

    pub fn save(&self) {
        keep(ROWS_FILE, self);
    }

    pub fn place(&self, name: &str) -> usize {
        let at = self.order.iter().position(|o| o == name);
        at.unwrap_or(usize::MAX)
    }

    /// Puts `name` before `to`, or after it. `all` are the rows there are now, as they stand:
    /// those of an addon turned off keep their places too.
    pub fn shift(&mut self, all: &[String], name: &str, to: &str, after: bool) {
        for n in all {
            if !self.order.contains(n) {
                self.order.push(n.clone());
            }
        }
        if name == to || !self.order.iter().any(|o| o == to) {
            return;
        }
        self.order.retain(|o| o != name);
        let at = self.place(to) + usize::from(after);
        self.order.insert(at, name.to_owned());
    }
}

/// The torrent's hash in a film's magnet link ([`torrents`]), as MDM's list has it.
pub fn film_hash(magnet: &str) -> Option<String> {
    magnet.strip_prefix("magnet:")?;
    mdm_torrent::trackers::magnet_hash(magnet)
}

#[cfg(test)]
mod tests {
    use super::*;

    const YOUTUBE: &str = r#"{"id":"a","name":"YouTube","description":"d","resources":["catalog","meta"],"types":["channel"],
      "catalogs":[{"type":"channel","id":"top","extra":[{"name":"search","isRequired":false},{"name":"genre","options":["Music","News & Politics"]},{"name":"skip"}]},
      {"type":"channel","id":"videos","extra":[{"name":"search","isRequired":true}]},{"type":"x","id":"y","extra":[{"name":"odd","isRequired":true}]}]}"#;

    #[test]
    fn a_row_moved_leaves_the_others_as_they_were() {
        let name = |s: &str| s.to_owned();
        let mut rows = Rows {
            order: ["a", "off", "b"].map(name).to_vec(),
            ..Rows::default()
        };
        let now = ["a", "b", "new"].map(name);
        rows.shift(&now, "new", "a", false);
        assert_eq!(rows.order, ["new", "a", "off", "b"]);
        rows.shift(&now, "new", "b", true);
        assert_eq!(rows.order, ["a", "off", "b", "new"]);
        rows.shift(&now, "a", "a", true);
        rows.shift(&now, "a", "gone", true);
        assert_eq!(rows.order, ["a", "off", "b", "new"]);
        assert!(rows.place("other") > rows.place("new"));
    }

    #[test]
    fn an_actor_named_as_a_page_writes_it_is_there_once() {
        let of = |name: &str| CastMember {
            name: name.to_owned(),
            photo: None,
        };
        let mut all = Vec::new();
        add_cast(&mut all, ["Judith O&apos;Dea", "Judith O'Dea"].map(of));
        assert_eq!(all, [of("Judith O'Dea")]);
    }

    #[test]
    fn what_was_played_last_leads_and_is_there_once() {
        let of = |id: &str, part| Watched {
            entry: Entry {
                id: id.to_owned(),
                about: "long".to_owned(),
                picture: Some("https://p.example/1.jpg".to_owned()),
                ..Entry::default()
            },
            part,
            ..Watched::default()
        };
        let mut all = Vec::new();
        watch(&mut all, of("tt1", Some(0.5)));
        watch(&mut all, of("tt2", None));
        watch(&mut all, of("tt1", None));
        let ids: Vec<&str> = all.iter().map(|w| w.entry.id.as_str()).collect();
        assert_eq!(ids, ["tt1", "tt2"]);
        assert!(all[0].part == Some(0.5) && all[0].entry.about.is_empty());
        for n in 0..40 {
            watch(&mut all, of(&format!("x{n}"), None));
        }
        assert_eq!((all.len(), all[0].entry.id.as_str()), (WATCHED, "x39"));
        let body = serde_json::to_string(&all).unwrap();
        assert_eq!(serde_json::from_str::<Vec<Watched>>(&body).unwrap(), all);
        // One of a later version, or with parts missing, is read as far as it goes.
        let some: Vec<Watched> = serde_json::from_str(r#"[{"entry":{"id":"a"},"new":1}]"#).unwrap();
        assert_eq!(some[0].entry.id, "a");
    }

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
        // Stremio Web install links carry the real addon URL in the fragment's addon= parameter.
        assert_eq!(
            link(
                "https://web.stremio.com/#/addons?addon=https%3A%2F%2Ftorrentio.strem.fun%2Frealdebrid%3DSECRET%2Fmanifest.json"
            ),
            a("https://torrentio.strem.fun/realdebrid=SECRET")
        );
        assert_eq!(
            link(
                "https://app.strem.io/#/addons?addon=https%3A%2F%2Fv3-cinemeta.strem.io%2Fmanifest.json"
            ),
            a("https://v3-cinemeta.strem.io")
        );
        assert!(link("https://web.stremio.com").is_err());
        assert!(link("https://web.stremio.com/#/addons").is_err());
        // Private addons with query tokens and local/LAN HTTP servers.
        assert_eq!(
            link("https://private.example/manifest.json?token=SECRET"),
            a("https://private.example?token=SECRET")
        );
        assert_eq!(
            manifest_url("https://private.example?token=SECRET"),
            "https://private.example/manifest.json?token=SECRET"
        );
        assert_eq!(
            asked(
                "https://private.example?token=SECRET",
                "stream",
                "movie",
                "tt0133093",
                ""
            ),
            "https://private.example/stream/movie/tt0133093.json?token=SECRET"
        );
        assert_eq!(
            link("http://127.0.0.1:7000/manifest.json"),
            a("http://127.0.0.1:7000")
        );
        assert_eq!(
            link("http://192.168.1.50:7000/secret=1/manifest.json"),
            a("http://192.168.1.50:7000/secret=1")
        );
        assert_eq!(
            link("stremio://192.168.1.50:7000/manifest.json"),
            a("http://192.168.1.50:7000")
        );
        assert!(looks_private(
            "https://torrentio.strem.fun/realdebrid=SECRET"
        ));
        assert!(looks_private("https://private.example?token=SECRET"));
        assert!(!looks_private("https://v3-cinemeta.strem.io"));
        assert_eq!(
            redact_url("https://torrentio.strem.fun/realdebrid=SECRET/manifest.json"),
            "https://torrentio.strem.fun/••••"
        );
        assert_eq!(
            redact_url("https://private.example?token=SECRET"),
            "https://private.example?••••"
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
    fn direct_ids_are_recognized() {
        assert_eq!(
            parse_direct_id("tt0133093"),
            Some(("tt0133093".into(), None))
        );
        assert_eq!(
            parse_direct_id("tt0903747:1:2"),
            Some(("tt0903747:1:2".into(), Some("series")))
        );
        assert_eq!(parse_direct_id("The Matrix"), None);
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
        assert!(y.catalogs[1].search_only && y.gives("meta") && !y.gives("subtitles"));
        assert_eq!((y.id.as_str(), y.about.as_str()), ("a", "d"));
    }

    /// Each is asked only for what it says it has: its types and its numbers, a resource's own
    /// before the addon's.
    #[test]
    fn an_addon_is_asked_only_for_what_it_has() {
        let s = r#"{"name":"S","version":"1.2.3","types":["movie","series"],"idPrefixes":["tt"],
          "resources":["stream",{"name":"subtitles","types":["movie"],"idPrefixes":["kitsu:"]}]}"#;
        let mut s = read("https://s.example", s).unwrap();
        assert_eq!(s.version, "1.2.3");
        for (what, kind, id, has) in [
            ("stream", "movie", "tt1", true),
            ("stream", "series", "tt1:1:2", true),
            ("stream", "channel", "tt1", false),
            ("stream", "movie", "yt_id:x", false),
            ("subtitles", "movie", "kitsu:1", true),
            ("subtitles", "movie", "tt1", false),
            ("subtitles", "series", "kitsu:1", false),
            ("meta", "movie", "tt1", false),
        ] {
            assert_eq!(s.has(what, kind, id), has, "{what} {kind} {id}");
        }
        s.off = true;
        assert!(!s.has("stream", "movie", "tt1") && !s.gives("stream"));
        let any = read(
            "https://s.example",
            r#"{"name":"S","resources":["stream"]}"#,
        )
        .unwrap();
        assert!(any.has("stream", "tv", "x"), "one that doesn't say has any");
    }

    #[test]
    fn what_is_no_addon_or_has_nothing_is_refused() {
        let nothing = r#"{"name":"T","resources":["addon_catalog"],"catalogs":[]}"#;
        let why = read("https://t.example", nothing).unwrap_err();
        assert!(why.contains("no catalogues"), "{why}");
        for bad in ["<html>", "{}", "[]", r#"{"name":"#] {
            assert!(read("https://t.example", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_films_torrent_is_known_by_its_hash() {
        let hash = "5D640678eae57c72c0d096904fd7d7405ece6653";
        let link = format!("magnet:?xt=urn:btih:{hash}&dn=One%20Week");
        assert_eq!(film_hash(&link), Some(hash.to_ascii_lowercase()));
        assert_eq!(film_hash("https://www.youtube.com/watch?v=x"), None);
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
        let old = r#"{"name":"O","catalogs":[{"type":"movie","id":"g","genres":["Drama","War"],"extraSupported":["genre","skip"],"extraRequired":["genre"]}]}"#;
        let old = read("https://o.example", old).unwrap();
        assert_eq!(
            catalog_url("https://o.example", &old.catalogs[0], "", "", 0),
            "https://o.example/catalog/movie/g/genre=Drama.json",
            "one that needs a genre gets its first"
        );
        assert_eq!(
            asked("https://s.example", "stream", "series", "tt1:1:2", ""),
            "https://s.example/stream/series/tt1%3A1%3A2.json"
        );
        let extra = subtitle_extra("A & B.mkv", Some(7), "00ff");
        assert_eq!(
            asked("https://s.example", "subtitles", "movie", "tt1", &extra),
            "https://s.example/subtitles/movie/tt1/videoHash=00ff&videoSize=7&filename=A%20%26%20B.mkv.json"
        );
        assert_eq!(subtitle_extra("", None, ""), "");
    }

    fn entry(kind: &str) -> Entry {
        Entry {
            id: "tt1".into(),
            kind: kind.into(),
            name: "N".into(),
            year: "2020".into(),
            genres: Vec::new(),
            rating: String::new(),
            cast: Vec::new(),
            about: String::new(),
            picture: None,
        }
    }

    #[test]
    fn an_entry_says_its_genres_and_rating() {
        let all = entries(
            r#"{"metas":[
          {"id":"1","type":"movie","name":"A","releaseInfo":"1999","genres":["Action"," Sci-Fi",""],"genre":["X"],"imdbRating":"8.7","description":"Long."},
          {"id":"2","type":"movie","name":"B","genre":["Drama"],"imdbRating":7.5},
          {"id":"3","type":"movie","name":"C","genres":[],"genre":"Comedy, Family,"},
          {"id":"4","type":"movie","name":"D","imdbRating":""}]}"#,
        )
        .unwrap();
        let of = |n: usize| (all[n].genres.join("|"), all[n].rating.as_str());
        assert_eq!(of(0), ("Action|Sci-Fi".into(), "IMDb 8.7"));
        assert_eq!(of(1), ("Drama".into(), "IMDb 7.5"));
        assert_eq!(of(2), ("Comedy|Family".into(), ""));
        assert_eq!(of(3), (String::new(), ""));
        assert_eq!(all[0].said(), "1999 - Action, Sci-Fi - IMDb 8.7\nLong.");
        assert_eq!(
            (all[1].said(), all[3].said()),
            ("Drama - IMDb 7.5".into(), String::new())
        );
        assert!(all[0].is_of("sci-fi") && !all[0].is_of("Drama"));
        let one = entry_of(r#"{"meta":{"id":"1","genres":["War"]}}"#).unwrap();
        assert!(one.is_of("War") && entry_of(r#"{"meta":null}"#).unwrap().id.is_empty());
    }

    /// An actor's photo comes from any of the places addons put it in, each actor once.
    #[test]
    fn actors_come_with_their_photos() {
        let of = |body: &str| {
            let m = meta(body, "https://m.example", "M", &entry("movie")).unwrap();
            let said = |c: CastMember| format!("{}={}", c.name, c.photo.unwrap_or_default());
            m.cast.into_iter().map(said).collect::<Vec<_>>().join(" ")
        };
        assert_eq!(
            of(
                r#"{"meta":{"cast":["A","B"],"app_extras":{"cast":[{"name":"b","photo":"https://p.example/b.jpg"},{"name":"C","photo":null},{"photo":"https://p.example/x.jpg"}]}}}"#
            ),
            "A= B=https://p.example/b.jpg C="
        );
        assert_eq!(
            of(
                r#"{"meta":{"cast":[{"name":"A","image":"https://p.example/a.jpg"},{"name":"B","thumbnail":"file:///c:/b.jpg"}]}}"#
            ),
            "A=https://p.example/a.jpg B="
        );
        assert_eq!(
            of(
                r#"{"meta":{"credits_cast":[{"name":"A","profile_path":"/a.jpg"},{"name":"B","profile_path":null}]}}"#
            ),
            "A=https://image.tmdb.org/t/p/w185/a.jpg B="
        );
    }

    /// Nobody is left out, whichever places name them, and each is there once.
    #[test]
    fn the_whole_cast_is_named() {
        let body = r#"{"meta":{"cast":["A","B","C"],
            "app_extras":{"cast":[{"name":"D","photo":"https://p.example/d.jpg"},{"name":"a"}]},
            "credits_cast":[{"name":"E"},{"name":"c","profile_path":"/c.jpg"}],
            "links":[{"name":"F","category":"Cast"},{"name":"b","category":"cast"},{"name":"G","category":"Actors"},{"name":"X","category":"Genres"}]}}"#;
        let m = meta(body, "https://m.example", "M", &entry("movie")).unwrap();
        let all: Vec<&str> = m.cast.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(all, ["A", "B", "C", "D", "E", "F", "G"]);
        let c = m.cast[2].photo.as_deref();
        assert_eq!(c, Some("https://image.tmdb.org/t/p/w185/c.jpg"));
        assert_eq!(entry_of(body).unwrap().cast.len(), 7);
    }

    #[test]
    fn wikidata_names_the_best_known_first() {
        let body = r#"{"results":{"bindings":[
            {"nameLabel":{"value":"Few"},"known":{"value":"9"}},
            {"nameLabel":{"value":"Q12"},"known":{"value":"50"}},
            {"nameLabel":{"value":"Many"},"known":{"value":"80"},"photo":{"value":"http://commons.wikimedia.org/wiki/Special:FilePath/M%20N.jpg"}}]}}"#;
        let all = cast_of(body).unwrap();
        let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Many", "Few"]);
        assert_eq!(
            all[0].photo.as_deref(),
            Some("https://commons.wikimedia.org/wiki/Special:FilePath/M%20N.jpg?width=250")
        );
        assert!(cast_of("{}").unwrap().is_empty() && cast_of("<html>").is_err());
        // An addon's own number never gets into the question.
        assert!(cast_url("tt0111161").unwrap().contains("tt0111161"));
        for id in ["tt", "tt1\" }", "tt1:2", "kitsu:1"] {
            assert!(cast_url(id).is_none() && poster_url(id).is_none(), "{id}");
        }
    }

    #[test]
    fn a_missing_poster_gives_way_to_the_other_pictures() {
        let of = |more: &str| {
            let body = format!(r#"{{"meta":{{"id":"1"{more}}}}}"#);
            entry_of(&body).unwrap().picture.unwrap_or_default()
        };
        let (p, t, b) = (
            r#","poster":"https://p.example/p""#,
            r#","thumbnail":"https://p.example/t""#,
            r#","background":"https://p.example/b""#,
        );
        assert_eq!(of(&format!("{b}{t}{p}")), "https://p.example/p");
        assert_eq!(of(&format!(r#","poster":""{b}{t}"#)), "https://p.example/t");
        assert_eq!(of(&format!(r#","poster":null{b}"#)), "https://p.example/b");
        assert_eq!(of(""), "");
    }

    /// A search finds others too: only the one of that name who acts is shown.
    #[test]
    fn a_photo_searched_for_is_of_that_very_actor() {
        let body = r#"{"query":{"pages":{
            "1":{"index":3,"title":"Ann Lee (actress)","description":"American actress","thumbnail":{"source":"https://p.example/3.jpg"}},
            "2":{"index":1,"title":"Ann B. Lee","description":"American actress","thumbnail":{"source":"https://p.example/1.jpg"}},
            "3":{"index":2,"title":"Ann Lee","description":"Founder","thumbnail":{"source":"https://p.example/2.jpg"}}}}}"#;
        let ann = photo_found(body, "ann lee");
        assert_eq!(ann.as_deref(), Some("https://p.example/3.jpg"));
        assert_eq!(photo_found(body, "Bob Lee"), None);
        assert_eq!(photo_found(r#"{"batchcomplete":""}"#, "Ann Lee"), None);
        assert!(person_search_url("Ann Lee").contains("Ann%20Lee%20actor"));
    }

    #[test]
    fn imdb_gives_a_titles_poster_and_an_actors_photo() {
        let body = r#"{"d":[{"id":"/guide/","l":"Ann Lee","i":{"imageUrl":"https://p.example/0._V1_.jpg"}},
            {"id":"nm1","l":"Ann B. Lee","i":{"imageUrl":"https://p.example/1._V1_.jpg"}},
            {"id":"nm2","l":"Ann Lee","i":{"imageUrl":"https://p.example/2._V1_.jpg"}},
            {"id":"tt3","l":"Ann Lee","i":{"imageUrl":"https://p.example/3.png"}},{"id":"nm4","l":"Bob"}]}"#;
        let of = |key: &str| imdb_picture(body, key);
        assert_eq!(of("ann lee").unwrap(), "https://p.example/2._V1_UX300.jpg");
        assert_eq!(of("tt3").unwrap(), "https://p.example/3.png");
        assert_eq!((of("Bob"), of("Cy"), of("tt4")), (None, None, None));
        assert!(imdb_url("Ann O'Lee ").ends_with("/x/ann%20o%27lee.json"));
    }

    #[test]
    fn a_title_says_who_is_in_it_and_who_made_it() {
        let of = |body: &str| meta(body, "https://m.example", "M", &entry("movie")).unwrap();
        let names = |m: &Meta| {
            let all: Vec<&str> = m.cast.iter().map(|c| c.name.as_str()).collect();
            all.join("|")
        };
        let m = of(
            r#"{"meta":{"cast":["A B"," C D","A B"],"director":"E F, G H","runtime":"142 min","genre":["Drama"],"imdbRating":"8.8"}}"#,
        );
        assert_eq!(
            (names(&m), m.director.join("|")),
            ("A B|C D".into(), "E F|G H".into())
        );
        assert_eq!(
            (m.runtime.as_str(), m.rating.as_str()),
            ("142 min", "IMDb 8.8")
        );
        assert_eq!(m.genres, ["Drama"]);
        let m = of(
            r#"{"meta":{"links":[{"name":"A B","category":"Cast"},{"name":"E F","category":"Directors"},{"name":"x","category":"share"}]}}"#,
        );
        assert_eq!(
            (names(&m), m.director.join("|")),
            ("A B".into(), "E F".into())
        );
        let m = of(r#"{"meta":{}}"#);
        assert!(m.cast.is_empty() && m.director.is_empty() && m.runtime.is_empty());
        let all = entries(
            r#"{"metas":[{"id":"1","type":"movie","name":"N","cast":["A B"]},{"id":"2","type":"movie","name":"O"}]}"#,
        )
        .unwrap();
        assert!(all[0].cast == ["A B"] && all[1].cast.is_empty());
    }

    #[test]
    fn a_channel_and_a_title_give_their_videos() {
        let of = |body: &str, kind: &str| {
            let m = meta(body, "https://m.example", "M", &entry(kind));
            m.expect("an answer")
        };
        let c = r#"{"meta":{"type":"channel","name":"C","videos":[
          {"id":"yt_id:UC1:aaaaaaaaaaa","title":"Old","released":"2020-01-02T00:00:00.000Z","thumbnail":"https://i.example/1.jpg"},
          {"id":"yt_id:UC1:bbbbbbbbbbb","title":"New","released":"2022-01-02T00:00:00.000Z"}]}}"#;
        let v = of(c, "channel").videos;
        assert_eq!(
            (v[0].title.as_str(), v[0].date.as_str()),
            ("New", "2022-01-02")
        );
        assert_eq!(
            v[0].page.as_deref(),
            Some("https://www.youtube.com/watch?v=bbbbbbbbbbb")
        );
        // A series: its trailer, then its episodes, each with its number and its own streams.
        let s = r#"{"meta":{"type":"series","name":"S","releaseInfo":"2011-2019","runtime":"60 min","genres":["Drama"],"imdbRating":"9.2","description":"Long.",
          "trailers":[{"source":"ccccccccccc"}],"trailerStreams":[{"ytId":"ccccccccccc"}],
          "videos":[{"id":"tt1:1:2","season":1,"episode":2,"name":"Two","overview":"O","streams":[{"infoHash":"00"},{"url":"https://f.example/x.mp4"}]}]}}"#;
        let m = of(s, "series");
        assert_eq!(m.about, "2011-2019 - 60 min - Drama - IMDb 9.2\nLong.");
        let two = m.videos.iter().find(|v| v.id == "tt1:1:2").unwrap();
        assert_eq!((two.title.as_str(), &two.page), ("1x02  Two", &None));
        assert_eq!((two.about.as_str(), two.streams.len()), ("O", 1));
        assert!(m.videos.iter().any(|v| v.page.is_some() && v.id.is_empty()));
        // A film is itself, by the number the addon plays it by.
        let f = r#"{"meta":{"behaviorHints":{"defaultVideoId":"tt9"}}}"#;
        let v = of(f, "movie").videos;
        assert_eq!((v[0].id.as_str(), v[0].title.as_str()), ("tt9", "N"));
        assert!(of(r#"{"meta":null}"#, "movie").videos.is_empty());
        assert!(meta("<html>", "https://m.example", "M", &entry("movie")).is_err());
    }

    /// The hash of the sites' own example: a file of zeros is its size.
    #[test]
    fn a_video_is_known_by_its_hash() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("v.mkv");
        std::fs::write(&f, [0u8; 1000]).unwrap();
        assert_eq!(video_hash(&f).unwrap(), None, "too small");
        let mut all = vec![0u8; 200_000];
        std::fs::write(&f, &all).unwrap();
        assert_eq!(
            video_hash(&f).unwrap(),
            Some(("0000000000030d40".into(), 200_000))
        );
        // One word of the start, one of the end; the middle isn't read.
        all[0] = 1;
        all[100_000] = 9;
        all[199_999] = 0xff;
        std::fs::write(&f, &all).unwrap();
        assert_eq!(video_hash(&f).unwrap().unwrap().0, "ff00000000030d41");
        assert!(video_hash(&dir.path().join("none")).is_err());
    }

    #[test]
    fn subtitles_like_the_file_come_first() {
        let sub = |url: &str, lang: &str, name: &str| {
            let s = Subtitle {
                url: url.into(),
                lang: lang.into(),
                name: name.into(),
                ..Subtitle::default()
            };
            (s, String::new())
        };
        let on = |host: &str, lang: &str| sub(&format!("https://{host}/{lang}"), lang, "");
        let found = [
            on("a.example", "eng"),
            on("a.example", "en"),
            on("b.example", "ara"),
        ];
        let found = [
            &found[..],
            &[on("c.example", "eng"), on("d.example", "eng")],
        ]
        .concat();
        let chosen = [found[0].0.clone(), found[4].0.clone()];
        let others = with_others(&chosen[0], &found, &chosen).others;
        assert_eq!(others, ["https://c.example/eng", "https://a.example/en"]);
        let mut all = vec![
            sub("1", "eng", "Film.2020.WEB"),
            sub("2", "eng", "Film.2020.BluRay-X"),
            sub("1", "eng", "again"),
            sub("3", "ara", "Film"),
        ];
        ranked_subtitles(&mut all, "Film.2020.1080p.BluRay-X.mkv");
        let urls: Vec<&str> = all.iter().map(|(s, _)| s.url.as_str()).collect();
        assert_eq!(urls, ["3", "2", "1"]);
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
        let mut subs = subtitles(s, "https://s.example").unwrap();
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
            name(
                save_subtitle(&video, &subs[0], b"WEBVTT\n\n00:01.000 --> 00:02.000\nHi\n")
                    .unwrap()
            ),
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
        // One saved by an earlier version is read; what it has comes with its manifest.
        let old = r#"[{"url":"https://y.example","name":"Y","subtitles":true,"left_out":false,"off":true}]"#;
        std::fs::write(&f, old).unwrap();
        let was = load_from(&f);
        assert!(was.len() == 1 && was[0].off && was[0].resources.is_empty());
        let all = vec![read("https://y.example", YOUTUBE).unwrap()];
        save_to(&f, &all).unwrap();
        save_to(&f, &all).unwrap();
        assert_eq!(load_from(&f), all);
        std::fs::write(&f, "[{").unwrap();
        assert!(load_from(&f).is_empty());
        assert!(f.with_extension("json.corrupt").exists());
    }

    #[test]
    fn anime_are_browsed_by_myanimelists_lists_and_genres() {
        let all = anime_genres(&["Mecha".into(), "action".into(), "tv".into()]);
        let lists = [
            "TV",
            "Movie",
            "OVA",
            "ONA",
            "Special",
            "Top Anime",
            AIRING,
            "Upcoming",
            "Most Popular",
            "Most Favorited",
        ];
        assert_eq!(all[..10], lists);
        assert_eq!(all[10..].len(), 19, "its 18 and the addon's own");
        assert_eq!((all[10].as_str(), all[21].as_str()), ("Action", "Mecha"));
        for g in ["Avant Garde", "Boys Love", "Slice of Life", "Suspense"] {
            assert!(all.iter().any(|x| x == g), "{g}");
        }
    }

    #[test]
    fn myanimelist_is_asked_for_what_is_chosen() {
        let url = |chosen: &[&str], search, skip| {
            let url = mal_url(chosen, search, skip)?;
            Some(url.strip_prefix(MAL).unwrap().to_owned())
        };
        let is = |s: &str| Some(s.to_owned());
        assert_eq!(
            url(&["Upcoming"], "", 50),
            is("/topanime.php?type=upcoming&limit=50")
        );
        assert_eq!(
            url(&[AIRING], "", 50),
            is(
                "/anime.php?cat=anime&q=&type=0&status=1&genre_ex%5B%5D=12&genre_ex%5B%5D=15&o=2&w=1&show=50&c%5B%5D=c&c%5B%5D=d"
            )
        );
        assert_eq!(
            url(&["TV", "Action", "drama"], "", 0),
            is(
                "/anime.php?cat=anime&q=&type=1&status=0&genre%5B%5D=1&genre%5B%5D=8&genre_ex%5B%5D=15&o=7&w=1&show=0&c%5B%5D=c&c%5B%5D=d"
            )
        );
        assert_eq!(
            url(&["Upcoming"], "a & b", 0),
            is(
                "/anime.php?cat=anime&q=a%20%26%20b&type=0&status=3&o=7&w=1&show=0&c%5B%5D=c&c%5B%5D=d"
            )
        );
        assert_eq!(
            url(&[], "abc", 0),
            is("/anime.php?cat=anime&q=abc&type=0&status=0&show=0&c%5B%5D=c&c%5B%5D=d")
        );
        for none in [
            &["TV", "Movie"][..],
            &["Nonsense"],
            &["Nonsense", "TV"],
            &[],
        ] {
            assert_eq!(url(none, "", 0), None, "{none:?}");
        }
    }

    /// As its page has it, cut to what is read.
    const PAGE: &str = r#"<meta property="og:title" content="Sousou no Frieren"><meta property="og:image" content="https://cdn.myanimelist.net/images/anime/1015/1.jpg"><meta property="og:url" content="https://myanimelist.net/anime/52991/Sousou_no_Frieren">
        <p itemprop="description">The hero&#039;s party&mdash;four of them.<br /> <br /> One is <i>old</i>.</p>
        <span class="dark_text">Episodes:</span> 28 </div><span class="dark_text">Aired:</span> Sep 29, 2023 to Mar 22, 2024 </div>
        <span itemprop="genre" style="display: none">Adventure</span><a>Adventure</a><span itemprop="genre" style="display: none">Drama</span>
        <span class="dark_text">Duration:</span> 24 min. per ep. </div>
        <span itemprop="ratingValue" class="score-label score-9">9.24</span></html>"#;

    #[test]
    fn an_animes_page_says_all_there_is_of_it() {
        let mut e = entry("anime");
        e.id = "kitsu:46474".into();
        let (more, m) = mal_info(PAGE, &e).unwrap();
        assert_eq!(more.id, "kitsu:46474", "its own number stays");
        assert_eq!(
            (more.name.as_str(), more.year.as_str()),
            ("Sousou no Frieren", "2023")
        );
        assert_eq!(
            (more.rating.as_str(), m.runtime.as_str()),
            ("MAL 9.24", "28 x 24 min")
        );
        assert_eq!(more.genres, ["Adventure", "Drama"]);
        assert_eq!(more.about, "The hero's party—four of them.\nOne is old.");
        assert_eq!(
            more.picture.unwrap(),
            "https://cdn.myanimelist.net/images/anime/1015/1.jpg"
        );
        assert_eq!(m.videos.len(), 28);
        assert_eq!(m.videos[27].id, "kitsu:46474:28");
        assert_eq!(m.videos[27].title, "Episode 28");
        e.id = "tt22248376".into();
        assert_eq!(mal_info(PAGE, &e).unwrap().1.videos[1].id, "tt22248376:1:2");
        // A film, not scored yet; and what is no anime's page.
        let film = PAGE.replace(" 28 <", " 1 <").replace("9.24", "N/A");
        let (more, m) = mal_info(&film, &e).unwrap();
        assert!(m.videos.is_empty() && more.rating.is_empty());
        assert_eq!(m.runtime, "24 min");
        assert!(mal_info("<html></html>", &e).is_err());
    }

    #[test]
    fn myanimelists_pages_list_anime() {
        let ranked = r#"<tr class="ranking-list"><td><a class="hoverinfo_trigger" href="https://myanimelist.net/anime/61469/Steel"><img alt="Anime: Steel" data-src="https://cdn.myanimelist.net/r/50x70/images/anime/1065/2.jpg?s=8c" /></a>
            <h3 class="fl-l fs14 fw-b anime_ranking_h3"><a href="https://myanimelist.net/anime/61469/Steel">Steel &amp; Ball</a></h3>
            <div class="information di-ib mt4"> ONA (1000 eps)<br> Mar 2026 - <br> 270,788 members </div>
            <span class="text on score-label score-8">8.98</span></td></tr>"#;
        let all = mal_entries(ranked);
        assert_eq!(all.len(), 1);
        let e = &all[0];
        assert_eq!((e.id.as_str(), e.kind.as_str()), ("mal:61469", "anime"));
        assert_eq!(e.said(), "2026 - MAL 8.98");
        assert_eq!(e.name, "Steel & Ball");
        let whole = "https://cdn.myanimelist.net/images/anime/1065/2.jpg";
        assert_eq!(e.picture.as_deref(), Some(whole));
        let row = |date: &str| {
            format!(
                r#"<table><tr><td>Title</td></tr><tr><td><a href="https://myanimelist.net/anime/5/A"><img data-src="https://cdn.myanimelist.net/images/qm_50.gif"></a></td>
                <td><strong>A</strong><div class="pt4">Long ago...<a href="x">read more.</a></div></td><td class="b" width="50"> 8.59 </td><td class="b"> {date} </td></tr></table>"#
            )
        };
        let e = &mal_entries(&row("07-12-23"))[0];
        assert_eq!((e.name.as_str(), e.picture.as_ref()), ("A", None));
        assert_eq!(e.said(), "2023 - MAL 8.59\nLong ago...");
        assert_eq!(mal_entries(&row("??-??-98"))[0].year, "1998");
        assert_eq!(mal_entries(&row("-"))[0].year, "");
        // Its own page, for a search that finds one.
        let one = mal_entries(PAGE);
        assert_eq!((one.len(), one[0].id.as_str()), (1, "mal:52991"));
        assert!(mal_entries("<html></html>").is_empty());
    }

    #[test]
    fn an_animes_voices_have_their_photos_main_ones_first() {
        let voice = |name: &str, language: &str, photo: &str| {
            format!(
                r#"<tr class="js-anime-character-va-lang"><a href="https://myanimelist.net/people/1/x">{name}</a><div class="spaceit_pad js-anime-character-language" style="color: #787878;">
                  {language}
                </div><img data-src="https://cdn.myanimelist.net/r/42x62/images/{photo}?s=1"></tr>"#
            )
        };
        let one = |role: &str, voices: String| {
            format!(
                r#"<table class="js-anime-character-table"><img data-src="https://cdn.myanimelist.net/r/42x62/images/characters/1.jpg"><div> {role}&nbsp; </div><table class="js-anime-character-va">{voices}</table></table>"#
            )
        };
        let page = [
            one(
                "Supporting",
                voice("Okamoto, Nobuhiko", "Japanese", "questionmark_23.gif"),
            ),
            one(
                "Main",
                voice("Ichinose, Kana", "Japanese", "voiceactors/3/8.jpg")
                    + &voice("Harris, Jill", "English", "voiceactors/2/4.jpg"),
            ),
            one("Main", String::new()),
        ]
        .concat();
        let all = mal_cast(&page);
        let names: Vec<&str> = all.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Kana Ichinose", "Nobuhiko Okamoto"]);
        let photo = "https://cdn.myanimelist.net/images/voiceactors/3/8.jpg";
        assert_eq!(all[0].photo.as_deref(), Some(photo));
        assert_eq!(all[1].photo, None);
    }

    #[test]
    fn an_anime_is_found_by_its_name_then_its_year() {
        let body = r#"{"categories":[{"type":"anime","items":[
            {"id":2,"name":"Sousou no Frieren 2nd Season","payload":{"start_year":2026}},
            {"id":1,"name":"Sousou no Frieren","payload":{"start_year":2023}}]}]}"#;
        let found = |name: &str, year: &str| {
            let mut e = entry("anime");
            (e.name, e.year) = (name.into(), year.into());
            mal_found(body, &e).unwrap()
        };
        assert_eq!(found("Sousou no Frieren", ""), Some(1));
        assert_eq!(found("Frieren", "2023-2024"), Some(1));
        assert_eq!(found("Frieren", ""), Some(2));
        let none = mal_found(r#"{"categories":[]}"#, &entry("anime"));
        assert_eq!(none.unwrap(), None);
    }

    #[test]
    fn an_animes_own_number_is_kept_for_its_episodes() {
        let own = |id: &str, video: &str| own_number(id, video);
        assert_eq!(own("mal:5", "kitsu:9:3").as_deref(), Some("mal:5:3"));
        assert_eq!(own("anilist:5", "kitsu:9").as_deref(), Some("anilist:5"));
        for (id, video) in [
            ("kitsu:9", "kitsu:9:3"),
            ("tt1", "kitsu:9:3"),
            ("mal:5", "mal:5:3"),
        ] {
            assert_eq!(own(id, video), None);
        }
        assert_eq!(mal_id("mal:52991:1"), Some(52991));
        assert_eq!(mal_id("kitsu:1"), None);
    }

    #[test]
    fn a_performer_s_photo_is_of_that_very_name() {
        let body = r#"{"data":[{"name":"Ann Leeson","image":"https://p.example/x.jpg"},
            {"name":"Other","aliases":["ann lee"],"image":"https://p.example/b.jpg"},
            {"name":"Ann Lee","face":null,"image":"https://p.example/a.jpg"},
            {"name":"C","posters":[{"url":"https://p.example/c.jpg"}]}]}"#;
        let of = |name| performer_photo(body, name);
        assert_eq!(of("ann  lee").as_deref(), Some("https://p.example/a.jpg"));
        assert_eq!(of("Other").as_deref(), Some("https://p.example/b.jpg"));
        assert_eq!(of("C").as_deref(), Some("https://p.example/c.jpg"));
        assert_eq!(of("Ann"), None);
        assert_eq!(performer_photo("no", "Ann"), None);
        assert!(performer_url("A & B").ends_with("?q=A%20%26%20B"));
    }

    #[test]
    fn an_addon_for_adults_is_known() {
        let is = |more: &str| {
            let m = format!(r#"{{"name":"A","resources":["stream"],{more}}}"#);
            read("https://a.example", &m).unwrap().adult
        };
        assert!(is(r#""behaviorHints":{"adult":true}"#));
        assert!(is(r#""types":["porn"]"#));
        assert!(!is(r#""types":["movie"],"behaviorHints":{"adult":false}"#));
    }

    /// A picture's long file name is no secret; a private addon's settings aren't kept.
    #[test]
    fn a_watched_picture_is_kept_unless_it_holds_a_secret() {
        let kept = |url: &str| {
            let mut all = Vec::new();
            let entry = Entry {
                picture: Some(url.to_owned()),
                ..Entry::default()
            };
            watch(
                &mut all,
                Watched {
                    entry,
                    ..Watched::default()
                },
            );
            assert_eq!(all[0].entry.picture.as_deref(), Some(url));
            without_secrets(&all)[0].entry.picture.is_some()
        };
        assert!(kept(
            "https://p.example/2021/12/a-very-long-name-of-a-title-1.jpg"
        ));
        assert!(kept("https://p.example/1.jpg"));
        assert!(!kept("https://p.example/1.jpg?token=SECRET"));
        assert!(!kept("https://p.example/key=SECRET/1.jpg"));
        assert!(!kept(
            "https://p.example/eyJhbGciOiJIUzI1NiIsInR5cCI6/1.jpg"
        ));
        assert!(!kept("https://p.example/eyJhbGciOiJIUzI1NiIsInR5cCI6"));
    }

    #[test]
    fn one_not_said_to_be_an_anime_is_found_by_its_very_name() {
        let body = r#"{"categories":[{"type":"anime","items":[{"id":1,"name":"Some Title 2"},{"id":2,"name":"Some Title"}]}]}"#;
        let found = |kind: &str, name: &str| {
            let e = Entry {
                kind: kind.into(),
                name: name.into(),
                ..Entry::default()
            };
            mal_found(body, &e).unwrap()
        };
        assert_eq!(found("series", "Some title!"), Some(2));
        assert_eq!(found("series", "Some"), None);
        assert_eq!(found("anime", "Some"), Some(1));
    }

    /// Names alone are asked for, and nothing of a title can change the query.
    #[test]
    fn a_title_s_names_are_looked_for() {
        let asked = |title: &str| {
            let url = url::Url::parse(&named_url(title)?).unwrap();
            let query = url
                .query_pairs()
                .find(|(k, _)| k == "query")?
                .1
                .into_owned();
            Some(between(&query, "VALUES ?nameLabel { ", " }").to_owned())
        };
        let some = |s: &str| Some(s.to_owned());
        assert_eq!(asked("Ann Lee on holiday"), some(r#""Ann Lee"@en"#));
        assert_eq!(
            asked("ANN LEE, Bo O'Dea - at home 2"),
            some(r#""Ann Lee"@en "Bo O'Dea"@en"#)
        );
        assert_eq!(asked(r#"Ann" } Lee \\ {Bo"#), None);
        assert_eq!(asked("a quiet day"), None);
        let long: String = (0..60u8)
            .map(|n| {
                format!(
                    "A{} ",
                    char::from(b'a' + n % 26)
                        .to_string()
                        .repeat(1 + n as usize / 26)
                )
            })
            .collect();
        assert_eq!(asked(&long).unwrap().matches("@en").count(), 40);
    }

    #[test]
    fn an_addon_s_name_says_it_is_for_adults() {
        let is = |name: &str| {
            let m = format!(r#"{{"name":"{name}","resources":["stream"],"types":["movie"]}}"#);
            read("https://a.example", &m).unwrap().for_adults()
        };
        assert!(is("Some Porn") && is("XXX") && !is("Films"));
    }

    #[test]
    fn the_row_of_what_airs_now_keeps_its_place() {
        let was = r#"{"order":["a","MyAnimeList|anime|Top Airing","b"],"hidden":["MyAnimeList|anime|Top Airing|Action"],"added":[{"row":"MyAnimeList|anime|Top Airing","genre":"Action"}]}"#;
        let now = serde_json::from_str::<Rows>(was).unwrap().renamed();
        assert_eq!(now.order, ["a", "MyAnimeList|anime|Airing Now", "b"]);
        assert_eq!(now.hidden, [now.added[0].name()]);
        assert_eq!(now.added[0].row, now.order[1]);
    }

    #[test]
    fn tags_are_what_genres_are_about() {
        let all = ["Comedy (12)", "FFM", " comedy", "", "Slice of Life"].map(str::to_owned);
        assert_eq!(tags(&all), ["Comedy", "FFM", "Slice of Life"]);
        assert!(mal_url(&["isekai"], "", 0).unwrap().contains("=62&"));
        let own = ["Kids".to_owned(), "Mecha".to_owned()];
        assert!(!anime_genres(&own).iter().any(|g| g == "Kids"));
    }
}
