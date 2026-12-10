//! The system's bin, for every file MDM sends there: a deleted download's finished file (#2661 in
//! #2739, [`crate::deleter`]) and an archive with its volumes after extracting (#37,
//! `crate::extractq`). The Recycle Bin on Windows, the Trash on macOS and Linux, where the file
//! can be had back. A file is only ever sent there: one the bin can't take stays where it is,
//! and the error says why. It is never deleted for good instead (Windows' own silent delete did
//! that; `crate::win32::recycle` says how it no longer can).
//!
//! A drive with no bin at all (a network share or a USB stick on Windows, a Linux drive other
//! than the home folder's), and on Windows a bin turned off or too small for the file, is told
//! beforehand by [`has_bin`], without opening the file, so the delete question says which
//! files go for good (`dialogs::ConfirmDelete`); the deleter deletes those as before.
//!
//! Tests never reach the real bin: `MDM_TEST_TRASH_DIR` (README) names a folder that takes its
//! place, and a unit test build without it deletes its own temporary files instead.

use std::io;
use std::path::{Path, PathBuf};

/// Tests only: files "sent to the bin" go into this folder instead, so a test never fills the
/// real (per-user, shared) Recycle Bin or Trash. Never set for users.
const TEST_TRASH: &str = "MDM_TEST_TRASH_DIR";

/// The folder that stands for the bin in tests, when one is set.
fn test_trash() -> Option<PathBuf> {
    std::env::var_os(TEST_TRASH)
        .filter(|d| !d.is_empty())
        .map(PathBuf::from)
}

/// Whether `file`, of `size` bytes, has a bin to go to, from its path and size alone (asked on
/// the window's thread, before the delete question): Windows keeps one on its fixed drives only
/// (a network share, a USB stick and a CD have none, and a file sent there would go for good),
/// and only if it is on for that drive and the file fits in it (its settings, in the
/// registry); Linux's Trash is the home folder's, for the files on its file system (others go
/// for good); macOS has one on every drive. None on Android.
pub fn has_bin(file: &Path, size: u64) -> bool {
    test_trash().is_some() || bin_on(file, size)
}

#[cfg(windows)]
fn bin_on(file: &Path, size: u64) -> bool {
    crate::win32::fixed_drive(file) && crate::win32::bin_takes(file, size)
}

#[cfg(target_os = "macos")]
fn bin_on(_file: &Path, _size: u64) -> bool {
    true
}

/// The mount table is the kernel's (`/proc`), never a drive's: a dead network mount can't hold
/// the window here, as a look at the file's folder could.
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
fn bin_on(file: &Path, _size: u64) -> bool {
    let (Some(trash), Ok(file)) = (freedesktop::home_trash(), std::path::absolute(file)) else {
        return false;
    };
    let Ok(table) = std::fs::read_to_string("/proc/self/mountinfo") else {
        return false;
    };
    let mounts = freedesktop::mount_points(&table);
    let on = freedesktop::mount_of(&mounts, &file);
    on.is_some() && on == freedesktop::mount_of(&mounts, &trash)
}

#[cfg(any(not(any(windows, unix)), target_os = "android"))]
fn bin_on(_file: &Path, _size: u64) -> bool {
    false
}

/// Send `file` to the bin (off the window's thread: the bin may be slow). A file already gone
/// is `NotFound`, as a delete says it; one that can't go stays where it is, never deleted for
/// good instead, and the error says why.
pub fn to_bin(file: &Path) -> io::Result<()> {
    if let Some(dir) = test_trash() {
        return into_folder(&dir, file);
    }
    // A unit test's own temporary file: never the real bin.
    if cfg!(test) {
        return std::fs::remove_file(file);
    }
    if !file.exists() {
        return Err(io::ErrorKind::NotFound.into());
    }
    send(file)
}

/// Each of `files` to the bin (an archive and its volumes after extracting); true when all went.
/// Those that couldn't go are kept.
pub fn all_to_bin(files: &[PathBuf]) -> bool {
    let mut all = true;
    for f in files {
        all &= to_bin(f).is_ok();
    }
    all
}

/// `file` moved into `dir` (the tests' bin), under a number when `dir` already holds its name.
fn into_folder(dir: &Path, file: &Path) -> io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let name = file
        .file_name()
        .ok_or_else(|| io::Error::other("no file name"))?
        .to_string_lossy()
        .into_owned();
    let free = (1..10_000)
        .map(|n| match n {
            1 => dir.join(&name),
            n => dir.join(format!("{name}.{n}")),
        })
        .find(|p| !p.exists())
        .ok_or_else(|| io::Error::other("too many files of that name"))?;
    std::fs::rename(file, free)
}

/// Why a file stayed: the bin wouldn't take it.
#[cfg_attr(target_os = "macos", allow(dead_code))]
fn refused() -> io::Error {
    let why = if cfg!(windows) {
        // i18n: after "{file} could not be deleted from the disk: ": the Recycle Bin wouldn't take the file, so it stayed (Windows would have deleted it for good)
        crate::i18n::t(
            "the Recycle Bin can't take it (it is turned off for that drive, or the file is too big for it)",
        )
    } else {
        // i18n: after "{file} could not be deleted from the disk: ": the Trash (macOS, Linux) wouldn't take the file, so it stayed
        crate::i18n::t("the Trash can't take it")
    };
    io::Error::other(why.to_owned())
}

#[cfg(windows)]
fn send(file: &Path) -> io::Result<()> {
    if crate::win32::recycle(file)? {
        Ok(())
    } else {
        Err(refused())
    }
}

#[cfg(target_os = "macos")]
fn send(file: &Path) -> io::Result<()> {
    crate::unix::trash_item(file)
}

/// The home folder's Trash first (a rename, for a file on its file system), else the system's
/// own tool (`gio trash`, `trash-put`), which knows the other drives' Trash folders.
#[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
fn send(file: &Path) -> io::Result<()> {
    let home = freedesktop::home_trash().map(|t| {
        std::fs::create_dir_all(t.join("files"))?;
        std::fs::create_dir_all(t.join("info"))?;
        freedesktop::trash_in(&t, file, chrono::Local::now().naive_local())
    });
    if let Some(Ok(())) = home {
        return Ok(());
    }
    if crate::unix::to_trash(file) {
        return Ok(());
    }
    Err(refused())
}

#[cfg(any(not(any(windows, unix)), target_os = "android"))]
fn send(_file: &Path) -> io::Result<()> {
    Err(refused())
}

/// The freedesktop.org Trash, as the desktops and their file managers keep it: the home
/// folder's, `$XDG_DATA_HOME/Trash` (`~/.local/share/Trash`), its files in `files/` and what to
/// restore them as in `info/<name>.trashinfo`.
#[cfg(any(all(unix, not(target_os = "macos"), not(target_os = "android")), test))]
mod freedesktop {
    use std::io::{self, Write};
    use std::path::{Path, PathBuf};

    /// Where the home folder's Trash is, from the environment alone (nothing made or looked at
    /// on the disk). None without a home.
    #[cfg(all(unix, not(target_os = "macos"), not(target_os = "android")))]
    pub fn home_trash() -> Option<PathBuf> {
        let data = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .or_else(|| Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share")))?;
        Some(data.join("Trash"))
    }

    /// The mount points in a `/proc/self/mountinfo` table (its fifth field, `\040` and the
    /// other escapes undone).
    pub fn mount_points(table: &str) -> Vec<PathBuf> {
        table
            .lines()
            .filter_map(|line| line.split(' ').nth(4))
            .map(|m| PathBuf::from(unescape(m)))
            .collect()
    }

    /// A mount table's octal escapes (`\040` a space, `\011` a tab, `\012` a new line, `\134`
    /// a backslash) as the characters they stand for.
    fn unescape(field: &str) -> String {
        let bytes = field.as_bytes();
        let mut out = Vec::with_capacity(bytes.len());
        let mut i = 0;
        while i < bytes.len() {
            let octal = bytes
                .get(i + 1..i + 4)
                .filter(|d| bytes[i] == b'\\' && d.iter().all(|c| (b'0'..=b'7').contains(c)));
            match octal {
                Some(d) => {
                    let n = d.iter().fold(0u32, |n, c| n * 8 + u32::from(*c - b'0'));
                    out.push(n as u8);
                    i += 4;
                }
                None => {
                    out.push(bytes[i]);
                    i += 1;
                }
            }
        }
        String::from_utf8_lossy(&out).into_owned()
    }

    /// The mount `path` is on: the longest mount point it is under (by its path, nothing
    /// looked at on the disk).
    pub fn mount_of<'a>(mounts: &'a [PathBuf], path: &Path) -> Option<&'a Path> {
        mounts
            .iter()
            .filter(|m| path.starts_with(m))
            .max_by_key(|m| m.components().count())
            .map(PathBuf::as_path)
    }

    /// Move `file` into `trash` (deleted at `when`): its record first (`info/`, made new so no
    /// other file's is taken), then the file under the same name (`files/`); a name the Trash
    /// already holds is numbered (`name.2`, `name.3`). A move to another file system fails (a
    /// rename): the file stays.
    pub fn trash_in(trash: &Path, file: &Path, when: chrono::NaiveDateTime) -> io::Result<()> {
        let path = std::path::absolute(file)?;
        let name = path
            .file_name()
            .ok_or_else(|| io::Error::other("no file name"))?
            .to_string_lossy()
            .into_owned();
        let record = format!(
            "[Trash Info]\nPath={}\nDeletionDate={}\n",
            encode(&path.to_string_lossy()),
            when.format("%Y-%m-%dT%H:%M:%S")
        );
        for n in 1..10_000 {
            let held = if n == 1 {
                name.clone()
            } else {
                format!("{name}.{n}")
            };
            let info = trash.join("info").join(format!("{held}.trashinfo"));
            let mut f = match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&info)
            {
                Ok(f) => f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(e),
            };
            let at = trash.join("files").join(&held);
            if at.exists() {
                drop(f);
                let _ = std::fs::remove_file(&info);
                continue;
            }
            let moved = f
                .write_all(record.as_bytes())
                .and_then(|()| std::fs::rename(&path, &at));
            if moved.is_err() {
                let _ = std::fs::remove_file(&info);
            }
            return moved;
        }
        Err(io::Error::other(
            "the Trash has too many files of that name",
        ))
    }

    /// A path as a `.trashinfo` writes it: percent-encoded, its slashes kept.
    fn encode(path: &str) -> String {
        let mut out = String::new();
        for b in path.bytes() {
            if b.is_ascii_alphanumeric() || b"/-._~".contains(&b) {
                out.push(b as char);
            } else {
                out.push_str(&format!("%{b:02X}"));
            }
        }
        out
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// #2661: the file moves into the Trash's `files/`, a record of where it was and when
        /// beside it in `info/`; a second of the same name is numbered, never put over it.
        #[test]
        fn a_file_goes_to_the_trash_with_its_record() {
            let dir = tempfile::tempdir().unwrap();
            let trash = dir.path().join("Trash");
            std::fs::create_dir_all(trash.join("files")).unwrap();
            std::fs::create_dir_all(trash.join("info")).unwrap();
            let when = chrono::NaiveDate::from_ymd_opt(2026, 12, 8)
                .unwrap()
                .and_hms_opt(14, 5, 9)
                .unwrap();
            for round in 0..2 {
                let file = dir.path().join("My film #1.mkv");
                std::fs::write(&file, format!("film {round}")).unwrap();
                trash_in(&trash, &file, when).unwrap();
                assert!(!file.exists());
            }
            let first = trash.join("files").join("My film #1.mkv");
            let second = trash.join("files").join("My film #1.mkv.2");
            assert_eq!(std::fs::read_to_string(first).unwrap(), "film 0");
            assert_eq!(std::fs::read_to_string(second).unwrap(), "film 1");
            let info = std::fs::read_to_string(trash.join("info").join("My film #1.mkv.trashinfo"))
                .unwrap();
            assert!(info.starts_with("[Trash Info]\nPath="), "{info}");
            assert!(info.contains("My%20film%20%231.mkv\n"), "{info}");
            assert!(
                info.ends_with("DeletionDate=2026-12-08T14:05:09\n"),
                "{info}"
            );
        }

        #[test]
        fn paths_are_percent_encoded_slashes_kept() {
            assert_eq!(
                encode("/home/someone/a b/ü.zip"),
                "/home/someone/a%20b/%C3%BC.zip"
            );
        }

        /// #2661: which mount a file is on comes from the kernel's table and its path alone
        /// (nothing on the drive is looked at); a folder name with a space is read back from
        /// its escape.
        #[test]
        fn a_file_is_on_the_longest_mount_point_above_it() {
            let table = "\
22 1 8:1 / / rw,relatime shared:1 - ext4 /dev/sda1 rw
40 22 8:17 / /home rw,relatime shared:2 - ext4 /dev/sdb1 rw
41 22 0:50 / /mnt/My\\040Disk rw,relatime shared:3 - ntfs3 /dev/sdc1 rw
42 40 0:51 / /home/me/nas rw,relatime shared:4 - nfs4 nas:/share rw
";
            let mounts = mount_points(table);
            let on = |p: &str| mount_of(&mounts, Path::new(p)).map(Path::to_path_buf);
            let trash = on("/home/me/.local/share/Trash");
            assert_eq!(trash, Some(PathBuf::from("/home")));
            assert_eq!(on("/home/me/Downloads/a.zip"), trash);
            assert_eq!(
                on("/home/me/nas/a.zip"),
                Some(PathBuf::from("/home/me/nas"))
            );
            assert_eq!(
                on("/mnt/My Disk/a.zip"),
                Some(PathBuf::from("/mnt/My Disk"))
            );
            assert_eq!(on("/tmp/a.zip"), Some(PathBuf::from("/")));
            // A mount point is a whole folder, never a name's beginning.
            assert_eq!(on("/homework/a.zip"), Some(PathBuf::from("/")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tests' bin (`MDM_TEST_TRASH_DIR`): a file moves into it, a second of the same name
    /// is numbered beside the first, never put over it; one already gone is `NotFound`.
    #[test]
    fn the_tests_bin_takes_files_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("bin");
        for round in 0..2 {
            let file = dir.path().join("film.mkv");
            std::fs::write(&file, format!("film {round}")).unwrap();
            into_folder(&bin, &file).unwrap();
            assert!(!file.exists());
        }
        assert_eq!(
            std::fs::read_to_string(bin.join("film.mkv")).unwrap(),
            "film 0"
        );
        assert_eq!(
            std::fs::read_to_string(bin.join("film.mkv.2")).unwrap(),
            "film 1"
        );
        let gone = dir.path().join("gone.zip");
        assert_eq!(
            into_folder(&bin, &gone).unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
    }

    /// #2661: a file that isn't there is `NotFound`, as a delete says it, and nothing else
    /// happens.
    #[test]
    fn a_file_already_gone_is_not_found() {
        let dir = tempfile::tempdir().unwrap();
        let gone = dir.path().join("gone.zip");
        assert_eq!(to_bin(&gone).unwrap_err().kind(), io::ErrorKind::NotFound);
    }

    /// Windows keeps no Recycle Bin on a network share: such a file is said to go for good.
    #[cfg(windows)]
    #[test]
    fn a_network_share_has_no_recycle_bin() {
        assert!(!bin_on(Path::new(r"\\server\share\a.zip"), 1));
    }

    /// Only a delete the shell says is a recycle goes on (#2661): any other is stopped before
    /// it starts, so a file is never deleted for good where the Recycle Bin was promised.
    #[cfg(windows)]
    #[test]
    fn only_a_recycling_delete_goes_on() {
        const TSF_DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x80;
        assert!(crate::win32::delete_recycles(
            TSF_DELETE_RECYCLE_IF_POSSIBLE
        ));
        assert!(crate::win32::delete_recycles(
            TSF_DELETE_RECYCLE_IF_POSSIBLE | 0x10
        ));
        assert!(!crate::win32::delete_recycles(0));
        assert!(!crate::win32::delete_recycles(0x400));
    }

    /// A Recycle Bin turned off, or too small for the file, deletes it for good while its
    /// shell still announces a recycle (#2661, Windows 10 22H2): its settings decide first.
    #[cfg(windows)]
    #[test]
    fn the_bin_settings_say_which_files_fit() {
        use crate::win32::{BinSettings, bin_room_from};
        const MB: u64 = 1024 * 1024;
        let drive = BinSettings {
            known: true,
            drive_bytes: Some(100_000 * MB),
            ..BinSettings::default()
        };
        // Its own size, in MB.
        let sized = BinSettings {
            max_mb: Some(1),
            ..drive
        };
        assert_eq!(bin_room_from(sized), Some(MB));
        // Turned off for the drive, or by policy: nothing fits.
        assert_eq!(
            bin_room_from(BinSettings {
                nuke: true,
                ..sized
            }),
            None
        );
        assert_eq!(
            bin_room_from(BinSettings {
                policy_off: true,
                ..sized
            }),
            None
        );
        // The policy's size, a share of the drive, before the drive's own.
        assert_eq!(
            bin_room_from(BinSettings {
                policy_percent: Some(10),
                ..sized
            }),
            Some(10_000 * MB)
        );
        // No size set yet: Windows starts it at a tenth of the first 40 GB, a twentieth of the
        // rest.
        assert_eq!(
            bin_room_from(drive),
            Some(40 * 1024 * MB / 10 + (100_000 - 40 * 1024) * MB / 20)
        );
        let small = BinSettings {
            drive_bytes: Some(20_000 * MB),
            ..drive
        };
        assert_eq!(bin_room_from(small), Some(2_000 * MB));
        // Settings that couldn't be read: the shell decides, and the result is checked after.
        assert_eq!(bin_room_from(BinSettings::default()), Some(u64::MAX));
    }
}
