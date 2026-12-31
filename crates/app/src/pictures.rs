//! Pictures by their address (posters, actors' photos, a torrent's cover), made small: kept on the
//! disk, so a page seen before is there at once, and fetched through MDM's own network settings
//! over connections that stay open, as most of a page's come from one server.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};

/// The largest a picture is shown.
const SIZE: [u32; 2] = [300, 450];
/// How long a picture is kept, and how many are.
const OLDEST: Duration = Duration::from_secs(30 * 24 * 3600);
const MOST: usize = 3000;
/// How long a client is used: a proxy's script or the system's proxy may say otherwise later.
const CLIENT: Duration = Duration::from_secs(300);

/// The picture at `url`.
pub async fn small(url: &str) -> Result<egui::ColorImage, String> {
    let file = folder().map(|dir| file_of(dir, url));
    if let Some(file) = file.clone() {
        let kept = tokio::task::spawn_blocking(move || read(&std::fs::read(file).ok()?).ok());
        if let Ok(Some((img, _))) = kept.await {
            return Ok(img);
        }
    }
    // A Board scrolled fast wants hundreds: a few at a time.
    static FEW: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(24);
    let one = FEW.acquire().await;
    let bytes = mdm_tools::cover::fetch_by(&client(url)?, url).await?;
    drop(one);
    let made = tokio::task::spawn_blocking(move || {
        let (img, small) = read(&bytes)?;
        if let Some(file) = file {
            keep(&file, &small);
        }
        Ok(img)
    });
    made.await.map_err(|e| e.to_string())?
}

fn read(bytes: &[u8]) -> Result<(egui::ColorImage, image::DynamicImage), String> {
    let img = image::load_from_memory(bytes).map_err(|e| e.to_string())?;
    let small = if img.width() > SIZE[0] || img.height() > SIZE[1] {
        img.thumbnail(SIZE[0], SIZE[1])
    } else {
        img
    };
    let rgba = small.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    let shown = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
    Ok((shown, small))
}

/// Written beside its place and moved there: one cut short is never read.
fn keep(file: &Path, img: &image::DynamicImage) {
    let mut body = std::io::Cursor::new(Vec::new());
    let made = if img.color().has_alpha() {
        img.write_to(&mut body, image::ImageFormat::Png)
    } else {
        let rgb = image::DynamicImage::from(img.to_rgb8());
        rgb.write_to(&mut body, image::ImageFormat::Jpeg)
    };
    let part = file.with_extension("part");
    let done = made.map_err(std::io::Error::other).and_then(|()| {
        std::fs::write(&part, body.into_inner())?;
        std::fs::rename(&part, file)
    });
    if let Err(e) = done {
        tracing::debug!("a picture can't be kept on the disk: {e}");
    }
}

fn file_of(dir: &Path, url: &str) -> PathBuf {
    use md5::Digest;
    let name = md5::Md5::digest(url.as_bytes());
    let name: String = name.iter().map(|b| format!("{b:02x}")).collect();
    dir.join(format!("{name}.pic"))
}

/// Where they are kept; tests keep none.
fn folder() -> Option<&'static PathBuf> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    let dir = DIR.get_or_init(|| {
        if cfg!(test) {
            return None;
        }
        let dir = mdm_ipc::data_dir()?.join("addon-cache").join("pictures");
        std::fs::create_dir_all(&dir).ok()?;
        let of = dir.clone();
        crate::launch::spawn("old-pictures", move || sweep(&of, MOST));
        Some(dir)
    });
    dir.as_ref()
}

/// Removes the pictures kept too long, and the oldest beyond `most`.
fn sweep(dir: &Path, most: usize) {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut all: Vec<(SystemTime, PathBuf)> = all
        .filter_map(|f| Some((f.metadata().ok()?.modified().ok()?, f.path())))
        .collect();
    all.sort_unstable_by(|a, b| b.cmp(a));
    for (n, (at, file)) in all.iter().enumerate() {
        if n >= most || at.elapsed().unwrap_or_default() > OLDEST {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// The client for `url`'s server, the same one while the network settings are the same.
pub fn client(url: &str) -> Result<reqwest::Client, String> {
    type Clients = HashMap<String, (std::time::Instant, reqwest::Client)>;
    static CLIENTS: OnceLock<Mutex<Clients>> = OnceLock::new();
    let at = url::Url::parse(url).map_err(|e| e.to_string())?;
    let net = crate::settings::own_net();
    let key = format!("{} {net:?}", at.origin().ascii_serialization());
    let clients = CLIENTS.get_or_init(Mutex::default);
    if let Some((made, client)) = clients.lock().unwrap().get(&key)
        && made.elapsed() < CLIENT
    {
        return Ok(client.clone());
    }
    let client = mdm_engine::http_client(&net, &at).map_err(|e| e.to_string())?;
    let mut clients = clients.lock().unwrap();
    clients.retain(|_, (made, _)| made.elapsed() < CLIENT);
    clients.insert(key, (std::time::Instant::now(), client.clone()));
    Ok(client)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_kept_small_and_read_again() {
        let dir = tempfile::tempdir().unwrap();
        for (alpha, name) in [(false, "a"), (true, "b")] {
            let img = image::DynamicImage::new_rgba8(900, 1350);
            let img = if alpha { img } else { img.to_rgb8().into() };
            let mut body = std::io::Cursor::new(Vec::new());
            img.write_to(&mut body, image::ImageFormat::Png).unwrap();
            let (shown, small) = read(&body.into_inner()).unwrap();
            assert_eq!(shown.size, [300, 450]);
            let file = file_of(dir.path(), name);
            keep(&file, &small);
            let (again, _) = read(&std::fs::read(&file).unwrap()).unwrap();
            assert_eq!(again.size, [300, 450]);
        }
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 2);
        sweep(dir.path(), 1);
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);
    }

    /// Two pictures of one server come over one connection.
    #[test]
    fn a_server_s_connection_stays_open() {
        use std::io::{Read, Write};
        let mut png = std::io::Cursor::new(Vec::new());
        let img = image::DynamicImage::new_rgb8(4, 4);
        img.write_to(&mut png, image::ImageFormat::Png).unwrap();
        let png = png.into_inner();
        let server = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = server.local_addr().unwrap();
        let served = std::thread::spawn(move || {
            let (mut s, _) = server.accept().unwrap();
            for _ in 0..2 {
                assert!(s.read(&mut [0; 4096]).unwrap() > 0);
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", png.len());
                s.write_all(head.as_bytes()).unwrap();
                s.write_all(&png).unwrap();
            }
        });
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async {
            for n in 0..2 {
                let url = format!("http://{at}/{n}.png");
                let got = tokio::time::timeout(Duration::from_secs(20), small(&url)).await;
                assert_eq!(got.expect("over the open one").unwrap().size, [4, 4]);
            }
        });
        served.join().unwrap();
    }
}
