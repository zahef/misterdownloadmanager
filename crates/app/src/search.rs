//! Torrent search (beyond IDM): finding a magnet or a .torrent for something you want, from
//! sources the user names.
//!
//! MDM has no catalogue of its own and never will: an indexer is a service, not a download
//! manager. So a *provider* is a small JSON file — how to ask a site for a search and where in its
//! answer the name, size and torrent sit — and the app ships one that works out of the box
//! (Internet Archive's torrent collection) plus the format, so any other site can be added by
//! dropping a file in the data folder's `search` directory. Nothing is fetched until the user
//! searches, and every result is added by hand.
//!
//! ```json
//! {
//!   "name": "Internet Archive",
//!   "url": "https://archive.org/advancedsearch.php?q={query}&output=json",
//!   "results": "response.docs",
//!   "fields": {
//!     "name": "title",
//!     "size": "item_size",
//!     "date": "publicdate",
//!     "torrent": "https://archive.org/download/{identifier}/{identifier}_archive.torrent",
//!     "details": "https://archive.org/details/{identifier}"
//!   }
//! }
//! ```
//!
//! `url` gets `{query}`, URL-encoded. `results` and the `fields` are dotted paths into the answer
//! (`a.b.0.c` reads an array's first entry). `torrent`, `magnet` and `details` are templates over
//! the row's own keys: `{identifier}` is that row's `identifier`.
//!
//! An RSS/Atom answer can be searched too: `"results": "rss"` reads the feed's items through the
//! app's own feed parser, its `fields` then naming the item's `title`, `link`, `torrent`, `date`
//! and, when the feed gives one, `size`.

use std::path::PathBuf;

use serde::Deserialize;

/// How many results one provider may give (a search is a window, not an index).
pub const MAX_HITS: usize = 100;

/// How large an answer is read (a search's JSON is small; a runaway one isn't read whole).
pub const MAX_ANSWER: u64 = 8 * 1024 * 1024;

/// One source of torrents.
#[derive(Clone, Debug)]
pub struct Provider {
    /// Its file's name without `.json`, or the built-in's id.
    pub id: String,
    /// What the window calls it (the file's `name`, else its id).
    pub name: String,
    /// What its search asks.
    pub url: String,
    /// Where the results are in the answer: a dotted path, `rss` for a feed, `torznab`, or
    /// `page` for a site's own search page ([`parse_page`]).
    pub results: String,
    pub fields: Fields,
    /// A `page` source: what the addresses of its result pages contain (each is read for its
    /// magnet or .torrent link); empty, only the links on the search page itself are taken.
    pub follow: String,
}

/// A provider's name and what it answers: the file's own keys.
#[derive(Clone, Debug, Default)]
pub struct Fields {
    pub name: String,
    pub size: String,
    pub seeds: String,
    pub peers: String,
    pub date: String,
    pub magnet: String,
    pub torrent: String,
    pub details: String,
    /// The result's cover picture (a template over the row's keys, as `details`).
    pub cover: String,
}

impl Default for Provider {
    fn default() -> Self {
        Provider {
            id: String::new(),
            name: String::new(),
            url: String::new(),
            results: "results".into(),
            fields: Fields::default(),
            follow: String::new(),
        }
    }
}

/// A provider as its file writes it.
#[derive(Deserialize)]
struct File {
    name: Option<String>,
    url: String,
    #[serde(default)]
    results: Option<String>,
    #[serde(default)]
    fields: FileFields,
    #[serde(default)]
    follow: Option<String>,
}

#[derive(Deserialize, Default)]
struct FileFields {
    name: Option<String>,
    size: Option<String>,
    seeds: Option<String>,
    peers: Option<String>,
    date: Option<String>,
    magnet: Option<String>,
    torrent: Option<String>,
    details: Option<String>,
    cover: Option<String>,
}

/// One line of a search's answer, as the app shows and adds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hit {
    pub name: String,
    pub size: Option<u64>,
    pub seeds: Option<u32>,
    pub peers: Option<u32>,
    pub date: String,
    /// The magnet link, when the source gives one.
    pub magnet: Option<String>,
    /// A .torrent's address, when it gives that instead.
    pub torrent: Option<String>,
    /// The page it was found on, for the user to look at.
    pub details: Option<String>,
    /// The provider it came from (its name).
    pub source: String,
    /// Its cover picture's address (a film's poster, an album's cover), when the source gives one.
    pub cover: Option<String>,
}

impl Hit {
    /// What adding it hands the app: the magnet link, else the .torrent's address.
    pub fn link(&self) -> Option<&str> {
        self.magnet.as_deref().or(self.torrent.as_deref())
    }
}

/// Where a provider file goes: the data folder's `search` directory.
pub fn dir() -> Option<PathBuf> {
    mdm_ipc::data_dir().map(|d| d.join("search"))
}

/// The providers: the built-in one, then the user's files (a file named as the built-in is
/// skipped).
pub fn providers() -> Vec<Provider> {
    let mut out = builtins();
    let mut files: Vec<(String, PathBuf)> = dir()
        .and_then(|d| std::fs::read_dir(d).ok())
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let path = e.path();
            if path.extension()?.to_str()? != "json" {
                return None;
            }
            Some((path.file_stem()?.to_str()?.to_owned(), path))
        })
        .collect();
    files.sort();
    for (id, path) in files {
        if out.iter().any(|p| p.id == id) {
            continue;
        }
        match std::fs::read_to_string(&path)
            .map_err(|e| e.to_string())
            .and_then(|t| read(&id, &t))
        {
            Ok(p) => out.push(p),
            Err(e) => tracing::warn!("search: {}: {e}", path.display()),
        }
    }
    out
}

/// The sources unticked in the search window's "Search in:" (their ids), one per line of the
/// search folder's `off.txt`.
pub fn off() -> Vec<String> {
    dir().map(|d| off_in(&d)).unwrap_or_default()
}

/// Keeps the unticked sources for the next start.
pub fn set_off(ids: &[String]) -> Result<(), String> {
    set_off_in(&dir().ok_or("no data folder")?, ids)
}

fn off_in(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_to_string(dir.join("off.txt"))
        .unwrap_or_default()
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(str::to_owned)
        .collect()
}

fn set_off_in(dir: &std::path::Path, ids: &[String]) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let mut ids = ids.to_vec();
    ids.sort();
    std::fs::write(dir.join("off.txt"), ids.join("\n")).map_err(|e| e.to_string())
}

/// A source added in the search window: a Torznab indexer (Jackett, Prowlarr) or an RSS feed,
/// written as a provider file in [`dir`] (a new name when one is taken) and read back.
/// What a source added in the window answers with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SourceKind {
    /// A Torznab indexer (Jackett, Prowlarr).
    #[default]
    Torznab,
    /// An RSS feed of torrents.
    Rss,
    /// A site's own search page, read for its links ([`parse_page`]).
    Page,
}

pub fn save_source(
    name: &str,
    url: &str,
    kind: SourceKind,
    follow: &str,
) -> Result<Provider, String> {
    save_source_in(&dir().ok_or("no data folder")?, name, url, kind, follow)
}

/// Removes a source added in the window (its file); a built-in one can't be removed, only
/// unticked.
pub fn remove_source(id: &str) -> Result<(), String> {
    if builtins().iter().any(|b| b.id == id) {
        return Err("a built-in source can't be removed".into());
    }
    let dir = dir().ok_or("no data folder")?;
    std::fs::remove_file(dir.join(format!("{id}.json"))).map_err(|e| e.to_string())
}

fn save_source_in(
    dir: &std::path::Path,
    name: &str,
    url: &str,
    kind: SourceKind,
    follow: &str,
) -> Result<Provider, String> {
    let (name, url) = (name.trim(), url.trim());
    if name.is_empty() {
        // i18n: torrent search, adding a source: Save without a name
        return Err(crate::i18n::t("Give the source a name.").to_owned());
    }
    let web = url::Url::parse(&url.replace("{query}", "x").replace("{page}", "1"))
        .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.has_host());
    if !web || !url.contains("{query}") {
        // i18n: torrent search, adding a source: the address isn't usable; keep {query} as it is
        return Err(crate::i18n::t(
            "The search address must be a web address (http or https) with {query} in it.",
        )
        .to_owned());
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    let stem = stem.trim_matches('-');
    let stem = if stem.is_empty() { "source" } else { stem };
    let mut id = stem.to_owned();
    let mut n = 2;
    while dir.join(format!("{id}.json")).exists() || builtins().iter().any(|b| b.id == id) {
        id = format!("{stem}-{n}");
        n += 1;
    }
    let results = match kind {
        SourceKind::Torznab => "torznab",
        SourceKind::Rss => "rss",
        SourceKind::Page => "page",
    };
    let mut file = serde_json::json!({ "name": name, "url": url, "results": results });
    if kind == SourceKind::Page && !follow.trim().is_empty() {
        file["follow"] = serde_json::Value::String(follow.trim().to_owned());
    }
    let text = file.to_string();
    let source = read(&id, &text)?;
    std::fs::write(dir.join(format!("{id}.json")), text).map_err(|e| e.to_string())?;
    Ok(source)
}

/// A provider file's text read into a provider (the built-in ones call it with their own JSON).
fn read(id: &str, text: &str) -> Result<Provider, String> {
    let f: File = serde_json::from_str(text).map_err(|e| e.to_string())?;
    if f.url.trim().is_empty() {
        return Err("no url".into());
    }
    let mut p = Provider {
        follow: f.follow.clone().unwrap_or_default(),
        id: id.to_owned(),
        name: f.name.unwrap_or_else(|| id.to_owned()),
        url: f.url,
        results: f.results.unwrap_or_else(|| "results".into()),
        fields: Fields {
            name: f.fields.name.unwrap_or_default(),
            size: f.fields.size.unwrap_or_default(),
            seeds: f.fields.seeds.unwrap_or_default(),
            peers: f.fields.peers.unwrap_or_default(),
            date: f.fields.date.unwrap_or_default(),
            magnet: f.fields.magnet.unwrap_or_default(),
            torrent: f.fields.torrent.unwrap_or_default(),
            details: f.fields.details.unwrap_or_default(),
            cover: f.fields.cover.unwrap_or_default(),
        },
    };
    if p.fields.name.is_empty() {
        p.fields.name = "name".into();
    }
    Ok(p)
}

/// The provider that works without a file of the user's: Internet Archive's torrents (its items
/// carry a `.torrent` beside the files, which needs no tracker of ours).
pub fn builtins() -> Vec<Provider> {
    // Names are proper nouns (not translated); the ids name them in the window's settings.
    let archive = |id: &str, name: &str, media: &str| {
        read(
            id,
            &format!(
                r#"{{
                  "name": "{name}",
                  "url": "https://archive.org/advancedsearch.php?q=title%3A%28{{query}}%29+AND+mediatype%3A{media}&fl%5B%5D=identifier&fl%5B%5D=title&fl%5B%5D=item_size&fl%5B%5D=publicdate&rows=50&page=1&output=json",
                  "results": "response.docs",
                  "fields": {{
                    "name": "title",
                    "size": "item_size",
                    "date": "publicdate",
                    "torrent": "https://archive.org/download/{{identifier}}/{{identifier}}_archive.torrent",
                    "details": "https://archive.org/details/{{identifier}}",
                    "cover": "https://archive.org/services/img/{{identifier}}"
                  }}
                }}"#
            ),
        )
        .expect("a built-in provider parses")
    };
    // Titles only: the whole record (descriptions, tags) matched unrelated items.
    vec![
        archive("internet-archive", "Internet Archive — films", "movies"),
        archive(
            "internet-archive-audio",
            "Internet Archive — audio",
            "audio",
        ),
    ]
}

/// How many pages a source with `{page}` in its address is read (1, 2, 3...): the first page
/// that comes empty, fails or repeats the one before ends it sooner.
pub const MAX_PAGES: u32 = 5;

/// Whether the source's address names a page (`{page}`), to be read page after page.
pub fn paged(provider: &Provider) -> bool {
    provider.url.contains("{page}")
}

/// The address to ask for page `page` (from 1): [`query_url`] with `{page}` filled in.
pub fn page_url(provider: &Provider, query: &str, page: u32) -> String {
    query_url(provider, query).replace("{page}", &page.to_string())
}

/// The address to ask: the provider's `url` with `{query}` filled in.
pub fn query_url(provider: &Provider, query: &str) -> String {
    let q = percent_encoding::utf8_percent_encode(query.trim(), percent_encoding::NON_ALPHANUMERIC)
        .to_string();
    provider.url.replace("{query}", &q)
}

/// How many of a `page` source's result pages are read for their links, per search.
pub const FOLLOW_MAX: usize = 30;

/// Whether `provider` is a site's own search page ([`SourceKind::Page`]).
pub fn is_page(provider: &Provider) -> bool {
    provider.results.eq_ignore_ascii_case("page")
}

/// A site's search page read into hits (`at`: the address it was read from, for its relative
/// links): each magnet link and each `.torrent` link on it, named by its link's text (a magnet
/// without text by its `dn`); and, when the source names what its result pages' addresses
/// contain (`follow`), each such link, named by its text, with no torrent yet: its page is
/// read for one ([`page_link`]). A link once; at most [`MAX_HITS`].
pub fn parse_page(provider: &Provider, body: &str, at: &url::Url) -> Vec<Hit> {
    let follow = provider.follow.trim();
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for (href, text) in anchors(body) {
        let Ok(mut url) = at.join(&href) else {
            continue;
        };
        url.set_fragment(None);
        let hit = if url.scheme() == "magnet" {
            let name = if text.is_empty() {
                magnet_name(url.as_str())
            } else {
                text
            };
            Hit {
                name,
                magnet: Some(url.to_string()),
                ..Hit::default()
            }
        } else if !matches!(url.scheme(), "http" | "https") {
            continue;
        } else if url.path().to_ascii_lowercase().ends_with(".torrent") {
            let name = if text.is_empty() {
                url.path_segments()
                    .and_then(|mut s| s.next_back())
                    .unwrap_or_default()
                    .to_owned()
            } else {
                text
            };
            Hit {
                name,
                torrent: Some(url.to_string()),
                ..Hit::default()
            }
        } else if !follow.is_empty() && url.as_str().contains(follow) && url != *at {
            if text.is_empty() {
                continue;
            }
            Hit {
                name: text,
                details: Some(url.to_string()),
                ..Hit::default()
            }
        } else {
            continue;
        };
        let key = hit
            .link()
            .or(hit.details.as_deref())
            .unwrap_or_default()
            .to_owned();
        if hit.name.trim().is_empty() || !seen.insert(key) {
            continue;
        }
        out.push(Hit {
            source: provider.name.clone(),
            ..hit
        });
        if out.len() >= MAX_HITS {
            break;
        }
    }
    out
}

/// A result page's torrent: its first magnet link, else its first `.torrent` link, and its
/// picture (`og:image`), for [`parse_page`]'s hits that had none.
pub fn page_link(body: &str, at: &url::Url) -> (Option<String>, Option<String>, Option<String>) {
    let mut magnet = None;
    let mut torrent = None;
    for (href, _) in anchors(body) {
        let Ok(url) = at.join(&href) else { continue };
        if url.scheme() == "magnet" {
            magnet = Some(url.to_string());
            break;
        }
        if torrent.is_none()
            && matches!(url.scheme(), "http" | "https")
            && url.path().to_ascii_lowercase().ends_with(".torrent")
        {
            torrent = Some(url.to_string());
        }
    }
    let cover = meta_content(body, "og:image")
        .and_then(|c| at.join(&c).ok())
        .filter(|u| matches!(u.scheme(), "http" | "https"))
        .map(|u| u.to_string());
    let torrent = if magnet.is_some() { None } else { torrent };
    (magnet, torrent, cover)
}

/// A magnet link's name (`dn`), decoded; empty without one.
fn magnet_name(magnet: &str) -> String {
    url::Url::parse(magnet)
        .ok()
        .and_then(|u| {
            u.query_pairs()
                .find(|(k, _)| k == "dn")
                .map(|(_, v)| v.into_owned())
        })
        .unwrap_or_default()
}

/// Every `<a href>` of a page with its text (tags taken out, references decoded, white space
/// collapsed), in the page's order. Comments and scripts are skipped.
fn anchors(page: &str) -> Vec<(String, String)> {
    let lower = page.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(found) = lower[at..].find("<a") {
        let start = at + found;
        at = start + 2;
        // `<a` followed by white space: an anchor, not `<abbr>`, `<area>`, `<audio>`.
        if !lower[at..].starts_with(|c: char| c.is_ascii_whitespace()) {
            continue;
        }
        let Some(end) = lower[at..].find('>').map(|e| at + e) else {
            break;
        };
        let tag = &page[at..end];
        let close = lower[end..].find("</a").map_or(lower.len(), |c| end + c);
        at = close;
        let Some(href) = attribute(tag, "href") else {
            continue;
        };
        let text = collapse(&decode(&strip_tags(&page[end + 1..close])));
        out.push((decode(&href).trim().to_owned(), text));
    }
    out
}

/// The value of attribute `name` in a tag's inside (`href="…"`, `href='…'` or `href=…`).
pub fn attribute(tag: &str, name: &str) -> Option<String> {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name).map(|i| from + i) {
        from = i + name.len();
        let before_ok = i == 0 || lower.as_bytes()[i - 1].is_ascii_whitespace();
        let rest = lower[from..].trim_start();
        if !before_ok || !rest.starts_with('=') {
            continue;
        }
        let value_at = tag.len() - rest.len() + 1;
        let value = tag[value_at..].trim_start();
        return Some(match value.chars().next() {
            Some(q @ ('"' | '\'')) => value[1..].split(q).next().unwrap_or_default().to_owned(),
            _ => value
                .split(|c: char| c.is_ascii_whitespace() || c == '>')
                .next()
                .unwrap_or_default()
                .to_owned(),
        });
    }
    None
}

/// `<meta property="…" content="…">`'s content (or `name="…"`), the first one.
pub fn meta_content(page: &str, property: &str) -> Option<String> {
    let lower = page.to_ascii_lowercase();
    let mut at = 0;
    while let Some(i) = lower[at..].find("<meta").map(|i| at + i) {
        let end = lower[i..].find('>').map_or(lower.len(), |e| i + e);
        let tag = &page[i + 5..end];
        at = end;
        let named = attribute(tag, "property")
            .or_else(|| attribute(tag, "name"))
            .is_some_and(|v| v.eq_ignore_ascii_case(property));
        if named && let Some(c) = attribute(tag, "content") {
            return Some(decode(&c));
        }
    }
    None
}

pub fn strip_tags(s: &str) -> String {
    let mut out = String::new();
    let mut inside = false;
    for c in s.chars() {
        match c {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(c),
            _ => {}
        }
    }
    out
}

/// The character references a link's text and address carry.
pub fn decode(s: &str) -> String {
    if !s.contains('&') {
        return s.to_owned();
    }
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        // A reference is short: its `;` within a few characters (never cut inside one).
        let Some(end) = rest
            .char_indices()
            .take(12)
            .find(|(_, c)| *c == ';')
            .map(|(i, _)| i)
        else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let name = &rest[1..end];
        let ch = match name {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some(' '),
            "mdash" => Some('—'),
            "ndash" => Some('–'),
            "hellip" => Some('…'),
            "lsquo" => Some('‘'),
            "rsquo" => Some('’'),
            "ldquo" => Some('“'),
            "rdquo" => Some('”'),
            "eacute" => Some('é'),
            "auml" => Some('ä'),
            "ouml" => Some('ö'),
            "uuml" => Some('ü'),
            _ if name.starts_with("#x") || name.starts_with("#X") => {
                u32::from_str_radix(&name[2..], 16)
                    .ok()
                    .and_then(char::from_u32)
            }
            _ if name.starts_with('#') => name[1..].parse().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn collapse(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A search's answer read into hits, in the order the source gave them.
pub fn parse(provider: &Provider, body: &str) -> Result<Vec<Hit>, String> {
    // A site's own page for people (its search page, its home page): nothing a program reads.
    let head: String = body
        .trim_start()
        .chars()
        .take(512)
        .collect::<String>()
        .to_lowercase();
    if head.starts_with("<!doctype html") || head.starts_with("<html") || head.contains("<head>") {
        // i18n: torrent search: a source's address answered with a web page meant for people
        return Err(
            crate::i18n::t("this address gives a web page, not a Torznab or RSS feed").to_owned(),
        );
    }
    if provider.results.eq_ignore_ascii_case("rss") {
        return parse_feed(provider, body);
    }
    // A Torznab indexer (Jackett, Prowlarr, every indexer they hold): the `/api?t=search` answer,
    // which is RSS with the details search needs in `torznab:attr` elements.
    if provider.results.eq_ignore_ascii_case("torznab") {
        return parse_torznab(provider, body);
    }
    let answer: serde_json::Value =
        serde_json::from_str(body).map_err(|e| format!("not JSON: {e}"))?;
    let rows = path(&answer, &provider.results).ok_or_else(|| {
        // i18n: torrent search: the source's answer has no list where the provider says
        format!(
            "{}: {}",
            crate::i18n::t("the answer has no results where the provider says"),
            provider.results
        )
    })?;
    let rows = rows.as_array().ok_or("results is not a list")?;
    let mut out = Vec::new();
    for row in rows.iter().take(MAX_HITS) {
        let text = |key: &str| -> Option<String> {
            if key.is_empty() {
                return None;
            }
            path(row, key).and_then(|v| match v {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
        };
        let name = text(&provider.fields.name)
            .unwrap_or_default()
            .trim()
            .to_owned();
        if name.is_empty() {
            continue;
        }
        out.push(Hit {
            name,
            size: text(&provider.fields.size).and_then(|s| bytes(&s)),
            seeds: text(&provider.fields.seeds).and_then(|s| s.trim().parse().ok()),
            peers: text(&provider.fields.peers).and_then(|s| s.trim().parse().ok()),
            date: text(&provider.fields.date)
                .map(|d| d.chars().take(10).collect())
                .unwrap_or_default(),
            magnet: template(&provider.fields.magnet, row),
            torrent: template(&provider.fields.torrent, row),
            details: template(&provider.fields.details, row),
            cover: template(&provider.fields.cover, row),
            source: provider.name.clone(),
        });
    }
    Ok(out)
}

/// A Torznab answer (Jackett, Prowlarr): one `<item>` per result, its name in `<title>`, its
/// torrent in `<link>`/`<enclosure>`, and size, seeders, peers and a magnet in `torznab:attr`.
fn parse_torznab(provider: &Provider, body: &str) -> Result<Vec<Hit>, String> {
    let opts = roxmltree::ParsingOptions {
        allow_dtd: false,
        nodes_limit: 200_000,
    };
    let doc = roxmltree::Document::parse_with_options(body, opts).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    for item in doc.descendants().filter(|n| n.has_tag_name("item")) {
        let child = |name: &str| -> Option<String> {
            item.children()
                .find(|c| c.is_element() && c.tag_name().name().eq_ignore_ascii_case(name))
                .and_then(|c| c.text())
                .map(|t| t.trim().to_owned())
                .filter(|t| !t.is_empty())
        };
        let attr = |name: &str| -> Option<String> {
            item.children()
                .filter(|c| c.is_element() && c.tag_name().name() == "attr")
                .find(|c| c.attribute("name") == Some(name))
                .and_then(|c| c.attribute("value"))
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let Some(name) = child("title") else { continue };
        let link = child("link")
            .or_else(|| {
                item.children()
                    .find(|c| c.has_tag_name("enclosure"))
                    .and_then(|c| c.attribute("url"))
                    .map(str::to_owned)
            })
            .unwrap_or_default();
        let magnet =
            attr("magneturl").or_else(|| link.starts_with("magnet:").then(|| link.clone()));
        let torrent = (!link.is_empty() && !link.starts_with("magnet:"))
            .then(|| link.clone())
            .or_else(|| {
                item.children()
                    .find(|c| c.has_tag_name("enclosure"))
                    .and_then(|c| c.attribute("url"))
                    .map(str::to_owned)
                    .filter(|u| !u.starts_with("magnet:"))
            });
        if magnet.is_none() && torrent.is_none() {
            continue;
        }
        out.push(Hit {
            name,
            size: attr("size")
                .and_then(|v| v.parse().ok())
                .or_else(|| child("size").and_then(|v| bytes(&v))),
            seeds: attr("seeders").and_then(|v| v.parse().ok()),
            peers: attr("peers").and_then(|v| v.parse().ok()),
            date: child("pubDate")
                .map(|d| d.chars().take(16).collect())
                .unwrap_or_default(),
            magnet,
            torrent,
            details: child("comments").or_else(|| child("guid")),
            cover: attr("coverurl"),
            source: provider.name.clone(),
        });
        if out.len() >= MAX_HITS {
            break;
        }
    }
    Ok(out)
}

/// A feed's items read as hits: the item's title, its torrent (a magnet or a `.torrent`'s
/// address), its size and date.
fn parse_feed(provider: &Provider, body: &str) -> Result<Vec<Hit>, String> {
    let parsed = crate::rss::parse(body)?;
    Ok(parsed
        .articles
        .into_iter()
        .filter(|a| !a.torrent.is_empty())
        .map(|a| Hit {
            name: a.title.clone(),
            size: a.size,
            date: a.date.chars().take(10).collect(),
            magnet: a.torrent.starts_with("magnet:").then(|| a.torrent.clone()),
            torrent: (!a.torrent.starts_with("magnet:")).then(|| a.torrent.clone()),
            details: (!a.page.is_empty()).then_some(a.page),
            source: provider.name.clone(),
            ..Hit::default()
        })
        .take(MAX_HITS)
        .collect())
}

/// `a.b.0.c` into a value: an object's key, an array's index.
fn path<'a>(value: &'a serde_json::Value, path: &str) -> Option<&'a serde_json::Value> {
    let mut at = value;
    for part in path.split('.') {
        at = match at {
            serde_json::Value::Object(map) => map.get(part)?,
            serde_json::Value::Array(list) => list.get(part.parse::<usize>().ok()?)?,
            _ => return None,
        };
    }
    Some(at)
}

/// A template over a row's own keys: `…/{identifier}/…` with that row's `identifier`. Empty when
/// a key is missing, so a row with no torrent is a hit that can't be added rather than a wrong one.
fn template(template: &str, row: &serde_json::Value) -> Option<String> {
    let template = template.trim();
    if template.is_empty() {
        return None;
    }
    // No braces: it is the row's own key, and its value is taken as it is (a magnet link is not
    // a URL to be encoded part by part).
    if !template.contains('{') {
        return path(row, template)
            .and_then(|v| match v {
                serde_json::Value::String(s) => Some(s.clone()),
                serde_json::Value::Number(n) => Some(n.to_string()),
                _ => None,
            })
            .filter(|s| !s.is_empty());
    }
    // A template into a web address encodes what it fills in; into a magnet, it does not.
    let encode = template.starts_with("http://") || template.starts_with("https://");
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let Some(end) = rest[start..].find('}').map(|e| start + e) else {
            break;
        };
        out.push_str(&rest[..start]);
        let key = &rest[start + 1..end];
        let value = path(row, key).and_then(|v| match v {
            serde_json::Value::String(s) => Some(s.clone()),
            serde_json::Value::Number(n) => Some(n.to_string()),
            _ => None,
        });
        match value {
            Some(v) if !v.is_empty() => {
                if encode {
                    out.push_str(
                        &percent_encoding::utf8_percent_encode(
                            &v,
                            percent_encoding::NON_ALPHANUMERIC,
                        )
                        .to_string(),
                    );
                } else {
                    out.push_str(&v);
                }
            }
            _ => return None,
        }
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}

/// A size as a number of bytes: `12345`, `1.2 GB`, `340 MiB`.
fn bytes(text: &str) -> Option<u64> {
    let text = text.trim();
    if let Ok(n) = text.parse::<u64>() {
        return Some(n);
    }
    let mut parts = text.split_whitespace();
    let number: f64 = parts.next()?.replace(',', ".").parse().ok()?;
    let unit = parts.next().unwrap_or("B").to_ascii_lowercase();
    let mul = match unit.trim_end_matches('b').trim_end_matches('i') {
        "k" | "kib" => 1024.0,
        "m" | "mib" => 1024.0 * 1024.0,
        "g" | "gib" => 1024.0 * 1024.0 * 1024.0,
        "t" | "tib" => 1024.0 * 1024.0 * 1024.0 * 1024.0,
        _ => 1.0,
    };
    Some((number * mul) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_provider_reads_its_file() {
        let p = read(
            "example",
            r#"{"name":"Example","url":"https://x.test/s?q={query}","results":"data.hits",
                "fields":{"name":"title","size":"bytes","seeds":"seeders","magnet":"magnet"}}"#,
        )
        .unwrap();
        assert_eq!(p.id, "example");
        assert_eq!(p.results, "data.hits");
        assert_eq!(p.fields.name, "title");
    }

    /// A site's search page: its magnets and .torrent links by their text, its result pages
    /// (by what their addresses contain) to be read; a result page gives its magnet and
    /// picture.
    #[test]
    fn a_search_page_and_its_result_pages_are_read() {
        let at = url::Url::parse("https://site.test/search/ubuntu/1/").unwrap();
        let p = Provider {
            name: "Site".into(),
            results: "page".into(),
            follow: "/item/".into(),
            ..Provider::default()
        };
        let page = r#"<html><body>
          <a href="/item/1/ubuntu-iso/">Ubuntu &amp; friends <b>ISO</b></a>
          <a class=x href='/item/1/ubuntu-iso/'>again</a>
          <a href="/about/">About</a>
          <a href="magnet:?xt=urn:btih:abc&amp;dn=Debian+12">  </a>
          <a  href="https://cdn.site.test/files/fedora.torrent">Fedora</a>
          <abbr title="x">no</abbr><area href="/item/9/">no</area>
        </body></html>"#;
        let hits = parse_page(&p, page, &at);
        let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["Ubuntu & friends ISO", "Debian 12", "Fedora"]);
        assert_eq!(
            hits[0].details.as_deref(),
            Some("https://site.test/item/1/ubuntu-iso/")
        );
        assert!(hits[0].link().is_none());
        assert_eq!(
            hits[1].magnet.as_deref(),
            Some("magnet:?xt=urn:btih:abc&dn=Debian+12")
        );
        assert!(hits.iter().all(|h| h.source == "Site"));
        // Without `follow`: only what the search page links to itself.
        let bare = Provider {
            follow: String::new(),
            ..p.clone()
        };
        assert_eq!(parse_page(&bare, page, &at).len(), 2);

        let item = r#"<head><meta property="og:image" content="/img/cover.jpg"></head>
          <a href="/dl/x.torrent">Torrent</a><a href="magnet:?xt=urn:btih:def">Magnet</a>"#;
        let at = url::Url::parse("https://site.test/item/1/ubuntu-iso/").unwrap();
        let (magnet, torrent, cover) = page_link(item, &at);
        assert_eq!(magnet.as_deref(), Some("magnet:?xt=urn:btih:def"));
        assert_eq!(torrent, None, "a magnet wins over a .torrent");
        assert_eq!(cover.as_deref(), Some("https://site.test/img/cover.jpg"));
        let (magnet, torrent, _) = page_link(r#"<a href="/dl/x.torrent">t</a>"#, &at);
        assert_eq!(
            (magnet, torrent.as_deref()),
            (None, Some("https://site.test/dl/x.torrent"))
        );
    }

    /// References in text in any script decode without cutting a character.
    #[test]
    fn references_decode_in_any_script() {
        assert_eq!(decode("Привет &amp; мир &#1576;&x"), "Привет & мир ب&x");
        assert_eq!(decode("&日本語の題名"), "&日本語の題名");
    }

    /// A web page source is saved with what its result pages contain.
    #[test]
    fn a_web_page_source_keeps_its_result_links() {
        let dir = tempfile::tempdir().unwrap();
        let p = save_source_in(
            dir.path(),
            "My site",
            "https://site.test/search/{query}/{page}/",
            SourceKind::Page,
            " /item/ ",
        )
        .unwrap();
        assert!(is_page(&p));
        assert_eq!(p.follow, "/item/");
    }

    /// Unticked sources are kept and read back; a web page for people is said to be one.
    #[test]
    fn unticked_sources_are_kept_and_a_web_page_is_named() {
        let dir = tempfile::tempdir().unwrap();
        assert!(off_in(dir.path()).is_empty());
        set_off_in(dir.path(), &["b".into(), "a".into()]).unwrap();
        assert_eq!(off_in(dir.path()), ["a", "b"]);
        let p = Provider {
            results: "torznab".into(),
            ..Provider::default()
        };
        let page = "<!DOCTYPE html><html><head><title>Search</title></head><body></body></html>";
        assert!(parse(&p, page).unwrap_err().contains("web page"));
    }

    /// A source added in the window is written as a provider file and read back; a taken name
    /// gets a file of its own; an address without {query}, or not on the web, is refused.
    #[test]
    fn a_source_added_in_the_window_is_saved_and_read_back() {
        let dir = tempfile::tempdir().unwrap();
        let d = dir.path();
        let p = save_source_in(
            d,
            " My Indexer ",
            "https://idx.test/api?t=search&q={query}",
            SourceKind::Torznab,
            "",
        )
        .unwrap();
        assert_eq!(
            (p.name.as_str(), p.results.as_str()),
            ("My Indexer", "torznab")
        );
        let text = std::fs::read_to_string(d.join(format!("{}.json", p.id))).unwrap();
        assert_eq!(read(&p.id, &text).unwrap().url, p.url);
        let again = save_source_in(
            d,
            "My Indexer",
            "https://idx.test/rss?q={query}",
            SourceKind::Rss,
            "",
        )
        .unwrap();
        assert_ne!(again.id, p.id, "a taken name gets a new file");
        assert_eq!(again.results, "rss");
        assert!(save_source_in(d, "x", "https://idx.test/api", SourceKind::Torznab, "").is_err());
        assert!(save_source_in(d, "x", "ftp://idx.test/{query}", SourceKind::Torznab, "").is_err());
        assert!(
            save_source_in(d, " ", "https://idx.test/{query}", SourceKind::Torznab, "").is_err()
        );
    }

    #[test]
    fn the_query_is_encoded_into_the_address() {
        let p = Provider {
            url: "https://x.test/s?q={query}&n=20".into(),
            ..Provider::default()
        };
        let by_page = Provider {
            url: "https://x.test/search/{query}/{page}/".into(),
            ..Provider::default()
        };
        assert!(paged(&by_page) && !paged(&p));
        assert_eq!(
            page_url(&by_page, "a b", 2),
            "https://x.test/search/a%20b/2/"
        );
        let url = query_url(&p, "rick astley & friends");
        assert!(url.starts_with("https://x.test/s?q="));
        assert!(!url.contains(' '));
        assert!(url.ends_with("&n=20"));
    }

    #[test]
    fn a_json_answer_gives_hits_with_templated_links() {
        let p = read(
            "example",
            r#"{"url":"https://x.test/{query}","results":"data.hits",
                "fields":{"name":"title","size":"bytes","seeds":"seeders","date":"added",
                          "magnet":"magnet","torrent":"https://x.test/{id}.torrent",
                          "details":"https://x.test/item/{id}"}}"#,
        )
        .unwrap();
        let body = r#"{"data":{"hits":[
            {"title":"A film","bytes":"12345","seeders":12,"added":"2020-05-01T10:00:00Z","id":"abc","magnet":"magnet:?xt=urn:btih:abc"},
            {"title":"","bytes":"1","id":"skip"},
            {"title":"A disc","bytes":"1.2 GB","id":"def"}
        ]}}"#;
        let hits = parse(&p, body).unwrap();
        assert_eq!(hits.len(), 2, "the nameless row is skipped");
        assert_eq!(hits[0].name, "A film");
        assert_eq!(hits[0].size, Some(12345));
        assert_eq!(hits[0].seeds, Some(12));
        assert_eq!(hits[0].date, "2020-05-01");
        assert_eq!(hits[0].magnet.as_deref(), Some("magnet:?xt=urn:btih:abc"));
        assert_eq!(
            hits[0].torrent.as_deref(),
            Some("https://x.test/abc.torrent")
        );
        assert_eq!(hits[0].details.as_deref(), Some("https://x.test/item/abc"));
        assert_eq!(hits[0].link(), Some("magnet:?xt=urn:btih:abc"));
        // No magnet, a .torrent: that is what adding it hands the app.
        assert_eq!(hits[1].link(), Some("https://x.test/def.torrent"));
        assert!(hits[1].magnet.is_none());
    }

    #[test]
    fn a_row_without_its_key_gives_no_link_rather_than_a_wrong_one() {
        let p = read(
            "example",
            r#"{"url":"https://x.test/{query}","results":"hits",
                "fields":{"name":"title","torrent":"https://x.test/{missing}.torrent"}}"#,
        )
        .unwrap();
        let hits = parse(&p, r#"{"hits":[{"title":"No id here"}]}"#).unwrap();
        assert_eq!(hits.len(), 1);
        assert!(hits[0].torrent.is_none());
        assert!(hits[0].link().is_none());
    }

    #[test]
    fn sizes_read_as_bytes_or_as_text() {
        assert_eq!(bytes("12345"), Some(12345));
        assert_eq!(bytes("1.5 KB"), Some(1536));
        assert_eq!(bytes("2 GiB"), Some(2 * 1024 * 1024 * 1024));
        assert_eq!(bytes("340 MiB"), Some(340 * 1024 * 1024));
        assert_eq!(bytes("nonsense"), None);
    }

    #[test]
    fn a_torznab_answer_gives_hits_with_magnets_and_seeders() {
        let p = read(
            "jackett",
            r#"{"name":"Jackett","url":"http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab/api?apikey=KEY&t=search&q={query}","results":"torznab"}"#,
        )
        .unwrap();
        let body = r#"<?xml version="1.0" encoding="UTF-8"?>
            <rss xmlns:torznab="http://torznab.com/schemas/2015/feed"><channel>
              <item><title>Some.Thing.1080p</title><link>magnet:?xt=urn:btih:abc</link>
                <torznab:attr name="size" value="1234567890"/>
                <torznab:attr name="seeders" value="42"/>
                <torznab:attr name="peers" value="7"/>
                <pubDate>Mon, 09 Nov 2026 10:00:00 +0000</pubDate></item>
              <item><title>No link at all</title></item>
            </channel></rss>"#;
        let hits = parse(&p, body).unwrap();
        assert_eq!(hits.len(), 1, "the item with no torrent is skipped");
        assert_eq!(hits[0].name, "Some.Thing.1080p");
        assert_eq!(hits[0].size, Some(1234567890));
        assert_eq!(hits[0].seeds, Some(42));
        assert_eq!(hits[0].peers, Some(7));
        assert_eq!(hits[0].link(), Some("magnet:?xt=urn:btih:abc"));
    }

    #[test]
    fn the_built_in_provider_is_a_working_file() {
        let all = builtins();
        assert_eq!(all.len(), 2, "films and audio");
        assert!(all.iter().all(|p| p.name.contains("Internet Archive")));
        assert!(query_url(&all[0], "nights").contains("archive.org"));
    }
}
