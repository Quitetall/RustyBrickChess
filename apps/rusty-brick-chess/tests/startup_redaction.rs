//! Exercise the actual startup log without using a real model or credential.
#[test]
fn startup_omits_endpoint_details() {
    use std::{
        process::{Command, Stdio},
        time::Duration,
    };
    let dir = tempfile::tempdir().unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_rusty-brick-chess"))
        .env("RBC_ADDR", "127.0.0.1:0")
        .env("RBC_DATA", dir.path())
        .env("RBC_DB", dir.path().join("club.db"))
        .env(
            "MODEL_URL",
            "http://canary-user:canary-pass@127.0.0.1:1/canary-path?token=canary-query",
        )
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let reader = std::thread::spawn(move || {
        use std::io::BufRead;
        let mut lines = String::new();
        for line in std::io::BufReader::new(&mut stdout)
            .lines()
            .map_while(Result::ok)
        {
            lines.push_str(&line);
            if line.contains("Model endpoint configured: true") {
                let _ = tx.send(());
            }
        }
        lines
    });
    let ready = rx.recv_timeout(Duration::from_secs(15));
    let _ = child.kill();
    let output = child.wait_with_output().unwrap();
    let log = reader.join().unwrap() + &String::from_utf8_lossy(&output.stderr);
    assert!(ready.is_ok(), "missing configuration status");
    assert!(!log.contains("canary-"));
}
