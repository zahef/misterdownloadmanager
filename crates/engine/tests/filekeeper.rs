//! FileKeeper links against the lab's fake FileKeeper (`mdm_labserver::filekeeper`): its host
//! names resolve to the lab server, which answers as FileKeeper does (redirect to `/download?f=...`
//! with a session cookie, countdown page, `POST op=download2` redirecting to the separate CDN host
//! `edge01.fetchio.cc`), over plain http on the lab's port.

use std::time::Duration;

use mdm_engine::{Destination, Download, Error, Options, Refusal, Request};
use mdm_labserver::filekeeper::{self, Form};
use mdm_labserver::{Config, LabServer, LogEntry, content};

async fn server() -> LabServer {
    LabServer::start(Config::default()).await.unwrap()
}

fn opts() -> Options {
    Options {
        hosts: filekeeper::HOSTS
            .iter()
            .map(|h| (h.to_string(), vec!["127.0.0.1".parse().unwrap()]))
            .collect(),
        retry_delay: Duration::from_millis(50),
        ..Options::default()
    }
}

fn at(s: &LabServer, host: &str, path: &str) -> url::Url {
    format!("http://{host}:{}{path}", s.addr().port())
        .parse()
        .unwrap()
}

async fn download(url: url::Url) -> (tempfile::TempDir, Result<mdm_engine::Outcome, Error>) {
    let dir = tempfile::tempdir().unwrap();
    let out = Download::start(
        Request {
            url,
            headers: Default::default(),
            dest: Destination::Dir(dir.path().to_owned()),
        },
        opts(),
    )
    .wait()
    .await;
    (dir, out)
}

async fn log(s: &LabServer) -> Vec<LogEntry> {
    tokio::time::timeout(Duration::from_secs(20), s.settled())
        .await
        .expect("the lab server settles");
    s.log()
}

fn on(e: &LogEntry, host: &str) -> bool {
    e.host.as_deref().is_some_and(|h| h.starts_with(host))
}

/// A FileKeeper link redirects to `/download?f=...`, waits the server-side countdown, posts
/// `op=download2`, follows the 302 to `edge01.fetchio.cc`, downloads the exact file bytes, and
/// NEVER replays `filekeeper.net`'s session cookie onto `edge01.fetchio.cc`.
#[tokio::test]
async fn a_filekeeper_link_resolves_and_does_not_leak_cookies_to_cdn() {
    let s = server().await;
    let code = filekeeper::code(Form::Plain, "256K", 1);
    let path = format!("/{code}/Lab%20archive.rar");
    let (dir, out) = download(at(&s, filekeeper::SITE, &path)).await;
    let out = out.unwrap_or_else(|e| panic!("{path}: {e}"));
    assert_eq!(out.path, dir.path().join(filekeeper::FILE_NAME));

    let data = std::fs::read(&out.path).unwrap();
    let mut want = vec![0; 256 << 10];
    content::fill(filekeeper::seed(&code), 0, &mut want);
    assert!(data == want, "downloaded file bytes must match fixture");

    let log = log(&s).await;
    let posts: Vec<_> = log.iter().filter(|e| e.method == "POST").collect();
    assert_eq!(posts.len(), 1, "expected one download2 POST: {posts:?}");
    assert!(
        on(posts[0], filekeeper::SITE) && posts[0].path == "/download",
        "POST must go to filekeeper.net/download: {posts:?}"
    );
    assert_eq!(posts[0].status, 302, "POST should redirect to CDN");
    assert!(
        posts[0]
            .cookie
            .as_deref()
            .is_some_and(|c| c.contains(&format!("file_code={code}"))),
        "filekeeper.net session cookie should stay on filekeeper.net: {:?}",
        posts[0].cookie
    );

    let cdn_reqs: Vec<_> = log.iter().filter(|e| on(e, filekeeper::FILES)).collect();
    assert!(!cdn_reqs.is_empty(), "expected requests to CDN host");
    assert!(
        cdn_reqs.iter().any(|e| e.status == 200 || e.status == 206),
        "CDN should serve the file: {cdn_reqs:?}"
    );
    for req in &cdn_reqs {
        assert!(
            req.cookie.is_none(),
            "filekeeper.net cookie MUST NOT be replayed onto fetchio.cc: {req:?}"
        );
    }
}

/// A countdown page requiring a captcha is refused without posting.
#[tokio::test]
async fn a_captcha_page_needs_the_browser() {
    let s = server().await;
    let code = filekeeper::code(Form::Captcha, "64K", 1);
    let (dir, out) = download(at(&s, filekeeper::SITE, &format!("/{code}"))).await;
    assert!(
        matches!(
            &out,
            Err(Error::Refused(Refusal::NeedsBrowser { site })) if site == "FileKeeper"
        ),
        "{out:?}"
    );
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    assert!(!log(&s).await.iter().any(|e| e.method == "POST"));
}

/// A countdown page requiring a password is refused without posting.
#[tokio::test]
async fn a_password_page_needs_the_browser() {
    let s = server().await;
    let code = filekeeper::code(Form::Password, "64K", 1);
    let (dir, out) = download(at(&s, filekeeper::SITE, &format!("/{code}"))).await;
    assert!(
        matches!(
            &out,
            Err(Error::Refused(Refusal::NeedsBrowser { site })) if site == "FileKeeper"
        ),
        "{out:?}"
    );
    assert!(std::fs::read_dir(dir.path()).unwrap().next().is_none());
    assert!(!log(&s).await.iter().any(|e| e.method == "POST"));
}
