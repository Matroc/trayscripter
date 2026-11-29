//! The control server's request path without the app behind it: a real loopback
//! connection, a real token, and a sink that answers instead of an event loop.
//!
//! This is what the `events::Sink` seam exists for. The token check, the
//! one-JSON-line protocol and the reply plumbing used to be reachable only from
//! a running binary, so a change to any of them was tested by hand or not at
//! all.

use std::io::{BufRead, BufReader, Write};
use std::sync::mpsc;
use std::sync::Arc;

use trayscripter::control::{ControlRequest, ControlResponse, ControlServer};
use trayscripter::events::{Sink, UserEvent};

/// A sink that hands the event to the test rather than to a run loop.
struct Recorder(mpsc::Sender<UserEvent>);

impl Sink for Recorder {
    fn send_event(&self, event: UserEvent) -> bool {
        self.0.send(event).is_ok()
    }
}

fn endpoint_file(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "trayscripter-control-{name}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("a temporary directory");
    dir.join("ui-endpoint.json")
}

/// Send one JSON line and read the one JSON line back.
fn ask(addr: &str, request: String) -> String {
    let mut stream = std::net::TcpStream::connect(addr).expect("connect");
    stream.write_all(request.as_bytes()).expect("write");
    stream.write_all(b"\n").expect("write");
    let mut reader = BufReader::new(stream);
    let mut line = String::new();
    reader.read_line(&mut line).expect("read");
    line
}

#[test]
fn a_request_reaches_the_loop_and_its_reply_is_returned() {
    let (tx, rx) = mpsc::channel();
    let server = ControlServer::start_in(&endpoint_file("reply"), Arc::new(Recorder(tx)))
        .expect("the server starts");
    let endpoint = server.endpoint();

    let addr = endpoint.addr.clone();
    let token = endpoint.token.clone();
    let client = std::thread::spawn(move || {
        ask(
            &addr,
            format!("{{\"token\":\"{token}\",\"request\":{{\"type\":\"snapshot\"}}}}"),
        )
    });

    let event = rx
        .recv_timeout(std::time::Duration::from_secs(5))
        .expect("the loop is asked");
    match event {
        UserEvent::Control { request, reply } => {
            assert!(matches!(request, ControlRequest::Snapshot));
            reply
                .send(ControlResponse::Error {
                    message: "answered by the test".to_string(),
                })
                .expect("the server still waits");
        }
        _ => panic!("expected one control request"),
    }

    let line = client.join().expect("the client finishes");
    assert!(line.contains("answered by the test"), "{line}");
}

#[test]
fn a_wrong_token_is_refused_before_the_loop_is_asked() {
    let (tx, rx) = mpsc::channel();
    let server = ControlServer::start_in(&endpoint_file("token"), Arc::new(Recorder(tx)))
        .expect("the server starts");
    let endpoint = server.endpoint();

    let line = ask(
        &endpoint.addr,
        "{\"token\":\"not-the-token\",\"request\":{\"type\":\"snapshot\"}}".to_string(),
    );
    assert!(line.contains("invalid token"), "{line}");
    assert!(
        rx.recv_timeout(std::time::Duration::from_millis(200))
            .is_err(),
        "a refused request must not reach the loop"
    );
}
