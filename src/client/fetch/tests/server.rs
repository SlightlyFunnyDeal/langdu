//! A server on this machine, which answers a range as a test asks.

use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex};
use std::thread;

use flate2::write::GzEncoder;

/// Whether the server honours a `Range` header.
#[derive(Clone, Copy)]
pub(super) enum Ranges {
    Honoured,
    Ignored,
    /// Honoured, but to a client that accepts gzip the body is sent gzipped
    /// and the range counted in its compressed bytes, as Hugging Face does
    /// with a small JSON file.
    Compressed,
    /// Answered from the file's first byte, whatever the range asks.
    Misplaced,
    /// Half of what was asked for is sent, then nothing, the connection held
    /// open.
    Silent,
}

/// A server answering every request with `body`, recording the `Range`
/// each one asked for.
pub(super) fn serve(body: Vec<u8>, ranges: Ranges) -> (String, Arc<Mutex<Vec<Option<String>>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let url = format!("http://{}/file", listener.local_addr().expect("an address"));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&asked);
    thread::spawn(move || {
        let mut silent = Vec::new();
        for stream in listener.incoming().flatten() {
            let (range, gzip) = asked_of(&stream);
            seen.lock()
                .expect("the record")
                .push(range.map(|from| format!("bytes={from}-")));
            let (head, rest) = answer_to(&body, range, ranges, gzip);
            let mut writing = &stream;
            let _ = writing.write_all(head.as_bytes());
            if matches!(ranges, Ranges::Silent) {
                let _ = writing.write_all(&rest[..rest.len() / 2]);
                silent.push(stream);
                continue;
            }
            let _ = writing.write_all(&rest);
        }
    });
    (url, asked)
}

/// What the server sends a request for the bytes from `range` on, if it
/// names a range: the head, and the bytes after it. A range past the end is
/// not satisfiable, as a real server answers one.
fn answer_to(body: &[u8], range: Option<usize>, ranges: Ranges, gzip: bool) -> (String, Vec<u8>) {
    let gzipped = matches!(ranges, Ranges::Compressed) && gzip;
    let (sent, encoding) = if gzipped {
        (gzipped_bytes(body), "Content-Encoding: gzip\r\n")
    } else {
        (body.to_vec(), "")
    };
    let length = sent.len();
    let last = length.saturating_sub(1);
    let (status, from, said) = match (range, ranges) {
        (_, Ranges::Ignored) | (None, _) => ("200 OK", 0, String::new()),
        (Some(from), _) if from >= length => (
            "416 Range Not Satisfiable",
            length,
            format!("Content-Range: bytes */{length}\r\n"),
        ),
        (Some(_), Ranges::Misplaced) => (
            "206 Partial Content",
            0,
            format!("Content-Range: bytes 0-{last}/{length}\r\n"),
        ),
        (Some(from), _) => (
            "206 Partial Content",
            from,
            format!("Content-Range: bytes {from}-{last}/{length}\r\n"),
        ),
    };
    let rest = sent[from..].to_vec();
    let head = format!(
        "HTTP/1.1 {status}\r\n{encoding}{said}Content-Length: {}\r\nConnection: close\r\n\r\n",
        rest.len()
    );
    (head, rest)
}

/// Where a request's `Range` starts, if it has one, and whether it accepts
/// gzip.
fn asked_of(stream: &TcpStream) -> (Option<usize>, bool) {
    let mut reader = BufReader::new(stream);
    let mut range = None;
    let mut gzip = false;
    let mut line = String::new();
    while reader.read_line(&mut line).is_ok_and(|read| read > 2) {
        let header = line.to_ascii_lowercase();
        if let Some(value) = header.strip_prefix("range: bytes=") {
            range = value
                .trim()
                .strip_suffix('-')
                .and_then(|from| from.parse::<usize>().ok());
        }
        gzip |= header.starts_with("accept-encoding:") && header.contains("gzip");
        line.clear();
    }
    (range, gzip)
}

/// `bytes` gzipped.
fn gzipped_bytes(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(bytes).expect("compressed");
    encoder.finish().expect("compressed")
}
