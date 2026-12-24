//! Healthcheck probe for the distroless images (no shell or curl there).
//! `healthcheck http://host:port/path` needs a 2xx; `healthcheck host:port` needs an open port.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream, ToSocketAddrs};
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// Total time for the whole probe (connect, send, read). Kept under the 5s Compose
/// healthcheck timeout so the probe fails with its own clear message first.
const TIMEOUT: Duration = Duration::from_secs(3);

/// Probes the target given as the first argument and exits 0 if healthy, 1 otherwise.
fn main() -> ExitCode {
    let Some(target) = std::env::args().nth(1) else {
        eprintln!("usage: healthcheck <http://host:port/path | host:port>");
        return ExitCode::FAILURE;
    };

    // A `http://` prefix means an HTTP check; anything else is a plain TCP connect.
    let result = match target.strip_prefix("http://") {
        Some(rest) => check_http(rest),
        None => connect(&target, Instant::now() + TIMEOUT).map(drop),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("unhealthy: {target}: {err}");
            ExitCode::FAILURE
        }
    }
}

/// Sends `GET <path>` and accepts any 2xx status. `rest` is `host:port/path`.
fn check_http(rest: &str) -> Result<(), String> {
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };

    let deadline = Instant::now() + TIMEOUT;
    let mut stream = connect(host, deadline)?;

    // HTTP/1.0 with Connection: close, so the server ends the response and we can read to EOF.
    let request = format!("GET {path} HTTP/1.0\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .set_write_timeout(Some(remaining(deadline)?))
        .map_err(|e| e.to_string())?;
    stream
        .write_all(request.as_bytes())
        .map_err(|e| e.to_string())?;

    // Read until the status line is complete; it can arrive split across TCP segments.
    // Capped at 512 bytes so a large body can't stall the probe.
    let mut buf = [0u8; 512];
    let mut n = 0;
    while n < buf.len() && !buf[..n].contains(&b'\n') {
        stream
            .set_read_timeout(Some(remaining(deadline)?))
            .map_err(|e| e.to_string())?;
        match stream.read(&mut buf[n..]).map_err(|e| e.to_string())? {
            0 => break,
            k => n += k,
        }
    }
    check_status(&String::from_utf8_lossy(&buf[..n]))
}

/// Accepts a response whose status line has a 2xx code, e.g. "HTTP/1.1 200 OK".
fn check_status(response: &str) -> Result<(), String> {
    let status_line = response.lines().next().unwrap_or_default();
    match status_line.split_whitespace().nth(1) {
        Some(code) if code.len() == 3 && code.starts_with('2') => Ok(()),
        Some(code) => Err(format!("HTTP status {code}")),
        None => Err(format!("invalid response: {status_line:?}")),
    }
}

/// Connects to `host:port`, trying every resolved address (e.g. `localhost` may give `::1`
/// first while the service listens on IPv4 only) until `deadline`.
fn connect(host: &str, deadline: Instant) -> Result<TcpStream, String> {
    let addrs: Vec<SocketAddr> = host
        .to_socket_addrs()
        .map_err(|e| format!("bad address: {e}"))?
        .collect();
    let mut last = String::from("address did not resolve");
    for addr in addrs {
        match TcpStream::connect_timeout(&addr, remaining(deadline)?) {
            Ok(stream) => return Ok(stream),
            Err(e) => last = format!("{addr}: {e}"),
        }
    }
    Err(last)
}

/// Time left until `deadline`, or an error once it has passed.
fn remaining(deadline: Instant) -> Result<Duration, String> {
    deadline
        .checked_duration_since(Instant::now())
        .filter(|d| !d.is_zero())
        .ok_or_else(|| format!("timed out after {}s", TIMEOUT.as_secs()))
}

/// Unit tests for the status-line parser.
#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;
