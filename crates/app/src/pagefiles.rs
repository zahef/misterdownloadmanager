//! Add URL given a web page's address (Options → Link grabber → Web page addresses...): the
//! page's files, of the kinds the user ticked, added by themselves instead of the page, started,
//! stopped or in the Main download queue as the user chose. The page is read as Link grabber
//! reads a page given on its own (`mdm_engine::page_links`); an address that isn't a page, or a
//! page without such files, opens as any address does.

use crate::model::Category;

// i18n: Options → Link grabber → Web page addresses: the check box that turns the feature on
pub const ON_LABEL: &str = crate::i18n::mark("Add URL: add a web page's files instead of the page");

/// What is done with them, by `Settings::page_files_then`.
pub const THEN: [&str; 3] = [
    // i18n: Options → Link grabber → Web page addresses: a web page's files start at once
    crate::i18n::mark("Start them at once"),
    // i18n: Options → Link grabber → Web page addresses: a web page's files are added without starting
    crate::i18n::mark("Add them stopped"),
    // i18n: Options → Link grabber → Web page addresses: a web page's files join the Main download queue
    crate::i18n::mark("Add them to the Main download queue"),
];

/// `THEN` as Import settings shows the number.
pub const THEN_WORDS: &[(&str, &str)] = &[("0", THEN[0]), ("1", THEN[1]), ("2", THEN[2])];

/// The kinds of files, by bit of `Settings::page_files_kinds`.
pub const KINDS: [&str; 6] = [
    // i18n: Options → Link grabber → Web page addresses: a kind of file to add (zip, rar, 7z…)
    crate::i18n::mark("Archives"),
    // i18n: Options → Link grabber → Web page addresses: a kind of file to add (pdf, doc…)
    crate::i18n::mark("Documents"),
    // i18n: Options → Link grabber → Web page addresses: a kind of file to add (mp3, flac…)
    crate::i18n::mark("Music"),
    // i18n: Options → Link grabber → Web page addresses: a kind of file to add (exe, msi…)
    crate::i18n::mark("Programs"),
    // i18n: Options → Link grabber → Web page addresses: a kind of file to add (mp4, mkv…)
    crate::i18n::mark("Videos"),
    // i18n: Options → Link grabber → Web page addresses: a kind of file to add: every other file, pictures among them
    crate::i18n::mark("Other files (pictures and more)"),
];

/// `Settings::page_files_kinds` in words, for Import settings' review: the kinds ticked, by
/// their names.
pub fn kinds_named(v: &serde_json::Value) -> Option<String> {
    let bits = u8::try_from(v.as_u64()?).ok()?;
    let names: Vec<&str> = KINDS
        .iter()
        .enumerate()
        .filter(|(k, _)| (bits & (1 << k)) != 0)
        .map(|(_, name)| crate::i18n::t(name))
        .collect();
    Some(if names.is_empty() {
        // i18n: Import settings: no kind of a web page's files is ticked
        crate::i18n::t("None of them").to_owned()
    } else {
        names.join(", ")
    })
}

/// A file's kind, as `KINDS` counts them.
fn kind(category: Category) -> usize {
    match category {
        Category::Compressed => 0,
        Category::Documents => 1,
        Category::Music => 2,
        Category::Programs => 3,
        Category::Video => 4,
        _ => 5,
    }
}

/// A link's file name, when its address names a file (its last part has an extension that
/// isn't a web page's): decoded, as a download would be named.
pub fn file_name(url: &url::Url) -> Option<String> {
    let last = url.path_segments()?.next_back()?;
    let name = percent_decode(last);
    let (stem, ext) = name.rsplit_once('.')?;
    let ext = ext.to_ascii_lowercase();
    let page = [
        "htm", "html", "xhtml", "shtml", "php", "asp", "aspx", "jsp", "cgi", "pl",
    ];
    (!stem.is_empty() && !ext.is_empty() && ext.len() <= 8 && !page.contains(&ext.as_str()))
        .then_some(name)
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && let Some(hex) = bytes.get(i + 1..i + 3)
            && let Ok(hex) = std::str::from_utf8(hex)
            && let Ok(b) = u8::from_str_radix(hex, 16)
        {
            out.push(b);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Of a page's `links` (read at `page`), the files of the `kinds` ticked, once each, with their
/// names: the page itself, other pages and other schemes left out.
pub fn chosen(links: &[url::Url], page: &url::Url, kinds: u8) -> Vec<(url::Url, String)> {
    let mut seen = std::collections::HashSet::new();
    links
        .iter()
        .filter(|u| matches!(u.scheme(), "http" | "https" | "ftp"))
        .filter(|u| {
            let (mut a, mut b) = ((*u).clone(), page.clone());
            a.set_fragment(None);
            b.set_fragment(None);
            a != b
        })
        .filter_map(|u| {
            let name = file_name(u)?;
            let bit = 1u8 << kind(Category::of(&name));
            ((kinds & bit) != 0 && seen.insert(u.as_str().to_owned())).then(|| (u.clone(), name))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> url::Url {
        url::Url::parse(s).unwrap()
    }

    /// The files of the kinds ticked, once each, named as their address names them; pages,
    /// the page itself, other kinds and other schemes are left out.
    #[test]
    fn a_pages_files_of_the_kinds_ticked() {
        let page = at("https://site.test/downloads/");
        let links = [
            at("https://site.test/downloads/"),
            at("https://site.test/downloads/#top"),
            at("https://site.test/about.html"),
            at("https://site.test/news"),
            at("https://cdn.site.test/files/Big%20Pack.zip?token=1"),
            at("https://cdn.site.test/files/Big%20Pack.zip?token=1"),
            at("https://cdn.site.test/files/manual.pdf"),
            at("https://cdn.site.test/files/photo.jpg"),
            at("https://cdn.site.test/files/setup.exe"),
            at("mailto:me@site.test"),
        ];
        let names = |kinds: u8| -> Vec<String> {
            chosen(&links, &page, kinds)
                .into_iter()
                .map(|(_, n)| n)
                .collect()
        };
        assert_eq!(
            names(0b01_1111),
            ["Big Pack.zip", "manual.pdf", "setup.exe"]
        );
        assert_eq!(names(0b10_0000), ["photo.jpg"], "other files only");
        assert_eq!(names(0b00_0001), ["Big Pack.zip"], "archives only");
        assert!(names(0).is_empty());
        assert_eq!(file_name(&at("https://a.test/x/")), None);
        assert_eq!(file_name(&at("https://a.test/run.php?id=2")), None);
    }
}
