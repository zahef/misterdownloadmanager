//! Plays a stream of an addon ([`crate::addonstreams`]) in a player that is here: mpv, PotPlayer
//! or VLC, told the stream's headers and its subtitles on its command line. Without one of them
//! the system's own player gets a playlist with the address, when that is enough.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

/// What to play.
#[derive(Clone, Debug, Default)]
pub struct Play {
    /// A web address.
    pub url: String,
    pub title: String,
    pub headers: Vec<(String, String)>,
    pub subtitles: Vec<PathBuf>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Player {
    Mpv,
    Pot,
    Vlc,
}

impl Player {
    /// VLC sends a Referer and a User-Agent of ours, no other header.
    fn sends(self, headers: &[(String, String)]) -> bool {
        self != Player::Vlc
            || headers
                .iter()
                .all(|(n, _)| ["referer", "user-agent"].contains(&n.to_ascii_lowercase().as_str()))
    }

    /// Where it is installed, by each system's habit; then by name on the PATH.
    fn places(self) -> (&'static [&'static str], &'static str) {
        match self {
            Player::Mpv if cfg!(windows) => (&["mpv/mpv.exe", "Programs/mpv/mpv.exe"], "mpv.exe"),
            Player::Vlc if cfg!(windows) => (&["VideoLAN/VLC/vlc.exe"], "vlc.exe"),
            Player::Pot if cfg!(windows) => (
                &[
                    "DAUM/PotPlayer/PotPlayerMini64.exe",
                    "DAUM/PotPlayer/PotPlayerMini.exe",
                ],
                "PotPlayerMini64.exe",
            ),
            Player::Mpv => (&["mpv.app/Contents/MacOS/mpv"], "mpv"),
            Player::Vlc => (&["VLC.app/Contents/MacOS/VLC"], "vlc"),
            // Windows only.
            Player::Pot => (&[], ""),
        }
    }

    fn find(self) -> Option<PathBuf> {
        let (places, name) = self.places();
        if name.is_empty() {
            return None;
        }
        let roots: Vec<PathBuf> = if cfg!(windows) {
            ["ProgramFiles", "ProgramFiles(x86)", "LOCALAPPDATA"]
                .iter()
                .filter_map(|v| std::env::var_os(v).map(PathBuf::from))
                .collect()
        } else {
            vec!["/Applications".into()]
        };
        let installed = roots
            .iter()
            .flat_map(|r| places.iter().map(move |p| r.join(p)));
        let path = std::env::var_os("PATH").unwrap_or_default();
        let on_path = std::env::split_paths(&path).map(|d| d.join(name));
        installed.chain(on_path).find(|p| p.is_file())
    }
}

/// `player`'s arguments, each a whole one but PotPlayer's, which are written as it reads them
/// (`/sub="…"`: the quotes inside the argument, around its value).
fn args(player: Player, p: &Play) -> Vec<OsString> {
    let with = |name: &str, value: &std::ffi::OsStr| {
        let mut a = OsString::from(name);
        a.push(value);
        a
    };
    let of = |name: &str| {
        let found = p.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(name));
        found.map(|(_, v)| v.as_str())
    };
    let others = |own: &[&str]| -> Vec<&(String, String)> {
        let skip = |n: &str| own.iter().any(|o| n.eq_ignore_ascii_case(o));
        p.headers.iter().filter(|(n, _)| !skip(n)).collect()
    };
    let mut out: Vec<OsString> = Vec::new();
    match player {
        Player::Mpv => {
            out.push(with("--force-media-title=", p.title.as_ref()));
            for (name, value) in &p.headers {
                let line = format!("{name}: {value}");
                out.push(with("--http-header-fields-append=", line.as_ref()));
            }
            out.extend(p.subtitles.iter().map(|s| with("--sub-file=", s.as_ref())));
            // Whatever follows is an address, never an option.
            out.push("--".into());
            out.push(p.url.as_str().into());
        }
        Player::Vlc => {
            out.push(p.url.as_str().into());
            out.push(with(":meta-title=", p.title.as_ref()));
            for (option, name) in [
                (":http-referrer=", "referer"),
                (":http-user-agent=", "user-agent"),
            ] {
                out.extend(of(name).map(|v| with(option, v.as_ref())));
            }
            // One goes as the subtitle, the rest as inputs beside the film: a list parted by `#`,
            // which an address has none of.
            if let Some((first, more)) = p.subtitles.split_first() {
                out.push(with(":sub-file=", first.as_ref()));
                let at = |s: &PathBuf| match url::Url::from_file_path(s) {
                    Ok(u) => u.to_string(),
                    Err(()) => s.to_string_lossy().into_owned(),
                };
                let more: Vec<String> = more.iter().map(at).collect();
                if !more.is_empty() {
                    out.push(with(":input-slave=", more.join("#").as_ref()));
                }
            }
        }
        Player::Pot => {
            // A quote would end the value there and start another option.
            let quoted = |name: &str, v: &str| -> OsString {
                format!("{name}\"{}\"", v.replace('"', "'")).into()
            };
            out.push(quoted("", &p.url));
            out.push(quoted("/title=", &p.title));
            out.extend(of("referer").map(|v| quoted("/referer=", v)));
            out.extend(of("user-agent").map(|v| quoted("/user_agent=", v)));
            let rest: Vec<String> = others(&["referer", "user-agent"])
                .iter()
                .map(|(n, v)| format!("{n}: {v}"))
                .collect();
            if !rest.is_empty() {
                out.push(quoted("/headers=", &rest.join("\r\n")));
            }
            let subs = p.subtitles.iter().map(|s| s.to_string_lossy());
            out.extend(subs.map(|s| quoted("/sub=", &s)));
        }
    }
    out
}

fn start(player: Player, exe: &Path, p: &Play) -> std::io::Result<()> {
    let mut cmd = Command::new(exe);
    let args = args(player, p);
    #[cfg(windows)]
    if player == Player::Pot {
        use std::os::windows::process::CommandExt;
        for a in &args {
            cmd.raw_arg(a);
        }
        return cmd.spawn().map(reap);
    }
    cmd.args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(reap)
}

/// Its end is taken note of, or it would stay in the system's list of programs (Linux, macOS).
fn reap(mut player: std::process::Child) {
    crate::launch::spawn("player", move || {
        let _ = player.wait();
    });
}

/// Plays `p`, or says why it can't. Looks at the disk and starts a program: never on the
/// window's thread.
pub fn play(p: &Play) -> Result<(), String> {
    let web = url::Url::parse(&p.url).is_ok_and(|u| matches!(u.scheme(), "http" | "https"));
    if !web {
        return Err(crate::i18n::t("That isn't an addon's link.").to_owned());
    }
    let here: Vec<(Player, PathBuf)> = [Player::Mpv, Player::Pot, Player::Vlc]
        .into_iter()
        .filter_map(|k| Some((k, k.find()?)))
        .collect();
    let best = here.iter().find(|(k, _)| k.sends(&p.headers));
    if crate::hands_off() {
        tracing::info!("play (off-screen or a test, not started): {best:?}");
        return Ok(());
    }
    if let Some((player, exe)) = best {
        tracing::info!("addons: playing in {player:?}");
        return start(*player, exe, p).map_err(|e| e.to_string());
    }
    if !p.headers.is_empty() {
        return Err(crate::i18n::fmt(
            // i18n: Addons: Play on a stream whose server wants request headers of its own, and no player here can send them; {players} = program names
            crate::i18n::t(
                "This stream's server wants headers the player here can't send. Install {players}, or download it.",
            ),
            &[("players", "mpv, PotPlayer")],
        ));
    }
    let list = playlist(p)?;
    crate::launch::open(list);
    Ok(())
}

/// Where what a player opens is written, each replaced by the next.
pub fn folder() -> Result<PathBuf, String> {
    let dir = mdm_ipc::data_dir().ok_or_else(|| crate::i18n::t("no data folder").to_owned())?;
    let dir = dir.join("addon-play");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

/// A playlist of the one address, which the system's own player opens (an address alone would
/// open the browser).
fn playlist(p: &Play) -> Result<PathBuf, String> {
    let file = folder()?.join("stream.m3u");
    let title = p.title.replace(['\r', '\n'], " ");
    let text = format!("#EXTM3U\n#EXTINF:-1,{title}\n{}\n", p.url);
    std::fs::write(&file, text).map_err(|e| e.to_string())?;
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film() -> Play {
        let h = |n: &str, v: &str| (n.to_owned(), v.to_owned());
        Play {
            url: "https://f.example/a.m3u8?x=1&y=2".into(),
            title: "A \"B\"".into(),
            headers: vec![
                h("Referer", "https://s.example/"),
                h("User-Agent", "X/1 (y)"),
                h("X-Key", "a, b"),
            ],
            subtitles: vec!["C:/My subs/a.srt".into(), "C:/My subs/b.srt".into()],
        }
    }

    fn said(player: Player) -> Vec<String> {
        let all = args(player, &film());
        all.iter().map(|a| a.to_string_lossy().into()).collect()
    }

    #[test]
    fn each_player_is_told_in_its_own_words() {
        assert_eq!(
            said(Player::Mpv),
            [
                "--force-media-title=A \"B\"",
                "--http-header-fields-append=Referer: https://s.example/",
                "--http-header-fields-append=User-Agent: X/1 (y)",
                "--http-header-fields-append=X-Key: a, b",
                "--sub-file=C:/My subs/a.srt",
                "--sub-file=C:/My subs/b.srt",
                "--",
                "https://f.example/a.m3u8?x=1&y=2",
            ]
        );
        assert_eq!(
            said(Player::Vlc),
            [
                "https://f.example/a.m3u8?x=1&y=2",
                ":meta-title=A \"B\"",
                ":http-referrer=https://s.example/",
                ":http-user-agent=X/1 (y)",
                ":sub-file=C:/My subs/a.srt",
                if cfg!(windows) {
                    ":input-slave=file:///C:/My%20subs/b.srt"
                } else {
                    ":input-slave=C:/My subs/b.srt"
                },
            ]
        );
        assert_eq!(
            said(Player::Pot),
            [
                "\"https://f.example/a.m3u8?x=1&y=2\"",
                "/title=\"A 'B'\"",
                "/referer=\"https://s.example/\"",
                "/user_agent=\"X/1 (y)\"",
                "/headers=\"X-Key: a, b\"",
                "/sub=\"C:/My subs/a.srt\"",
                "/sub=\"C:/My subs/b.srt\"",
            ]
        );
    }

    #[test]
    fn a_player_that_cannot_send_the_headers_is_not_taken() {
        let p = film();
        assert!(!Player::Vlc.sends(&p.headers));
        assert!(Player::Vlc.sends(&p.headers[..2]) && Player::Mpv.sends(&p.headers));
        let bad = Play {
            url: "file:///c:/x.exe".into(),
            ..Play::default()
        };
        assert!(play(&bad).is_err());
    }
}
