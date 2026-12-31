//! The streams addons give for a video ([`crate::addons`]): what each one is, which come first,
//! and what of their names and descriptions is the picture's and the sound's.
//!
//! A stream is used when it is on the web (a file, HLS, DASH), a YouTube video, a torrent
//! (`infoHash`, with any trackers in `sources`), or a page to open.

use serde_json::Value;

use crate::addons::{self, Subtitle, enc, list, text, youtube};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One file, downloaded as any other.
    File,
    /// In pieces, HLS or DASH: Download video lists its qualities and sound tracks.
    Pieces,
    /// Its address doesn't say: Download video finds out.
    Unknown,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    Web(String, Kind),
    /// A video's page on YouTube.
    Video(String),
    /// A free film's magnet link.
    Torrent(String),
    /// A page the browser opens: nothing to download.
    Page(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    pub source: Source,
    /// The addon's name.
    pub from: String,
    /// The addon's words for it: its name, then what it says of it.
    pub name: String,
    pub about: String,
    /// The headers its server wants (`behaviorHints.proxyHeaders`).
    pub headers: Vec<(String, String)>,
    /// Its file's name, size and hash, when the addon says them: subtitles are matched by them.
    pub file: String,
    pub size: Option<u64>,
    pub hash: String,
    /// How many share it (a torrent), when the addon says.
    pub peers: Option<u32>,
    /// The picture's height; 0 when it isn't said.
    pub height: u32,
    /// The sound: `EAC3 5.1`, `MP3 320 kbps`.
    pub sound: String,
    pub sound_only: bool,
    pub subtitles: Vec<Subtitle>,
}

/// What an addon answered.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Answer {
    pub streams: Vec<Stream>,
    /// Torrents left out.
    pub left_out: usize,
}

const SOUND_FILES: [&str; 10] = [
    "mp3", "m4a", "m4b", "aac", "flac", "ogg", "opus", "wav", "wma", "oga",
];

/// Whether an entry of this type is sound (addons name their types freely).
pub fn is_sound(kind: &str) -> bool {
    let kind = kind.to_lowercase();
    ["music", "radio", "podcast", "audio", "song", "album"]
        .iter()
        .any(|k| kind.contains(k))
}

/// The streams in the answer of the addon `from` at `base`, for a video of type `kind` named
/// `title`.
pub fn read(body: &str, base: &str, from: &str, kind: &str, title: &str) -> Result<Answer, String> {
    let v = addons::json(body)?;
    Ok(of_list(list(&v, "streams"), base, from, kind, title))
}

pub fn of_list(all: &[Value], base: &str, from: &str, kind: &str, title: &str) -> Answer {
    let mut answer = Answer::default();
    for s in all {
        match one(s, base, from, kind, title) {
            Some(s) => answer.streams.push(s),
            None => answer.left_out += usize::from(s.get("infoHash").is_some()),
        }
    }
    answer
}

fn one(s: &Value, base: &str, from: &str, kind: &str, title: &str) -> Option<Stream> {
    let hints = s.get("behaviorHints").unwrap_or(&Value::Null);
    let file = text(hints, "filename");
    let source = source(s, base, title, &file)?;
    let about = Some(text(s, "description")).filter(|d| !d.is_empty());
    let about = about.unwrap_or_else(|| text(s, "title"));
    let name = text(s, "name");
    let said = format!("{name} {about} {file}").to_lowercase();
    let height = height(&said);
    let peers = peers_field(s, hints)
        .or_else(|| peers(&format!("{name} {about} {}", text(s, "title")).to_lowercase()));
    let by_name = matches!(&source, Source::Web(url, _)
        if extension(url).is_some_and(|e| SOUND_FILES.contains(&e.as_str())));
    Some(Stream {
        source,
        from: from.to_owned(),
        name,
        about,
        headers: headers(hints),
        file,
        size: hints
            .get("videoSize")
            .and_then(Value::as_u64)
            .or_else(|| size(&said)),
        hash: text(hints, "videoHash"),
        peers,
        height,
        sound: sound(&said),
        sound_only: by_name || (is_sound(kind) && height == 0),
        subtitles: addons::subtitle_list(list(s, "subtitles"), base),
    })
}

fn source(s: &Value, base: &str, title: &str, file: &str) -> Option<Source> {
    if let Some(url) = addons::reachable(&text(s, "url"), base) {
        let kind = kind_of(&url, file);
        return Some(Source::Web(url, kind));
    }
    if let Some(page) = youtube(&text(s, "ytId")) {
        return Some(Source::Video(page));
    }
    let hash = text(s, "infoHash");
    if !hash.is_empty() {
        let hex40 = hash.len() == 40 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        let base32 = hash.len() == 32
            && hash
                .bytes()
                .all(|b| matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'2'..=b'7'));
        return (hex40 || base32).then(|| {
            let dn = if !file.is_empty() { file } else { title };
            let mut magnet = format!(
                "magnet:?xt=urn:btih:{}&dn={}",
                hash.to_ascii_lowercase(),
                enc(dn)
            );
            for src in list(s, "sources") {
                let Some(tr) = src.as_str().and_then(|v| v.strip_prefix("tracker:")) else {
                    continue;
                };
                let tr = tr.trim();
                if let Ok(u) = url::Url::parse(tr)
                    && matches!(u.scheme(), "http" | "https" | "udp" | "ws" | "wss")
                {
                    magnet.push_str("&tr=");
                    magnet.push_str(&enc(tr));
                }
            }
            Source::Torrent(magnet)
        });
    }
    addons::reachable(&text(s, "externalUrl"), base).map(Source::Page)
}

fn extension(url: &str) -> Option<String> {
    let u = url::Url::parse(url).ok()?;
    let last = u.path_segments()?.next_back()?.to_owned();
    let (_, ext) = last.rsplit_once('.')?;
    Some(ext.to_ascii_lowercase())
}

fn kind_of(url: &str, file: &str) -> Kind {
    let ext = extension(url).unwrap_or_default();
    if matches!(ext.as_str(), "m3u8" | "m3u" | "mpd") {
        return Kind::Pieces;
    }
    // A proxy's address carries the stream's own (`/play?url=…/master.m3u8`).
    let low = url.to_ascii_lowercase();
    if low.contains(".m3u8") || low.contains(".mpd") {
        return Kind::Pieces;
    }
    let playable = |name: &str| crate::model::Category::playable(name);
    if playable(&format!("x.{ext}")) || playable(file) {
        return Kind::File;
    }
    Kind::Unknown
}

/// The headers to send, without those a download sets itself or that aren't headers at all.
fn headers(hints: &Value) -> Vec<(String, String)> {
    use reqwest::header::HeaderName;
    let given = hints
        .pointer("/proxyHeaders/request")
        .and_then(Value::as_object);
    let mut out: Vec<(String, String)> = given
        .into_iter()
        .flatten()
        .filter_map(|(name, v)| Some((name.trim().to_owned(), v.as_str()?.trim().to_owned())))
        .filter(|(name, v)| {
            let own = mdm_ipc::siterules::RESERVED_HEADERS
                .iter()
                .any(|r| r.eq_ignore_ascii_case(name));
            !own && !v.is_empty()
                && HeaderName::from_bytes(name.as_bytes()).is_ok()
                && mdm_engine::header_value(v).is_ok()
        })
        .collect();
    out.sort();
    out
}

/// The words of a stream's text, in small letters.
fn words(said: &str) -> impl Iterator<Item = &str> {
    said.split(|c: char| !(c.is_alphanumeric() || "+.-".contains(c)))
        .map(|w| w.trim_matches(['.', '-']))
        .filter(|w| !w.is_empty())
}

fn height(said: &str) -> u32 {
    // Names join their words with dots too: `film.2020.1080p.web`.
    said.split(|c: char| !c.is_alphanumeric())
        .find_map(|w| match w {
            "4k" | "uhd" => Some(2160),
            "8k" => Some(4320),
            _ => {
                let n = w.strip_suffix('p').or_else(|| w.strip_suffix('i'))?;
                n.parse().ok().filter(|n| (144..=4320).contains(n))
            }
        })
        .unwrap_or(0)
}

/// How many share it, in a field of the stream's own.
fn peers_field(s: &Value, hints: &Value) -> Option<u32> {
    let number = |v: &Value| {
        let n = v
            .as_u64()
            .or_else(|| v.as_str().and_then(|s| s.trim().parse().ok()))?;
        Some(u32::try_from(n).unwrap_or(u32::MAX))
    };
    [s, hints].iter().find_map(|of| {
        ["seeders", "seeds", "peers"]
            .iter()
            .find_map(|k| of.get(k).and_then(number))
    })
}

/// The same in its words: `👤 123`, `seeders: 123`, `s: 123`, `123 seeds`, `1,234 peers`. Those
/// who have all of it are taken before those who may have a part.
fn peers(said: &str) -> Option<u32> {
    let digit = |c: char| c.is_ascii_digit() || c == ',';
    let number = |s: &str| -> Option<u32> { s.replace(',', "").parse().ok() };
    let first = |s: &str| number(&s[..s.find(|c: char| !digit(c)).unwrap_or(s.len())]);
    // An icon may be followed by the mark that asks for its coloured form.
    let after = |s: &str| {
        first(s.trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ':' | '\u{fe0f}')))
    };
    let icon = ['👤', '👥']
        .iter()
        .find_map(|i| said.split_once(*i).and_then(|(_, rest)| after(rest)));
    let named = |name: &str| {
        said.match_indices(name).find_map(|(at, _)| {
            let (before, rest) = (&said[..at], &said[at + name.len()..]);
            let inside = |c: char| c.is_alphanumeric() || matches!(c, '\'' | '’');
            if before.ends_with(inside) || rest.starts_with(inside) {
                return None;
            }
            if let Some(n) = rest.trim_start().strip_prefix(':').and_then(after) {
                return Some(n);
            }
            let before = before.trim_end();
            let left = before.trim_end_matches(digit);
            // `s` alone counts only with its colon; `1.2k seeds`, `x264 seeds` say no number.
            (name != "s" && !left.ends_with(|c: char| c.is_alphanumeric() || c == '.'))
                .then(|| number(&before[left.len()..]))
                .flatten()
        })
    };
    icon.or_else(|| {
        ["seeders", "seeds", "seeder", "seed", "s", "peers", "peer"]
            .iter()
            .find_map(|name| named(name))
    })
}

/// `1.51 gb`, `700mb`.
fn size(said: &str) -> Option<u64> {
    [("gb", 30), ("gib", 30), ("mb", 20), ("mib", 20)]
        .iter()
        .find_map(|(unit, power)| {
            said.match_indices(unit).find_map(|(at, _)| {
                let after = said[at + unit.len()..].chars().next();
                if after.is_some_and(char::is_alphanumeric) {
                    return None;
                }
                let before = said[..at].trim_end();
                let from = before
                    .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
                    .map_or(0, |i| {
                        i + before[i..].chars().next().map_or(1, char::len_utf8)
                    });
                let n: f64 = before[from..].parse().ok()?;
                Some((n * f64::from(1u32 << power)) as u64)
            })
        })
}

fn sound(said: &str) -> String {
    const CODECS: [(&str, &str); 14] = [
        ("atmos", "Atmos"),
        ("truehd", "TrueHD"),
        ("dts-hd", "DTS-HD"),
        ("dts", "DTS"),
        ("eac3", "EAC3"),
        ("e-ac-3", "EAC3"),
        ("ddp", "EAC3"),
        ("dd+", "EAC3"),
        ("ac3", "AC3"),
        ("flac", "FLAC"),
        ("opus", "Opus"),
        ("aac", "AAC"),
        ("mp3", "MP3"),
        ("vorbis", "Vorbis"),
    ];
    let mut out: Vec<String> = Vec::new();
    // `ddp5.1`, `aac2.0`: the channels follow the codec's name.
    let bare = |w: &str| {
        let end = w.find(|c: char| c.is_ascii_digit()).unwrap_or(w.len());
        w[..end].trim_end_matches(['.', '-']).to_owned()
    };
    let split = said.split(|c: char| !(c.is_alphanumeric() || "+-".contains(c)));
    let all: Vec<&str> = split.collect();
    let codec = CODECS
        .iter()
        .find(|(k, _)| all.iter().any(|w| w == k || bare(w) == *k));
    out.extend(codec.map(|(_, name)| (*name).to_owned()));
    let channels = ["7.1", "5.1", "2.0"].iter().find(|c| {
        said.match_indices(*c).any(|(at, _)| {
            // Not the end of a size or a version: `15.1 gb`, `5.10`.
            let digit = |c: Option<char>| c.is_some_and(|c| c.is_ascii_digit());
            let rest = said[at + 3..].trim_start();
            !digit(said[..at].chars().next_back())
                && !digit(said[at + 3..].chars().next())
                && !["gb", "gib", "mb", "mib"]
                    .iter()
                    .any(|u| rest.starts_with(u))
        })
    });
    out.extend(channels.map(|c| (*c).to_owned()));
    out.extend(rate(said).map(|n| format!("{n} kbps")));
    out.join(" ")
}

/// `320 kbps`, `128kbps`.
fn rate(said: &str) -> Option<u32> {
    let all: Vec<&str> = words(said).collect();
    all.iter().enumerate().find_map(|(i, w)| {
        let n = w
            .strip_suffix("kbps")
            .or_else(|| w.strip_suffix("kbit/s"))?;
        let n = if n.is_empty() {
            all.get(i.checked_sub(1)?)?
        } else {
            n
        };
        n.parse().ok()
    })
}

/// Every addon's streams as one list, each stream once: the highest picture first (for sound, the
/// highest bitrate), then in the addons' own order, `given` being in it; pages to open last. A
/// torrent several addons have keeps the most peers any of them says.
pub fn ranked<'a>(given: impl Iterator<Item = &'a Stream>) -> Vec<Stream> {
    let mut out: Vec<Stream> = Vec::new();
    for s in given {
        match out.iter_mut().find(|o| same(&o.source, &s.source)) {
            Some(o) => o.peers = o.peers.max(s.peers),
            None => out.push(s.clone()),
        }
    }
    out.sort_by_key(|s| {
        let page = matches!(s.source, Source::Page(_));
        let rate = rate(&s.sound).unwrap_or(0);
        (page, std::cmp::Reverse((s.height, rate)))
    });
    out
}

/// What the list of streams is in the order of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StreamSort {
    /// As [`ranked`] gives them.
    #[default]
    Best,
    Peers,
    Size,
}

impl StreamSort {
    pub const ALL: [StreamSort; 3] = [Self::Best, Self::Peers, Self::Size];

    /// Puts streams already [`ranked`] in this order; equal ones stay as they were.
    pub fn sort(self, all: &mut [Stream]) {
        use std::cmp::Reverse;
        let (peers, size) = (
            |s: &Stream| s.peers.unwrap_or(0),
            |s: &Stream| s.size.unwrap_or(0),
        );
        match self {
            Self::Best => {}
            Self::Peers => all.sort_by_key(|s| Reverse((peers(s), s.height, size(s)))),
            Self::Size => all.sort_by_key(|s| Reverse((size(s), peers(s), s.height))),
        }
    }
}

fn same(a: &Source, b: &Source) -> bool {
    let bare = |u: &str| u.split('#').next().unwrap_or(u).to_owned();
    match (a, b) {
        (Source::Web(a, _), Source::Web(b, _)) => bare(a) == bare(b),
        (Source::Torrent(a), Source::Torrent(b)) => addons::film_hash(a) == addons::film_hash(b),
        _ => a == b,
    }
}

impl Stream {
    /// A torrent said to have 0 peers: it would most likely never start. One whose addon gives no
    /// number may well play.
    pub fn no_peers(&self) -> bool {
        matches!(self.source, Source::Torrent(_)) && self.peers == Some(0)
    }

    /// Its row: what it is, and what stands at the row's end.
    pub fn row(&self) -> (String, String) {
        let one_line = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let (name, about) = (one_line(&self.name), one_line(&self.about));
        let name = match (name.is_empty(), about.is_empty()) {
            (_, true) if !name.is_empty() => name,
            (true, false) => about,
            (false, false) => format!("{name} - {about}"),
            _ => self.file.clone(),
        };
        let mut end = Vec::new();
        if self.height > 0 {
            end.push(format!("{}p", self.height));
        }
        if self.sound_only && !self.sound.is_empty() {
            end.push(self.sound.clone());
        }
        // i18n: a number of peers (computers sharing a torrent), after where they came from
        let peers = |n: u32| crate::i18n::tn(n.into(), "{n} peer", "{n} peers");
        end.extend(self.peers.map(peers));
        end.extend(self.size.map(crate::model::size));
        end.push(self.from.clone());
        (name, end.join("  "))
    }

    /// The name of its file: the addon's, its address's, else `title` as the kind of file it is.
    pub fn file_name(&self, title: &str) -> String {
        let media = |n: &String| crate::model::Category::playable(n);
        let Source::Web(url, _) = &self.source else {
            return title.to_owned();
        };
        if let Some(name) = Some(self.file.clone()).filter(media) {
            return mdm_engine::naming::sanitize(&name);
        }
        let known = extension(url).filter(|e| media(&format!("x.{e}")));
        let ext = known.unwrap_or_else(|| if self.sound_only { "mp3" } else { "mp4" }.to_owned());
        mdm_engine::naming::sanitize(&format!("{title}.{ext}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read_one(json: &str) -> Stream {
        let body = format!(r#"{{"streams":[{json}]}}"#);
        let a = read(&body, "https://a.example", "A", "movie", "Film").unwrap();
        a.streams.into_iter().next().expect("a stream")
    }

    #[test]
    fn a_stream_is_what_its_address_says() {
        for (url, kind) in [
            ("https://f.example/a/Film.mp4?x=1", Kind::File),
            ("https://f.example/live/master.m3u8?t=1", Kind::Pieces),
            ("https://f.example/v/stream.mpd", Kind::Pieces),
            (
                "https://p.example/play?url=https%3A%2F%2Ff%2Fmaster.m3u8",
                Kind::Pieces,
            ),
            ("https://f.example/song.mp3", Kind::File),
            ("https://f.example/watch/123", Kind::Unknown),
        ] {
            let s = read_one(&format!(r#"{{"url":"{url}"}}"#));
            assert_eq!(s.source, Source::Web(url.to_owned(), kind), "{url}");
        }
        let named = r#"{"url":"https://f.example/dl/9","behaviorHints":{"filename":"Film.mkv"}}"#;
        let named = read_one(named);
        assert!(matches!(named.source, Source::Web(_, Kind::File)));
        assert_eq!(named.file_name("Film"), "Film.mkv");
        assert_eq!(
            read_one(r#"{"url":"https://f.example/x/1.webm"}"#).file_name("A: B"),
            mdm_engine::naming::sanitize("A: B.webm")
        );
        let yt = read_one(r#"{"ytId":"aaaaaaaaaaa"}"#);
        assert!(matches!(yt.source, Source::Video(_)));
        let page = read_one(r#"{"externalUrl":"https://shop.example/film"}"#);
        assert!(matches!(page.source, Source::Page(_)));
    }

    /// Valid torrent streams work from any public or private addon (with tracker sources); malformed
    /// hashes, other programs' addresses and this computer's own (from an addon on the web) are
    /// ignored.
    #[test]
    fn what_is_not_used_is_left_out() {
        let hash = "5d640678eae57c72c0d096904fd7d7405ece6653";
        let body = format!(
            r#"{{"streams":[{{"infoHash":"{hash}","sources":["tracker:udp://t.example:6969/announce","tracker:javascript:alert(1)"]}},{{"infoHash":"bad"}},{{"url":"file:///c:/x"}},{{"url":"http://127.0.0.1:1/x.mp4"}},{{"url":"rtmp://x/y"}},{{}},7]}}"#
        );
        let a = read(
            &body,
            "https://torrentio.strem.fun",
            "Torrentio",
            "movie",
            "One Week",
        )
        .unwrap();
        assert_eq!((a.streams.len(), a.left_out), (1, 1));
        let magnet = format!(
            "magnet:?xt=urn:btih:{hash}&dn=One%20Week&tr=udp%3A%2F%2Ft.example%3A6969%2Fannounce"
        );
        assert_eq!(a.streams[0].source, Source::Torrent(magnet));
        // An addon of this computer may name its addresses.
        let a = read(&body, "http://127.0.0.1:7000", "L", "movie", "F").unwrap();
        assert_eq!(a.streams.len(), 2);
        for broken in ["", "<html>", "{\"streams\":["] {
            assert!(read(broken, "https://a.example", "P", "movie", "F").is_err());
        }
        assert_eq!(
            read(
                r#"{"streams":null}"#,
                "https://a.example",
                "P",
                "movie",
                "F"
            )
            .unwrap(),
            Answer::default()
        );
    }

    #[test]
    fn only_headers_that_can_be_sent_are() {
        let s = read_one(
            r#"{"url":"https://f.example/a.mp4","behaviorHints":{"notWebReady":true,"proxyHeaders":{"request":{"Referer":"https://s.example/","User-Agent":"X/1","Host":"evil","Range":"bytes=0-","Bad Name":"x","X-A":"a\r\nX-B: b","X-Name":"café","N":5}}}}"#,
        );
        assert_eq!(
            s.headers,
            [
                ("Referer".to_owned(), "https://s.example/".to_owned()),
                ("User-Agent".to_owned(), "X/1".to_owned()),
                // Letters beyond ASCII are sent as they came.
                ("X-Name".to_owned(), "café".to_owned())
            ]
        );
    }

    #[test]
    fn the_picture_and_the_sound_are_read_from_the_words() {
        for (said, h, s, bytes) in [
            (
                "Film.2020.2160p.WEB-DL.DDP5.1.Atmos",
                2160,
                "Atmos 5.1",
                None,
            ),
            (
                "1080p\\n💾 1.5 GB AAC 2.0",
                1080,
                "AAC 2.0",
                Some(1_610_612_736),
            ),
            ("4K HDR DTS-HD 7.1", 2160, "DTS-HD 7.1", None),
            ("Radio 128kbps MP3", 0, "MP3 128 kbps", None),
            ("Radio 320 kbps", 0, "320 kbps", None),
            ("Film 15.1 GB", 0, "", Some(16_213_501_542)),
            ("plain", 0, "", None),
        ] {
            let x = read_one(&format!(
                r#"{{"url":"https://f.example/a","title":"{said}"}}"#
            ));
            assert_eq!((x.height, x.sound.as_str()), (h, s), "{said}");
            assert_eq!(x.size, bytes, "{said}");
        }
    }

    #[test]
    fn how_many_share_it_is_read_from_a_field_or_the_words() {
        for (json, n) in [
            (r#""seeders":12"#, Some(12)),
            (r#""seeds":"7""#, Some(7)),
            (r#""peers":3,"title":"👤 99""#, Some(3)),
            (r#""behaviorHints":{"seeders":5}"#, Some(5)),
            (r#""behaviorHints":{"peers":0}"#, Some(0)),
            (r#""title":"Film.1080p\n👤 123 💾 1.5 GB""#, Some(123)),
            (r#""description":"👥 8""#, Some(8)),
            (r#""name":"1080p 41 seeders""#, Some(41)),
            (r#""name":"1,234 Seeds""#, Some(1234)),
            (r#""name":"1 seed""#, Some(1)),
            (r#""title":"4 peers""#, Some(4)),
            (r#""title":"S: 15 P: 2""#, Some(15)),
            (r#""title":"Peers: 9 Seeders: 6""#, Some(6)),
            (r#""title":"Seeds: 0""#, Some(0)),
            // Read though the description is what is shown.
            (r#""description":"WEB","title":"👤 2""#, Some(2)),
            (r#""title":"Film 1080p x264 1.5 GB""#, None),
            (r#""title":"Episodes: 12, it's: 3, S01E02""#, None),
            (r#""title":"x264 seeds""#, None),
        ] {
            let s = read_one(&format!(r#"{{"url":"https://f.example/a",{json}}}"#));
            assert_eq!(s.peers, n, "{json}");
        }
        let row = |n| {
            let json = format!(r#"{{"name":"1080p","seeders":{n},"url":"https://f.example/a"}}"#);
            read_one(&json).row().1
        };
        assert_eq!(row(123), "1080p  123 peers  A");
        assert_eq!(row(1), "1080p  1 peer  A");
    }

    #[test]
    fn streams_are_sorted_by_peers_and_by_size() {
        let s = |name: &str, peers: u32, gb: u32| {
            read_one(&format!(
                r#"{{"name":"{name}","seeders":{peers},"title":"{gb} GB","url":"https://f.example/{name}"}}"#
            ))
        };
        let bare = read_one(r#"{"name":"bare","url":"https://f.example/bare"}"#);
        let given = [
            bare,
            s("720p", 50, 1),
            s("1080p", 50, 2),
            s("2160p", 3, 9),
            s("480p", 90, 2),
        ];
        for (sort, want) in [
            (StreamSort::Best, "2160p 1080p 720p 480p bare"),
            (StreamSort::Peers, "480p 1080p 720p 2160p bare"),
            (StreamSort::Size, "2160p 480p 1080p 720p bare"),
        ] {
            let mut all = ranked(given.iter());
            sort.sort(&mut all);
            let names: Vec<&str> = all.iter().map(|s| s.name.as_str()).collect();
            assert_eq!(names.join(" "), want, "{sort:?}");
        }
    }

    /// Only a torrent needs peers, and one addon's count does for another that says none.
    #[test]
    fn a_torrent_said_to_have_no_peers_is_told() {
        let hash = "5d640678eae57c72c0d096904fd7d7405ece6653";
        let torrent = |more: &str| read_one(&format!(r#"{{"infoHash":"{hash}"{more}}}"#));
        let (none, zero, some) = (
            torrent(""),
            torrent(r#","seeders":0"#),
            torrent(r#","seeders":4"#),
        );
        assert!(zero.no_peers() && !none.no_peers() && !some.no_peers());
        assert!(!read_one(r#"{"url":"https://f.example/a","seeders":0}"#).no_peers());
        let all = ranked([none, some, zero].iter());
        assert_eq!((all.len(), all[0].peers), (1, Some(4)));
    }

    #[test]
    fn sound_is_known_by_its_type_or_its_file() {
        let of = |kind: &str, url: &str| {
            let body = format!(r#"{{"streams":[{{"url":"{url}"}}]}}"#);
            let a = read(&body, "https://a.example", "A", kind, "S").unwrap();
            a.streams[0].clone()
        };
        assert!(of("Podcasts", "https://f.example/1").sound_only);
        assert!(of("movie", "https://f.example/1.flac").sound_only);
        assert!(!of("movie", "https://f.example/1.mp4").sound_only);
        assert_eq!(of("radio", "https://f.example/1").file_name("S"), "S.mp3");
    }

    #[test]
    fn the_best_comes_first_and_each_once() {
        let s = |name: &str, url: &str| {
            read_one(&format!(
                r#"{{"name":"{name}","url":"https://f.example/{url}"}}"#
            ))
        };
        let page = read_one(r#"{"name":"2160p","externalUrl":"https://shop.example"}"#);
        let given = [
            page,
            s("720p first", "a.mp4"),
            s("no size", "b.mp4"),
            s("1080p", "c.mp4"),
            s("720p second", "d.mp4"),
            s("1080p again", "c.mp4#t=1"),
        ];
        let names: Vec<String> = ranked(given.iter()).into_iter().map(|s| s.name).collect();
        assert_eq!(
            names,
            ["1080p", "720p first", "720p second", "no size", "2160p"]
        );
    }
}
