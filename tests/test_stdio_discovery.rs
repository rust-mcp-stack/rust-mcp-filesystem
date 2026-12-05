//! Regression test for issue #104: a client probing with `server/discover`
//! before `initialize` must receive a JSON-RPC response instead of silence.
//!
//! Before the SDK fix, the server dropped every handler error received while
//! it was not initialized, so this test timed out waiting for stdout.

use std::io::{BufRead, BufReader, Write};
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const DISCOVER_REQUEST: &str = r#"{"jsonrpc":"2.0","id":42,"method":"server/discover","params":{"_meta":{"protocolVersion":"2026-07-28"}}}"#;

#[test]
fn responds_to_server_discover_before_initialize() {
    let dir = tempfile::tempdir().expect("failed to create temp dir");

    let mut child = Command::new(env!("CARGO_BIN_EXE_rust-mcp-filesystem"))
        .arg("-w")
        .arg(dir.path())
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("failed to spawn rust-mcp-filesystem");

    {
        let stdin = child.stdin.as_mut().expect("child stdin");
        writeln!(stdin, "{DISCOVER_REQUEST}").expect("failed to write discover request");
        stdin.flush().expect("failed to flush stdin");
    }

    let stdout = child.stdout.take().expect("child stdout");
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        let result = reader.read_line(&mut line);
        let _ = tx.send(result.map(|_| line));
    });

    let line = match rx.recv_timeout(Duration::from_secs(5)) {
        Ok(Ok(line)) => line,
        Ok(Err(error)) => panic!("failed to read server stdout: {error}"),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait();
            panic!("server wrote no JSON-RPC response within 5s (pre-initialize drop, issue #104)");
        }
    };

    let _ = child.kill();
    let _ = child.wait();

    let response: serde_json::Value =
        serde_json::from_str(line.trim()).expect("stdout was not valid JSON");

    assert_eq!(
        response["id"], 42,
        "response id does not match request: {response}"
    );
    assert!(
        response.get("error").is_some() || response.get("result").is_some(),
        "expected a result or error response, got: {response}"
    );
    assert_eq!(
        response["error"]["code"], -32601,
        "expected METHOD_NOT_FOUND for server/discover on the legacy 1.x server: {response}"
    );
}
