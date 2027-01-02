//! A fake FileKeeper (`filekeeper.net`) for the engine's tests. Its host names are told apart by
//! the `Host` header (the tests resolve them to the lab server, `HOSTS`), and each answers as
//! FileKeeper does:
//!
//! 1. `GET /<code>/<name>` on `filekeeper.net`: redirects (`302`) to `/download?f=<code>` and sets
//!    a `file_code` session cookie on `filekeeper.net`.
//! 2. `GET /download?f=<code>`: returns the redacted download page fixture containing
//!    `<div id="download-countdown" data-countdown="..." data-code="..." data-dl-token="..." ...>`.
//! 3. `POST /download?f=<code>`: validates `op=download2`, `id`, `dl_token`, `down_direct=1`, and
//!    returns `302 Found` to `http://edge01.fetchio.cc:<port>/f/<code>/<name>?sig=lab&ex=...&sig2=lab`.
//! 4. `GET /f/<code>/<name>` on `edge01.fetchio.cc`: serves deterministic file bytes.

use std::net::SocketAddr;
use std::sync::Arc;

use axum::body::HttpBody;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header};
use axum::response::{Html, IntoResponse, Response};

use crate::server::{LogEntry, Shared, serve, unix_ms};

/// FileKeeper's page host and its separate CDN storage host.
pub const SITE: &str = "filekeeper.net";
pub const FILES: &str = "edge01.fetchio.cc";
/// The host names the fake FileKeeper answers on: resolve them to the lab server.
pub const HOSTS: [&str; 2] = [SITE, FILES];
/// The name its files are served under.
pub const FILE_NAME: &str = "Lab archive.rar";

/// How a code's download page behaves.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Form {
    /// Normal countdown page: posted back with its `dl_token`, it redirects to the CDN file.
    Plain,
    /// Requires a captcha (`data-has-captcha="true"`).
    Captcha,
    /// Requires a password (`data-has-password="true"`).
    Password,
    /// Never accepts the POST: always returns the countdown page again.
    Refusing,
}

/// A FileKeeper code: 12 lowercase ASCII letters and digits, `<kind><size>w<wait_s>` padded with
/// `z` (e.g. `lab64kw1zzzz`).
pub fn code(form: Form, size: &str, wait_s: u64) -> String {
    let kind = match form {
        Form::Plain => "lab",
        Form::Captcha => "cap",
        Form::Password => "pwd",
        Form::Refusing => "bad",
    };
    let mut code = format!("{kind}{}w{wait_s}", size.to_ascii_lowercase());
    assert!(code.len() <= 12, "{code}");
    while code.len() < 12 {
        code.push('z');
    }
    code
}

/// Parse a code into `(form, size, wait_s)`.
fn parse(code: &str) -> Option<(Form, String, u64)> {
    let form = match code.get(..3)? {
        "lab" => Form::Plain,
        "cap" => Form::Captcha,
        "pwd" => Form::Password,
        "bad" => Form::Refusing,
        _ => return None,
    };
    let (size, wait) = code[3..].trim_end_matches('z').split_once('w')?;
    let size = size.to_ascii_uppercase();
    crate::content::parse_size(&size)?;
    Some((form, size, wait.parse().ok()?))
}

/// Deterministic content seed for `code` (`content::fill`).
pub fn seed(code: &str) -> u64 {
    code.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn dl_token(code: &str, wait_s: u64) -> String {
    format!("1700000000.{wait_s}.{:016x}", seed(code))
}

/// Every request on FileKeeper's host names (`server::by_host`), `body` the request's.
#[allow(clippy::too_many_arguments)]
pub(crate) async fn handle(
    shared: Arc<Shared>,
    peer: SocketAddr,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: &[u8],
    host: &str,
    port: &str,
) -> Response {
    let path = uri.path().to_owned();
    let query = uri.query().map(str::to_owned);
    let entry = shared.begin(peer, &method, path.clone(), query.clone(), &headers, body);
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();

    match (host, segs.as_slice()) {
        // Initial file link `/<code>` or `/<code>/<name>`: 302 to `/download?f=<code>` with a cookie.
        (SITE, [code] | [code, _]) if parse(code).is_some() => {
            let loc = format!("http://{SITE}:{port}/download?f={code}");
            let cookie = format!("file_code={code}; Path=/");
            redirect_with_cookie(&loc, Some(&cookie), shared, entry)
        }
        // Download page `/download?f=<code>`: GET returns countdown HTML; POST returns 302 to CDN.
        (SITE, ["download"]) => {
            let code = query
                .as_deref()
                .and_then(|q| serde_urlencoded::from_str::<Vec<(String, String)>>(q).ok())
                .and_then(|q| q.into_iter().find(|(k, _)| k == "f"))
                .map(|(_, v)| v);
            let Some(code) = code else {
                return page(StatusCode::NOT_FOUND, NOT_FOUND, shared, entry);
            };
            let Some((form, _, wait_s)) = parse(&code) else {
                return page(StatusCode::NOT_FOUND, NOT_FOUND, shared, entry);
            };
            let expected_token = dl_token(&code, wait_s);
            if method == Method::POST {
                let fields: Vec<(String, String)> =
                    serde_urlencoded::from_bytes(body).unwrap_or_default();
                let field = |n: &str| fields.iter().find(|(k, _)| k == n).map(|(_, v)| v.as_str());
                let form_typed = headers
                    .get(header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok())
                    .is_some_and(|t| t.starts_with("application/x-www-form-urlencoded"));
                let taken = form == Form::Plain
                    && form_typed
                    && field("op") == Some("download2")
                    && field("id") == Some(code.as_str())
                    && field("dl_token") == Some(expected_token.as_str())
                    && field("down_direct") == Some("1");
                if taken {
                    let until = unix_ms() / 1000 + 600;
                    let loc = format!(
                        "http://{FILES}:{port}/f/{code}/Lab%20archive.rar?sig=lab&ex={until}&sig2=lab"
                    );
                    return redirect_with_cookie(&loc, None, shared, entry);
                }
            }
            let html = download_page(
                &code,
                wait_s,
                &expected_token,
                form == Form::Password,
                form == Form::Captcha,
            );
            page(StatusCode::OK, &html, shared, entry)
        }
        // CDN file server `edge01.fetchio.cc/f/<code>/<name>`: serves the file bytes.
        (FILES, ["f", code, _name]) => {
            let Some((_, size, _)) = parse(code) else {
                return page(StatusCode::NOT_FOUND, NOT_FOUND, shared, entry);
            };
            let q = format!("seed={}", seed(code));
            serve(shared, entry, &method, &size, Some(FILE_NAME), &q).await
        }
        _ => page(StatusCode::NOT_FOUND, NOT_FOUND, shared, entry),
    }
}

const NOT_FOUND: &str = "<!doctype html><title>FileKeeper</title><p>File not found.</p>";

/// Redacted fixture modeled on FileKeeper's real `/download?f=...` page (captured from a live
/// download with code, token, and file name redacted).
fn download_page(
    code: &str,
    wait_s: u64,
    token: &str,
    has_password: bool,
    has_captcha: bool,
) -> String {
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head><meta charset="utf-8"><title>FileKeeper - Download</title></head>
<body>
<div id="download-countdown" class="w-full"
     data-countdown="{wait_s}"
     data-code="{code}"
     data-referer=""
     data-rand=""
     data-dl-token="{token}"
     data-method=""
     data-has-password="{has_password}"
     data-has-captcha="{has_captcha}">
  <div class="flex flex-col items-center gap-3 text-slate-500">
    <span>Preparing download...</span>
  </div>
</div>
<script>
// Redacted download2 submission logic from FileKeeper download page
const fields = {{
    'op': 'download2',
    'id': '{code}',
    'rand': '',
    'dl_token': '{token}',
    'referer': '',
    'method_free': '',
    'down_direct': '1'
}};
</script>
</body>
</html>"#
    )
}

fn page(status: StatusCode, html: &str, shared: Arc<Shared>, mut entry: LogEntry) -> Response {
    let resp = (status, Html(html.to_owned())).into_response();
    let len = resp.body().size_hint().exact().unwrap_or(0);
    entry.body_len = len;
    entry.bytes_sent = len;
    shared.record(entry, status.as_u16(), "page");
    resp
}

fn redirect_with_cookie(
    location: &str,
    cookie: Option<&str>,
    shared: Arc<Shared>,
    mut entry: LogEntry,
) -> Response {
    let mut resp = StatusCode::FOUND.into_response();
    resp.headers_mut().insert(
        header::LOCATION,
        HeaderValue::from_str(location).expect("ascii"),
    );
    if let Some(c) = cookie {
        resp.headers_mut()
            .insert(header::SET_COOKIE, HeaderValue::from_str(c).expect("ascii"));
    }
    entry.body_len = 0;
    entry.bytes_sent = 0;
    shared.record(entry, StatusCode::FOUND.as_u16(), "redirect");
    resp
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_encode_form_size_and_wait() {
        let c = code(Form::Plain, "64K", 1);
        assert_eq!(c, "lab64kw1zzzz");
        assert_eq!(parse(&c), Some((Form::Plain, "64K".to_owned(), 1)));
        assert_eq!(
            parse(&code(Form::Captcha, "64K", 5)),
            Some((Form::Captcha, "64K".to_owned(), 5))
        );
        assert_eq!(parse("notvalidcode"), None);
    }
}
