//! #3398: a file opened from Mullvad Browser reaches the open MDM (`mdm_ipc::restore_env`).
#![cfg(target_os = "linux")]

use std::io::{BufRead, BufReader, Write};

#[test]
fn a_file_opened_from_a_browser_with_a_home_of_its_own_reaches_the_open_app() {
    let home = tempfile::tempdir().unwrap();
    let data = home.path().join(".local/share/misterdownloadmanager");
    std::fs::create_dir_all(&data).unwrap();
    let app = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let ipc = serde_json::json!({ "port": app.local_addr().unwrap().port(), "token": "t0k3n" });
    std::fs::write(data.join("ipc.json"), ipc.to_string()).unwrap();
    let browsers = "/dev/null/browser";
    let mut mdm = std::process::Command::new(env!("CARGO_BIN_EXE_misterdownloadmanager"))
        .args(["/tmp/show.torrent", "/exit"]) // `/exit`: it never becomes the app here
        .env("HOME", browsers)
        .env("BB_ORIGINAL_HOME", home.path())
        .env("FONTCONFIG_PATH", browsers)
        .env("FONTCONFIG_FILE", browsers)
        .env("GSETTINGS_BACKEND", browsers)
        .env_remove("TOR_CONTROL_PASSWD")
        .env_remove("XDG_DATA_HOME")
        .env_remove("MDM_DATA_DIR")
        .spawn()
        .unwrap();
    let env = format!("/proc/{}/environ", mdm.id());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let (mut conn, _) = app.accept().unwrap();
        let mut line = String::new();
        BufReader::new(&conn).read_line(&mut line).unwrap();
        let env = std::fs::read_to_string(env).unwrap();
        tx.send((line, env)).unwrap();
        conn.write_all(b"ok\n").unwrap();
    });
    assert!(mdm.wait().unwrap().success());
    let (got, env) = rx.try_recv().expect("nothing reached the open app");
    assert!(got.contains("/tmp/show.torrent"), "{got}");
    let left: Vec<_> = env.split('\0').filter(|v| v.ends_with(browsers)).collect();
    assert!(left.is_empty(), "still the browser's: {left:?}");
    assert!(env.contains("PATH="), "the user's other variables are gone");
}
