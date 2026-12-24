//! Runs the compiled `healthcheck` binary against throwaway local servers.

use std::io::{Read, Write};
use std::net::TcpListener;
use std::process::{Command, Output};
use std::thread::{self, JoinHandle};

/// Serves one connection with a fixed raw response, then exits.
fn serve_once(response: &'static str) -> (u16, JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let handle = thread::spawn(move || {
        let (mut stream, _) = listener.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
        stream.write_all(response.as_bytes()).unwrap();
    });
    (port, handle)
}

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_healthcheck"))
        .args(args)
        .output()
        .unwrap()
}

/// A 200 response is healthy.
#[test]
fn exits_zero_when_server_replies_200() {
    let (port, server) = serve_once("HTTP/1.1 200 OK\r\ncontent-length: 0\r\n\r\n");
    let out = run(&[&format!("http://127.0.0.1:{port}/health")]);
    server.join().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// A 503 response is unhealthy and reported on stderr.
#[test]
fn exits_one_when_server_replies_503() {
    let (port, server) =
        serve_once("HTTP/1.1 503 Service Unavailable\r\ncontent-length: 0\r\n\r\n");
    let out = run(&[&format!("http://127.0.0.1:{port}/health")]);
    server.join().unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("503"));
}

/// A URL without a path requests `/` and still works.
#[test]
fn exits_zero_when_url_has_no_path() {
    let (port, server) = serve_once("HTTP/1.1 204 No Content\r\n\r\n");
    let out = run(&[&format!("http://127.0.0.1:{port}")]);
    server.join().unwrap();
    assert!(out.status.success(), "{out:?}");
}

/// A closed port is unhealthy for an HTTP target.
#[test]
fn exits_one_when_http_port_closed() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let out = run(&[&format!("http://127.0.0.1:{port}/health")]);
    assert_eq!(out.status.code(), Some(1));
}

/// A plain `host:port` target is healthy when the port accepts connections.
#[test]
fn exits_zero_when_tcp_port_open() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    let out = run(&[&format!("127.0.0.1:{port}")]);
    assert!(out.status.success(), "{out:?}");
}

/// A plain `host:port` target is unhealthy when the port is closed.
#[test]
fn exits_one_when_tcp_port_closed() {
    let port = {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let out = run(&[&format!("127.0.0.1:{port}")]);
    assert_eq!(out.status.code(), Some(1));
}

/// Without an argument the probe fails and prints usage.
#[test]
fn exits_one_with_usage_when_no_argument() {
    let out = run(&[]);
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&out.stderr).contains("usage:"));
}
