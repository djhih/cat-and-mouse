// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The settings page. "catandmouse --settings" serves it to this computer only, has it shown by platform::open_page() and
//! ends when it is closed. It is a process of its own: whatever happens here, the cat goes on.
//!
//! Who else could get at it, and what is in the way:
//! - Other web pages do not know the random path, may not read any answer, and changes need the right Origin.
//! - A foreign name that leads to 127.0.0.1 (DNS rebinding) is not the Host that is asked for.
//! - Other users of the computer do not know the path either: it is in a file that only this user can read. Where the
//!   command line of the browser shows it to everybody, the kernel is asked whose connection it is.
mod http;

use crate::config::Config;
use crate::platform::{self, Result};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Write};
use std::net::{Ipv4Addr, Shutdown, TcpListener, TcpStream};
use std::path::Path;
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

const FILES: [(&str, &str, &[u8]); 5] = [   // name, headers, content
    ("", "Content-Type: text/html; charset=utf-8\r\n", include_bytes!("page.html")),
    ("page.css", "Content-Type: text/css; charset=utf-8\r\n", include_bytes!("page.css")),
    ("page.js", "Content-Type: text/javascript; charset=utf-8\r\n", include_bytes!("page.js")),
    ("core.js", "Content-Type: text/javascript; charset=utf-8\r\n", include_bytes!("../../../core/web/core.js")),
    ("catcore.wasm", "Content-Type: application/wasm\r\nContent-Encoding: gzip\r\n", include_bytes!("../../../core/web/catcore.wasm.gz")),
];
const TEXT: &str = "Content-Type: text/plain; charset=utf-8\r\n";
const CONNECTIONS: usize = 24;                          // at the same time; a page needs four
const TO_COME: Duration = Duration::from_secs(120);     // a browser may start slowly or ask for a profile first
const TO_RETURN: Duration = Duration::from_secs(5);     // after the page was closed; it may only be loading again

#[cfg(target_os = "macos")]
unsafe extern "C" { fn _exit(status: i32) -> !; }

struct Site {
    host: String,
    token: String,
    saving: Mutex<()>,
    visit: Mutex<Visit>,
    changed: Condvar,
}
/// An open page keeps a connection, which tells without any traffic that it is still there. Only the latest page counts.
struct Visit { page: Option<TcpStream>, number: u32, until: Instant }

pub fn run() -> Result {
    let folder = Config::directory().ok_or("HOME is not set")?;
    let trouble = |error: io::Error| format!("{}: {error}", folder.display());   // the rest is said by complain(), in the right language
    fs::create_dir_all(&folder).map_err(trouble)?;
    // The system lets go of the lock however the program ends, so nothing has to be cleaned up after a crash.
    let lock = File::create(folder.join("settings-page.lock")).map_err(trouble)?;
    let note = folder.join("settings-page.txt");   // the address, for the next start
    for _ in 0..100 {
        if !matches!(lock.try_lock(), Err(TryLockError::WouldBlock)) {   // other errors: a file system without locks
            return serve(&note).map_err(trouble)?;
        }
        if let Some(url) = already_open(&note) {
            return platform::open_page(&url);
        }
        thread::sleep(Duration::from_millis(50));   // the other one is just starting or ending
    }
    Err(trouble(io::ErrorKind::TimedOut.into()))
}

fn serve(note: &Path) -> io::Result<Result> {
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
    let site = Arc::new(Site {
        host: listener.local_addr()?.to_string(), token: token(), saving: Mutex::default(),
        visit: Mutex::new(Visit { page: None, number: 0, until: Instant::now() + TO_COME }), changed: Condvar::new(),
    });
    let url = format!("http://{}/{}/", site.host, site.token);
    write_private(note, &url)?;
    // On macOS the window is ours, so we know when it is closed. The connection would not do there: the system suspends
    // pages that have not been seen for some minutes.
    let end = (!cfg!(target_os = "macos")).then(|| {
        let (site, note) = (site.clone(), note.to_owned());
        thread::spawn(move || {
            let _visit = site.closed();   // still locked, so nobody is sent to a page that is about to end
            let _ = fs::remove_file(note);
            std::process::exit(0)         // even if open_page() still waits for the browser
        })
    });
    thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(stream) = stream else {
                thread::sleep(Duration::from_millis(100));   // out of files or memory: trying at once would not help
                continue;
            };
            if Arc::strong_count(&site) <= CONNECTIONS {   // every connection holds one
                let site = site.clone();
                let _ = thread::Builder::new().stack_size(256 << 10).spawn(move || site.answer(&stream));
            }
        }
    });
    let shown = platform::open_page(&url);
    if let Some(end) = end && shown.is_ok() {
        let _ = end.join();
    }
    let _ = fs::remove_file(note);
    Ok(shown)
}

/// The address of the page that another process is serving. Asking for it also makes that process wait for the visit.
fn already_open(note: &Path) -> Option<String> {
    let url = fs::read_to_string(note).ok()?;
    let (host, path) = url.strip_prefix("http://")?.split_once('/')?;
    let mut stream = TcpStream::connect(host).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
    stream.write_all(format!("GET /{path}wait HTTP/1.1\r\nHost: {host}\r\n\r\n").as_bytes()).ok()?;
    let mut answer = String::new();
    stream.read_to_string(&mut answer).ok()?;
    answer.starts_with("HTTP/1.1 200 ").then_some(url)
}

/// 128 random bits. RandomState gets its keys from the system, to keep attackers from guessing the order of hash tables.
fn token() -> String {
    let random = RandomState::new();
    format!("{:016x}{:016x}", random.hash_one(0), random.hash_one(1))
}

fn write_private(file: &Path, text: &str) -> io::Result<()> {
    let _ = fs::remove_file(file);   // an old file would keep its permissions
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);   // on Windows, the folder is private
    options.open(file)?.write_all(text.as_bytes())
}

/// Linux knows the owner of every connection. If it does not tell, the secret path has to be enough.
#[cfg(target_os = "linux")]
fn is_own_user(stream: &TcpStream) -> io::Result<bool> {
    let own = std::os::unix::fs::MetadataExt::uid(&fs::metadata("/proc/self")?).to_string();
    let (here, there) = (stream.local_addr()?, stream.peer_addr()?);
    let [local, remote] = [there, here].map(|end| match end {   // as seen from the other end
        std::net::SocketAddr::V4(end) => format!("{:08X}:{:04X}", u32::from_ne_bytes(end.ip().octets()), end.port()),
        std::net::SocketAddr::V6(_) => "impossible".into(),
    });
    let table = fs::read_to_string("/proc/self/net/tcp")? + &fs::read_to_string("/proc/self/net/tcp6").unwrap_or_default();
    // In the second table, IPv4 addresses only have more in front.
    Ok(table.lines().map(|line| line.split_ascii_whitespace().collect::<Vec<_>>())
        .any(|line| line.len() > 7 && line[1].ends_with(&local) && line[2].ends_with(&remote) && line[7] == own))
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> { mutex.lock().unwrap_or_else(PoisonError::into_inner) }

impl Site {
    /// Returns when the page is gone and no other can be expected.
    fn closed(&self) -> MutexGuard<'_, Visit> {
        let mut visit = locked(&self.visit);
        loop {
            let left = visit.until.saturating_duration_since(Instant::now());
            visit = if visit.page.is_some() {
                self.changed.wait(visit).unwrap_or_else(PoisonError::into_inner)
            } else if !left.is_zero() {
                self.changed.wait_timeout(visit, left).unwrap_or_else(PoisonError::into_inner).0
            } else {
                return visit;
            };
        }
    }

    fn answer(&self, stream: &TcpStream) {
        #[cfg(target_os = "linux")]
        if !is_own_user(stream).unwrap_or(true) {
            return;
        }
        let Some(request) = http::receive(stream) else {
            let _ = http::send(stream, "400 Bad Request", "", Some(b""));
            return;
        };
        let name = self.admit(&request);
        let _ = match (request.method.as_str(), name) {
            ("GET", Some("settings")) => http::send(stream, "200 OK", TEXT, Some(overview().as_bytes())),
            ("POST", Some("settings")) => match self.save(&request.body) {
                Ok(config) => http::send(stream, "200 OK", TEXT, Some(config.text().as_bytes())),
                Err(error) => http::send(stream, "500 Internal Server Error", TEXT, Some(error.to_string().as_bytes())),
            },
            ("GET", Some("stay")) => self.stay(stream),
            #[cfg(target_os = "macos")]
            ("GET", Some("wait")) => {   // a newer start takes over with a window of its own; two of them would only be confusing
                let _saved = locked(&self.saving);
                // SAFETY: ends the process at once, without asking AppKit, which is busy in another thread.
                unsafe { _exit(0) }
            }
            #[cfg(not(target_os = "macos"))]
            ("GET", Some("wait")) => {
                locked(&self.visit).until = Instant::now() + TO_COME;
                http::send(stream, "200 OK", "", Some(b""))
            }
            ("GET", Some(name)) if let Some(file) = FILES.iter().find(|file| file.0 == name) => http::send(stream, "200 OK", file.1, Some(file.2)),
            _ => http::send(stream, "404 Not Found", "", Some(b"")),   // tells nothing about the reason
        };
    }

    /// What is asked for, if the caller is entitled to it.
    fn admit<'a>(&self, request: &'a http::Request) -> Option<&'a str> {
        let (token, name) = request.path.strip_prefix('/')?.split_once('/')?;
        // Without stopping at the first wrong letter, or the time would tell how many are right.
        let differences = token.bytes().zip(self.token.bytes()).fold(0, |sum, (a, b)| sum | (a ^ b));
        let origin = match &request.origin {
            Some(origin) => origin.strip_prefix("http://") == Some(&self.host),
            None => request.method == "GET",   // browsers name it with every change
        };
        (request.host == self.host && origin && token.len() == self.token.len() && differences == 0).then_some(name)
    }

    /// `changes` are lines as in the settings file; everything else stays as it is.
    fn save(&self, changes: &str) -> io::Result<Config> {
        let _one_by_one = locked(&self.saving);
        let old = Config::load();
        let new = Config::parse(&(old.text() + changes));   // the last one counts
        if new != old {   // otherwise the cat would read the file for nothing
            new.save()?;
            #[cfg(windows)]
            platform::saved();
        }
        Ok(new)
    }

    fn stay(&self, stream: &TcpStream) -> io::Result<()> {
        http::send(stream, "200 OK", "Content-Type: text/event-stream\r\n", None)?;
        stream.set_read_timeout(None)?;
        let number = {
            let mut visit = locked(&self.visit);
            if let Some(mut before) = visit.page.replace(stream.try_clone()?) {
                let _ = before.write_all(b"moved").and_then(|()| before.shutdown(Shutdown::Both));
            }
            visit.number += 1;
            visit.until = Instant::now();   // it has come
            visit.number
        };
        let _ = { stream }.read(&mut [0]);   // returns when the page is gone
        let mut visit = locked(&self.visit);
        if visit.number == number {
            visit.page = None;
            visit.until = visit.until.max(Instant::now() + TO_RETURN);
            self.changed.notify_all();
        }
        Ok(())
    }
}

/// Four times all settings: as they are, by default, and the lowest and highest possible values.
fn overview() -> String {
    let usual = Config::default().text();
    let extreme = |value: &str| Config::parse(&usual.lines().filter_map(|line| line.split_once('=')).map(|(name, _)| format!("{name}={value}\n")).collect::<String>()).text();
    [Config::load().text(), usual.clone(), extreme("0"), extreme("16777215")].join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn site() -> Site {
        let visit = Visit { page: None, number: 0, until: Instant::now() };
        Site { host: "127.0.0.1:1234".into(), token: token(), saving: Mutex::default(), visit: Mutex::new(visit), changed: Condvar::new() }
    }

    #[test]
    fn only_the_page_itself_is_admitted() {
        let site = site();
        let admit = |method: &str, path: String, host: &str, origin: Option<&str>| {
            let request = http::Request { method: method.into(), path, host: host.into(), origin: origin.map(str::to_owned), body: String::new() };
            site.admit(&request).map(str::to_owned)
        };
        let path = |token: &str| format!("/{token}/settings");
        let (right, own) = (path(&site.token), Some("http://127.0.0.1:1234"));
        assert_eq!(admit("GET", right.clone(), &site.host, None).as_deref(), Some("settings"));
        assert_eq!(admit("POST", right.clone(), &site.host, own).as_deref(), Some("settings"));
        for host in ["localhost:1234", "127.0.0.1", "127.0.0.1:12345", "evil.example:1234", ""] {
            assert_eq!(admit("GET", right.clone(), host, None), None, "{host}");
        }
        for origin in [None, Some("null"), Some("http://evil.example"), Some("https://127.0.0.1:1234"), Some("http://127.0.0.1:1235"), Some("")] {
            assert_eq!(admit("POST", right.clone(), &site.host, origin), None, "{origin:?}");
        }
        for wrong in ["", &site.token[1..], &format!("{}0", site.token), &token()] {
            assert_eq!(admit("GET", path(wrong), &site.host, None), None, "{wrong}");
        }
        assert_eq!(admit("GET", format!("/{}", site.token), &site.host, None), None);
    }

    #[test]
    fn page_knows_every_setting() {
        let (page, script) = (include_str!("page.html"), include_str!("page.js"));
        for line in Config::default().text().lines() {
            let name = line.split('=').next().unwrap();
            assert!(page.contains(&format!("\"{name}\"")), "{name} has no control");
            assert_eq!(script.matches(&format!("{name}: ")).count().min(2), 2, "{name} lacks a text");
        }
    }

    #[test]
    fn overview_tells_the_limits() {
        let overview = overview();
        let blocks: Vec<&str> = overview.split("\n\n").collect();
        assert_eq!(blocks.len(), 4);
        for (block, sizes) in blocks[1..].iter().zip([["Size=72", "DotSize=9", "SleepAfter=15"], ["Size=40", "DotSize=4", "SleepAfter=0"], ["Size=160", "DotSize=40", "SleepAfter=600"]]) {
            assert!(sizes.iter().all(|size| block.lines().any(|line| line == *size)), "{block}");
        }
    }
}
