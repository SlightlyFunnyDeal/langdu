//! One file downloaded: through a part, resumed where a download was cut
//! short, and checked against its pin before it takes the file's name.

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, BufWriter, Read, Write};
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rust_i18n::t;
use sha2::{Digest, Sha256};

use super::{PART, unfetchable, unwritable};

/// What the requests say they come from, naming nobody.
const USER_AGENT: &str = "langdu";

/// How long a server may take to answer at all; a download itself takes as
/// long as it takes.
const CONNECT_TIMEOUT: Duration = Duration::from_secs(30);

/// How long a server may go without sending anything, which a connection
/// that has died does for good.
const SILENCE_TIMEOUT: Duration = Duration::from_secs(30);

/// How much is copied between two looks at whether to stop.
const CHUNK: usize = 64 * 1024;

/// The HTTP statuses a resumed download is answered with: the rest of the
/// file, or nothing, the part being whole already.
const PARTIAL_CONTENT: u16 = 206;
const RANGE_NOT_SATISFIABLE: u16 = 416;

/// What a download looks at as it goes, and what it tells.
pub(super) struct Watch<'a> {
    /// Set to stop it.
    pub(super) stop: &'a AtomicBool,
    /// Told how much of the file is held, each time more is.
    pub(super) told: &'a mut dyn FnMut(u64),
}

/// The one agent every file is fetched through.
pub(super) fn agent() -> ureq::Agent {
    agent_waiting(SILENCE_TIMEOUT)
}

/// The same, giving up on a server silent for `silence`.
pub(super) fn agent_waiting(silence: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_connect(Some(CONNECT_TIMEOUT))
        .timeout_per_read(Some(silence))
        // A range then counts the bytes a part holds: Hugging Face counts one
        // on a compressed answer in compressed bytes.
        .accept_encoding("identity")
        .tls_config(crate::client::tls())
        .build()
        .into()
}

/// Downloads `url` to `to` unless it is there, and holds the bytes `pin`
/// names where it is pinned, resuming a part left by a download cut short,
/// and answers whether it downloaded anything. Stopped by `watch`, it leaves
/// a part to resume.
pub(super) fn download(
    agent: &ureq::Agent,
    url: &str,
    to: &Path,
    pin: Option<&str>,
    mut watch: Watch<'_>,
) -> Result<bool, String> {
    if to.is_file() {
        match pin {
            // A release the manifest no longer pins, which a newer takes the
            // place of.
            Some(pin) if digest(to, watch.stop)? != pin => {
                fs::remove_file(to).map_err(|error| unwritable(to, &error))?;
            }
            _ => return Ok(false),
        }
    }
    if let Some(dir) = to.parent() {
        fs::create_dir_all(dir).map_err(|error| unwritable(dir, &error))?;
    }
    let part = to.with_added_extension(PART);
    let have = fs::metadata(&part).map_or(0, |held| held.len());
    let (body, is_rest) = match answered(agent, url, have)? {
        Answer::Held => {
            verified(&part, url, pin, watch.stop)?;
            fs::rename(&part, to).map_err(|error| unwritable(to, &error))?;
            return Ok(true);
        }
        Answer::Rest(body) => (body, true),
        Answer::Whole(body) => (body, false),
    };
    let file = OpenOptions::new()
        .create(true)
        .write(true)
        .append(is_rest)
        .truncate(!is_rest)
        .open(&part)
        .map_err(|error| unwritable(&part, &error))?;
    let mut written = BufWriter::new(file);
    let held = if is_rest { have } else { 0 };
    let put = |bytes: &[u8]| written.write_all(bytes);
    copied(&mut body.into_reader(), put, held, &mut watch)
        .map_err(|error| unfetchable(url, &error))?;
    written
        .into_inner()
        .map_err(|error| unwritable(&part, error.error()))?;
    verified(&part, url, pin, watch.stop)?;
    fs::rename(&part, to).map_err(|error| unwritable(to, &error))?;
    Ok(true)
}

/// Hands `put` what `from` has after the `held` bytes already there, a chunk at
/// a time, until it ends or is to stop, which is an error.
fn copied(
    from: &mut impl Read,
    mut put: impl FnMut(&[u8]) -> io::Result<()>,
    mut held: u64,
    watch: &mut Watch<'_>,
) -> io::Result<()> {
    let mut chunk = vec![0; CHUNK];
    loop {
        if watch.stop.load(Ordering::Relaxed) {
            return Err(io::Error::other(t!("download.stopped").into_owned()));
        }
        let read = match from.read(&mut chunk) {
            Ok(0) => return Ok(()),
            Ok(read) => read,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        put(&chunk[..read])?;
        held += read as u64;
        (watch.told)(held);
    }
}

/// What a server answers a download whose part holds `have` bytes.
enum Answer {
    /// The bytes after the part.
    Rest(ureq::Body),
    /// The whole file, which the part is written over with.
    Whole(ureq::Body),
    /// Nothing: the part is the whole file.
    Held,
}

/// Asks for `url` from byte `have` on, or whole where `have` is 0. An answer
/// whose `Content-Range` does not fit the part, a range from another byte or
/// a file of another length, is asked for again whole, as is one from a
/// server that ignores the range.
fn answered(agent: &ureq::Agent, url: &str, have: u64) -> Result<Answer, String> {
    let mut request = agent.get(url).header("User-Agent", USER_AGENT);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = request
        .config()
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|error| unfetchable(url, &error))?;
    let status = response.status().as_u16();
    let (start, length) = content_range(&response);
    match status {
        PARTIAL_CONTENT if have > 0 && start == Some(have) => {
            Ok(Answer::Rest(response.into_body()))
        }
        RANGE_NOT_SATISFIABLE if have > 0 && length == Some(have) => Ok(Answer::Held),
        PARTIAL_CONTENT | RANGE_NOT_SATISFIABLE if have > 0 => answered(agent, url, 0),
        200..=299 => Ok(Answer::Whole(response.into_body())),
        _ => Err(unfetchable(url, &ureq::Error::StatusCode(status))),
    }
}

/// Where an answer's `Content-Range` starts, and the whole file's length:
/// `bytes 1000-4095/4096`, or `bytes */4096` for a range past its end.
fn content_range(response: &ureq::http::Response<ureq::Body>) -> (Option<u64>, Option<u64>) {
    let Some((span, length)) = response
        .headers()
        .get("content-range")
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.strip_prefix("bytes "))
        .and_then(|value| value.split_once('/'))
    else {
        return (None, None);
    };
    let start = span
        .split_once('-')
        .and_then(|(start, _)| start.parse().ok());
    (start, length.parse().ok())
}

/// Checks the whole `part` downloaded from `url` against `pin`, its SHA-256 in
/// lowercase hex, and deletes it if it is another file, so the next fetch
/// starts over rather than resuming a file that is not the one pinned. The
/// part is read again whole, which also covers one resumed across runs.
fn verified(part: &Path, url: &str, pin: Option<&str>, stop: &AtomicBool) -> Result<(), String> {
    let Some(pin) = pin else {
        return Ok(());
    };
    let held = digest(part, stop)?;
    if held == pin {
        return Ok(());
    }
    let _ = fs::remove_file(part);
    Err(t!("download.mismatch", url = url, pinned = pin, held = held).into_owned())
}

/// The SHA-256 of the file at `path`, in lowercase hex, unless it is to
/// `stop`: gigabytes take seconds to read.
fn digest(path: &Path, stop: &AtomicBool) -> Result<String, String> {
    let unreadable =
        |error: io::Error| t!("open.unreadable", path = path.display(), error = error).into_owned();
    let mut hasher = Sha256::new();
    let mut watch = Watch {
        stop,
        told: &mut |_| (),
    };
    let mut file = File::open(path).map_err(unreadable)?;
    let put = |bytes: &[u8]| {
        hasher.update(bytes);
        Ok(())
    };
    copied(&mut file, put, 0, &mut watch).map_err(unreadable)?;
    Ok(hex(&hasher.finalize()))
}

/// `bytes` in lowercase hex, two digits each, as a manifest writes a digest.
pub(super) fn hex(bytes: &[u8]) -> String {
    let mut hex = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(hex, "{byte:02x}");
    }
    hex
}
