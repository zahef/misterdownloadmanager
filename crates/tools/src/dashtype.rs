//! A stream's manifest sent with a media file's type. yt-dlp goes by the type and takes the
//! manifest for the file itself; [`read_as_dash`] has it read the text from this computer instead,
//! where no type misleads it, and puts the server's addresses back.

use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::Value;
use url::Url;

use crate::proc::{self, ProcError};

/// The most bytes a manifest may have (yt-dlp's `--max-filesize`).
const MANIFEST_MAX: &str = "8388608";

/// yt-dlp's answer for the manifest its answer `json` took for a plain file (`ours`: the look-up's
/// arguments); None when `json` stands. An error only for a protected stream (DRM).
pub(crate) fn read_as_dash(
    exe: &Path,
    ours: &[String],
    json: &[u8],
    timeout: Duration,
) -> Result<Option<Vec<u8>>, ProcError> {
    let Some((first, url)) = taken(json) else {
        return Ok(None);
    };
    match again(exe, ours, json, &first, &url, Instant::now() + timeout) {
        Err(e) if !e.to_string().contains("DRM") => {
            tracing::info!("a DASH manifest yt-dlp took for a plain file could not be read: {e}");
            Ok(None)
        }
        done => done,
    }
}

/// The answer `json` and its file's address, when it is one plain file whose extension or type
/// says it is a manifest.
fn taken(json: &[u8]) -> Option<(Value, Url)> {
    let info: Value = serde_json::from_slice(json).ok()?;
    let [format] = info["formats"].as_array()?.as_slice() else {
        return None;
    };
    let dash = ["ext", "format_id"]
        .iter()
        .any(|k| format[k].as_str().is_some_and(|v| v.ends_with("mpd")));
    let url = Url::parse(format["url"].as_str()?).ok()?;
    (info["direct"] == true && dash && matches!(url.scheme(), "http" | "https"))
        .then_some((info, url))
}

fn again(
    exe: &Path,
    ours: &[String],
    json: &[u8],
    first: &Value,
    url: &Url,
    until: Instant,
) -> Result<Option<Vec<u8>>, ProcError> {
    let left = || until.saturating_duration_since(Instant::now());
    let failed = |e: std::io::Error| ProcError::Failed {
        tool: "yt-dlp".into(),
        message: e.to_string(),
    };
    let file = crate::video::info_file();
    let _cleanup = crate::video::Remove(file.clone());
    std::fs::write(&file, json).map_err(failed)?;
    let mut args: Vec<String> = ours.iter().filter(|a| *a != "-J").cloned().collect();
    args.extend(
        [
            "-f",
            "all",
            "-o",
            "-",
            "--quiet",
            "--max-filesize",
            MANIFEST_MAX,
        ]
        .map(Into::into),
    );
    let cmd = proc::ytdlp_info(exe, &[], &args, &file, url.as_str())?;
    std::fs::write(&file, proc::output(cmd, "yt-dlp", left())?).map_err(failed)?;

    let Ok(here) = Url::from_file_path(&file) else {
        return Ok(None);
    };
    let mut args = ours.to_vec();
    args.push("--enable-file-urls".into());
    let cmd = proc::ytdlp(exe, &[], &args, here.as_str())?;
    let out = String::from_utf8_lossy(&proc::output(cmd, "yt-dlp", left())?).into_owned();
    Ok(at_home(&out, &here, url, first))
}

/// `out`, yt-dlp's answer for the manifest read at `here`, as if read at `url`, with the page's
/// details, headers and cookies of the `first` answer. None when it isn't a stream's.
fn at_home(out: &str, here: &Url, url: &Url, first: &Value) -> Option<Vec<u8>> {
    let out = out
        .replace(here.as_str(), url.as_str())
        .replace(here.join(".").ok()?.as_str(), url.join(".").ok()?.as_str())
        // An address from the server's root.
        .replace("file:///", url.join("/").ok()?.as_str());
    let mut info: Value = serde_json::from_str(&out).ok()?;
    info["formats"].get(0)?.get("manifest_url")?;
    for k in [
        "id",
        "title",
        "fulltitle",
        "display_id",
        "webpage_url_basename",
        "webpage_url_domain",
        "timestamp",
        "upload_date",
    ] {
        info[k] = first[k].clone();
    }
    for list in ["formats", "requested_formats"] {
        for f in info[list].as_array_mut().into_iter().flatten() {
            for k in ["http_headers", "cookies"] {
                f[k] = first["formats"][0][k].clone();
            }
        }
    }
    serde_json::to_vec(&info).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_manifest_taken_for_a_file_is_read_again() {
        for (id, ext, url, direct, again) in [
            (
                "vnd.3gpp.mpd",
                "mpd",
                "https://tv.example/film.mpd",
                true,
                true,
            ),
            ("mp4", "mpd", "https://tv.example/film.mpd", true, true),
            (
                "vnd.3gpp.mpd",
                "unknown_video",
                "https://tv.example/film",
                true,
                true,
            ),
            (
                "vnd.3gpp.mpd",
                "mpd",
                "https://tv.example/film.mpd",
                false,
                false,
            ),
            ("mpeg", "mp3", "https://tv.example/song.mp3", true, false),
            ("vnd.3gpp.mpd", "mpd", "file:///v/film.mpd", true, false),
        ] {
            let json = serde_json::json!({"direct": direct,
                "formats": [{"format_id": id, "ext": ext, "url": url}]});
            assert_eq!(
                taken(json.to_string().as_bytes()).is_some(),
                again,
                "{json}"
            );
        }
    }

    /// Each way a manifest names its pieces: beside it, from the server's root, elsewhere.
    #[test]
    fn addresses_are_the_servers_again() {
        let here = Url::parse("file:///C:/Temp/a%20b/m.json").unwrap();
        let url = Url::parse("https://tv.example:6630/v/film.mpd?a=1").unwrap();
        for (read, real) in [
            ("file:///C:/Temp/a%20b/m.json", url.as_str()),
            (
                "file:///C:/Temp/a%20b/sub/",
                "https://tv.example:6630/v/sub/",
            ),
            ("file:///root/", "https://tv.example:6630/root/"),
            ("https://cdn.example/x/", "https://cdn.example/x/"),
        ] {
            let out = serde_json::json!({"formats": [{"manifest_url": read}]}).to_string();
            let info = at_home(&out, &here, &url, &Value::Null).unwrap();
            let info: Value = serde_json::from_slice(&info).unwrap();
            assert_eq!(info["formats"][0]["manifest_url"], real);
        }
        assert!(at_home(r#"{"formats": [{"url": "x"}]}"#, &here, &url, &Value::Null).is_none());
    }
}
