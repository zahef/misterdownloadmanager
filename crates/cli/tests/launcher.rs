//! The launcher, end to end: it runs the app's program from its own folder with `--cli` (on
//! Windows with its process id), the same arguments, input and output, and ends with its exit
//! code. This test's own program stands in for the app's, copied next to a copy of the launcher
//! (`harness = false`: it has its own `main`, which answers when the launcher starts it). Any
//! command but `get` it runs as the app's program does, for [`the_apps_answers`].

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Command, ExitCode, Stdio};

const LAUNCHER: &str = env!("CARGO_BIN_EXE_misterdownloadmanager-cli");

fn main() -> ExitCode {
    if let Some(launch) = mdm_cli::launched(std::env::args_os().collect()) {
        if launch.args.first().is_some_and(|a| a != "get") {
            // The commands outgrow Windows' 1 MB main stack in a debug build, as in the app.
            return std::thread::Builder::new()
                .stack_size(16 << 20)
                .spawn(move || mdm_cli::main(launch.args))
                .unwrap()
                .join()
                .unwrap();
        }
        let mut input = String::new();
        std::io::stdin().read_to_string(&mut input).unwrap();
        println!("args {:?}", launch.args);
        println!("launcher {:?}", launch.launcher);
        println!("input {input}");
        eprintln!("an error");
        std::process::exit(7);
    }

    let dir = tempfile::tempdir().unwrap();
    let exe = std::env::consts::EXE_SUFFIX;
    let launcher = dir.path().join(format!("misterdownloadmanager-cli{exe}"));
    let program = dir.path().join(format!("misterdownloadmanager{exe}"));
    std::fs::copy(LAUNCHER, &launcher).unwrap();
    std::fs::copy(std::env::current_exe().unwrap(), &program).unwrap();

    let mut child = Command::new(&launcher)
        .args(["get", "a b", "--json"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let pid = child.id();
    child.stdin.take().unwrap().write_all(b"typed").unwrap();
    let out = child.wait_with_output().unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(7), "{stdout}");
    assert!(
        stdout.contains(r#"args ["get", "a b", "--json"]"#),
        "{stdout}"
    );
    // Windows: the launcher waits for the program, which knows it; elsewhere it became it.
    let expected = if cfg!(windows) { Some(pid) } else { None };
    assert!(
        stdout.contains(&format!("launcher {expected:?}")),
        "{stdout}"
    );
    assert!(stdout.contains("input typed"), "{stdout}");
    assert_eq!(String::from_utf8_lossy(&out.stderr).trim(), "an error");

    the_apps_answers(&launcher);

    // Without the app's program: a failure, as the commands report one.
    std::fs::remove_file(&program).unwrap();
    let out = Command::new(&launcher)
        .args(["--json", "status"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let stdout = String::from_utf8_lossy(&out.stdout);
    let e: serde_json::Value = serde_json::from_str(stdout.trim()).unwrap();
    assert!(
        e["error"].as_str().unwrap().contains("isn't next to"),
        "{e}"
    );
    let out = Command::new(&launcher).arg("status").output().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).starts_with("Error: "));
    println!("launcher: ok");
    ExitCode::SUCCESS
}

/// What the running app answers, as a script sees it (docs/command-line.md): its JSON as it is,
/// and the channel's own words (`busy`, `timeout`, ...), which mean the app gave no answer, as a
/// failure: exit code 1 and why, `{"error"}` with `--json`.
fn the_apps_answers(launcher: &Path) {
    // The command `args` run against a channel that gives each connection the next of `answers`.
    let run = |args: &[&str], answers: &'static [&'static str]| {
        let data = tempfile::tempdir().unwrap();
        let app = std::net::TcpListener::bind(("127.0.0.1", 0)).unwrap();
        let port = app.local_addr().unwrap().port();
        std::fs::write(
            data.path().join("ipc.json"),
            format!(r#"{{"port":{port},"token":"t"}}"#),
        )
        .unwrap();
        std::thread::spawn(move || {
            for answer in answers {
                let (mut conn, _) = app.accept().unwrap();
                let mut line = String::new();
                BufReader::new(&conn).read_line(&mut line).unwrap();
                conn.write_all(answer.as_bytes()).unwrap();
            }
        });
        let out = Command::new(launcher)
            .args(args)
            .env("MDM_DATA_DIR", data.path())
            .output()
            .unwrap();
        (
            out.status.code(),
            String::from_utf8(out.stdout).unwrap(),
            String::from_utf8(out.stderr).unwrap(),
        )
    };

    let mut taken_for_done = Vec::new();
    for (word, why) in [
        ("busy\n", "nothing was done"),
        ("denied\n", "refused the request"),
        ("gone\n", "is closing"),
        ("too-large\n", "too large"),
        ("timeout\n", "may still"),
        // The app ended with the request in hand.
        ("", "without an answer"),
    ] {
        // `pair-with` asks again after a `timeout` (below), until its time is over.
        let answers: &'static [&'static str] = vec![word].leak();
        for args in [
            &["pause", "3"][..],
            &["status"],
            &["status", "--id", "3"],
            &["pair"],
            &["pair-with", "192.0.2.1", "12345678"],
        ] {
            if args[0] == "pair-with" && word == "timeout\n" {
                continue;
            }
            let (code, out, err) = run(args, answers);
            let text = code == Some(1) && out.is_empty() && err.contains(why);
            let (code, json, _) = run(&[&["--json"], args].concat(), answers);
            let error = serde_json::from_str::<serde_json::Value>(&json)
                .ok()
                .and_then(|v| v["error"].as_str().map(|e| e.contains(why)));
            if !text || code != Some(1) || error != Some(true) {
                taken_for_done.push(format!(
                    "{word:?} {args:?}: {code:?} {out:?} {err:?} {json:?}"
                ));
            }
        }
    }
    assert!(taken_for_done.is_empty(), "{taken_for_done:#?}");

    // Answers of the app itself stay as they are.
    const DONE: &str = r#"{"done":[3],"skipped":[]}"#;
    let (code, out, _) = run(&["pause", "3"], &[DONE]);
    assert_eq!((code, out.trim()), (Some(0), DONE));
    let (code, out, _) = run(&["add", "http://127.0.0.1/a.zip"], &["ok\n"]);
    assert_eq!((code, out.trim()), (Some(0), "ok"));
    const OFF: &str = r#"{"error":"off","code":"api-off"}"#;
    let (code, out, err) = run(&["status"], &[OFF]);
    assert_eq!((code, out.trim(), err.trim()), (Some(1), OFF, ""));

    // A pairing goes on while the app has no time to answer: `timeout` for the command itself
    // means it has it, and how it goes is asked again.
    const PAIRING: &str = r#"{"paired":[],"found":[],"pairing":"pairing"}"#;
    const PAIRED: &str = r#"{"paired":[],"found":[],"pairing":"paired"}"#;
    for answers in [
        &[PAIRING, "busy\n", "timeout\n", PAIRED][..],
        &["timeout\n", PAIRING, PAIRED],
    ] {
        let (code, out, _) = run(&["pair-with", "192.0.2.1", "12345678"], answers);
        assert_eq!((code, out.trim()), (Some(0), PAIRED), "{answers:?}");
    }
}
