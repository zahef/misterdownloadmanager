//! A subtitle file as it came from the web: its text made UTF-8 whatever it was written in, its
//! format known by what it holds (never by its address, which often says nothing), and its lines
//! with their times, to look at before it is saved. SubRip, WebVTT and SubStation (ASS).

/// A line (or a few) of a subtitle, and when it shows, in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cue {
    pub from: u64,
    pub to: u64,
    pub text: String,
}

/// A subtitle read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Subtitle {
    /// The whole file, UTF-8 without a byte order mark, its lines ended by `\n`.
    pub text: String,
    /// The extension its format goes by: `srt`, `vtt` or `ass`.
    pub ext: &'static str,
    pub cues: Vec<Cue>,
}

/// Reads a subtitle in the language `lang` (its code, a hint for an old encoding); None when it
/// isn't one: a web page, a picture list, an empty or a damaged file.
pub fn read(bytes: &[u8], lang: &str) -> Option<Subtitle> {
    let text = decode(bytes, lang)
        .replace("\r\n", "\n")
        .replace('\r', "\n");
    if text.contains('\0') {
        return None;
    }
    let head = text.trim_start().get(..13).unwrap_or(text.trim_start());
    let (ext, cues) = if head.starts_with("WEBVTT") {
        ("vtt", timed(&text))
    } else if head.eq_ignore_ascii_case("[script info]") {
        ("ass", dialogue(&text))
    } else {
        ("srt", timed(&text))
    };
    // Storyboard pictures are listed as WebVTT too.
    let pictures = cues.first().is_some_and(|c| c.text.contains("#xywh="));
    (!cues.is_empty() && !pictures).then_some(Subtitle { text, ext, cues })
}

/// `bytes` as text: by its byte order mark, as UTF-8 when it is valid, else in the old encoding
/// its letters look most like, `lang` breaking a tie.
fn decode(bytes: &[u8], lang: &str) -> String {
    if let Some((encoding, mark)) = encoding_rs::Encoding::for_bom(bytes) {
        return encoding
            .decode_without_bom_handling(&bytes[mark..])
            .0
            .into_owned();
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_owned();
    }
    let mut found = chardetng::EncodingDetector::new(chardetng::Iso2022JpDetection::Deny);
    found.feed(bytes, true);
    let guess = found.guess(country(lang), chardetng::Utf8Detection::Deny);
    guess.decode_without_bom_handling(bytes).0.into_owned()
}

/// The top-level domain whose pages are written as a language's old files are (the detector's
/// hint).
fn country(lang: &str) -> Option<&'static [u8]> {
    Some(match lang.to_ascii_lowercase().as_str() {
        "ara" | "ar" => b"sa",
        "per" | "fas" | "fa" => b"ir",
        "heb" | "he" => b"il",
        "gre" | "ell" | "el" => b"gr",
        "tur" | "tr" => b"tr",
        "rus" | "ru" => b"ru",
        "ukr" | "uk" => b"ua",
        "bul" | "bg" => b"bg",
        "srp" | "scc" | "sr" => b"rs",
        "pol" | "pl" => b"pl",
        "cze" | "ces" | "cs" => b"cz",
        "slo" | "slk" | "sk" => b"sk",
        "hun" | "hu" => b"hu",
        "rum" | "ron" | "ro" => b"ro",
        "hrv" | "hr" => b"hr",
        "slv" | "sl" => b"si",
        "tha" | "th" => b"th",
        "vie" | "vi" => b"vn",
        "jpn" | "ja" => b"jp",
        "kor" | "ko" => b"kr",
        "chi" | "zho" | "zh" | "zhc" => b"cn",
        "zht" => b"tw",
        _ => return None,
    })
}

/// SubRip's and WebVTT's cues: a line of times, then text up to an empty line.
fn timed(text: &str) -> Vec<Cue> {
    let mut out = Vec::new();
    let mut lines = text.lines();
    while let Some(line) = lines.next() {
        let Some((from, rest)) = line.split_once("-->") else {
            continue;
        };
        // WebVTT writes the cue's place after its end.
        let to = rest.split_whitespace().next().unwrap_or_default();
        let (Some(from), Some(to)) = (time(from), time(to)) else {
            continue;
        };
        let said: Vec<&str> = lines
            .by_ref()
            .take_while(|l| !l.trim().is_empty())
            .collect();
        let text = plain(&said.join("\n"));
        if !text.is_empty() {
            out.push(Cue { from, to, text });
        }
    }
    out
}

/// SubStation's cues: `Dialogue: layer,start,end,style,name,left,right,up,effect,text`.
fn dialogue(text: &str) -> Vec<Cue> {
    text.lines()
        .filter_map(|l| {
            let mut parts = l.strip_prefix("Dialogue:")?.splitn(10, ',');
            let (from, to) = (time(parts.nth(1)?)?, time(parts.next()?)?);
            let text = plain(&parts.nth(6)?.replace("\\N", "\n").replace("\\n", "\n"));
            (!text.is_empty()).then_some(Cue { from, to, text })
        })
        .collect()
}

/// `01:02:03,456`, `02:03.456` or `1:02:03.45` in milliseconds.
fn time(s: &str) -> Option<u64> {
    let (whole, part) = s.trim().split_once([',', '.'])?;
    let mut seconds = 0u64;
    for n in whole.split(':') {
        let n: u64 = n.trim().parse().ok()?;
        seconds = seconds.checked_mul(60)?.checked_add(n)?;
    }
    let part = part.trim();
    let digits = u32::try_from(part.len())
        .ok()
        .filter(|n| (1..=3).contains(n))?;
    let part: u64 = part.parse().ok()?;
    seconds
        .checked_mul(1000)?
        .checked_add(part * 10u64.pow(3 - digits))
}

/// A cue's text without its marks: `<i>`, `{\an8}`.
fn plain(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(at) = rest.find(['<', '{']) {
        let (before, mark) = rest.split_at(at);
        out.push_str(before);
        let style = mark.starts_with("{\\") || mark.starts_with('<');
        let end = mark.find(if mark.starts_with('<') { '>' } else { '}' });
        match end.filter(|_| style) {
            Some(end) => rest = &mark[end + 1..],
            None => {
                out.push_str(&mark[..1]);
                rest = &mark[1..];
            }
        }
    }
    out.push_str(rest);
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    const SRT: &str = "1\r\n00:00:01,500 --> 00:00:02,000\r\n<i>Hello</i>\r\n{\\an8}there\r\n\r\n2\r\n01:00:00,000 --> 01:00:01,000\r\na < b {c}\r\n";

    #[test]
    fn each_format_is_known_by_what_it_holds() {
        let s = read(SRT.as_bytes(), "eng").unwrap();
        assert_eq!((s.ext, s.cues.len()), ("srt", 2));
        assert_eq!((s.cues[0].from, s.cues[0].to), (1500, 2000));
        assert_eq!(s.cues[0].text, "Hello\nthere");
        assert_eq!(
            (s.cues[1].from, s.cues[1].text.as_str()),
            (3_600_000, "a < b {c}")
        );
        assert!(!s.text.contains('\r'));
        let v =
            "WEBVTT - x\n\nNOTE n\n\nid\n00:01.500 --> 00:02.000 line:0 align:left\n<v Ann>Hi\n";
        let v = read(v.as_bytes(), "").unwrap();
        assert_eq!((v.ext, v.cues[0].from), ("vtt", 1500));
        assert_eq!(v.cues[0].text, "Hi");
        let a = "[Script Info]\nTitle: t\n[Events]\nDialogue: 0,0:00:01.50,0:00:02.00,D,,0,0,0,,{\\b1}One, two\\Nthree\n";
        let a = read(a.as_bytes(), "").unwrap();
        assert_eq!((a.ext, a.cues[0].from), ("ass", 1500));
        assert_eq!(a.cues[0].text, "One, two\nthree");
    }

    #[test]
    fn what_is_no_subtitle_is_refused() {
        for bad in [
            &b""[..],
            b"<!DOCTYPE html><html>no</html>",
            b"PK\x03\x04\0\0\0\0",
            b"WEBVTT\n\n",
            b"WEBVTT\n\n00:00.000 --> 00:05.000\nsprite.jpg#xywh=0,0,160,90\n",
            b"99999999999999999999:00:00,0 --> 1:2:3,4567\nx\n",
        ] {
            assert_eq!(read(bad, "eng"), None, "{:?}", String::from_utf8_lossy(bad));
        }
    }

    /// Files from before UTF-8: the same words come out, whatever they were written in.
    #[test]
    fn an_old_encoding_becomes_utf8() {
        let long = |s: &str| {
            let one = format!("1\n00:00:01,000 --> 00:00:02,000\n{s}\n\n");
            one.repeat(4)
        };
        for (lang, said, encoding) in [
            (
                "ara",
                "مرحبا، كيف حالك اليوم يا صديقي؟",
                encoding_rs::WINDOWS_1256,
            ),
            (
                "rus",
                "Привет, как дела сегодня, мой друг?",
                encoding_rs::WINDOWS_1251,
            ),
            (
                "gre",
                "Γεια σου, τι κάνεις σήμερα φίλε μου;",
                encoding_rs::WINDOWS_1253,
            ),
            (
                "fre",
                "Où est passé le garçon ? Déjà là-bas, hélas.",
                encoding_rs::WINDOWS_1252,
            ),
            ("jpn", "こんにちは、お元気ですか。", encoding_rs::SHIFT_JIS),
        ] {
            let whole = long(said);
            let (old, _, lost) = encoding.encode(&whole);
            assert!(!lost, "{lang}");
            let s = read(&old, lang).unwrap();
            assert_eq!(s.cues[0].text, said, "{lang}");
        }
        let utf16: Vec<u8> = [0xFF, 0xFE]
            .into_iter()
            .chain(SRT.encode_utf16().flat_map(u16::to_le_bytes))
            .collect();
        assert_eq!(read(&utf16, "").unwrap().cues.len(), 2);
        let marked = [b"\xEF\xBB\xBF", SRT.as_bytes()].concat();
        assert!(read(&marked, "").unwrap().text.starts_with('1'));
    }
}
