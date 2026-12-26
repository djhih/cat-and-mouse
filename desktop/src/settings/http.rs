// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Just enough HTTP for one small page: one request for each connection, and anything unusual is refused.
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

const LIMIT: u64 = 64 << 10;                      // bytes; browsers may send the cookies of other local servers along
const PATIENCE: Duration = Duration::from_secs(5);   // for a whole request

const HEADERS: &str = "Connection: close\r\n\
    Cache-Control: no-store\r\n\
    Content-Security-Policy: default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; connect-src 'self'; \
    img-src data:; base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n\
    Cross-Origin-Resource-Policy: same-origin\r\n\
    Referrer-Policy: same-origin\r\n\
    X-Content-Type-Options: nosniff\r\n";

#[derive(Debug, PartialEq)]
pub struct Request { pub method: String, pub path: String, pub host: String, pub origin: Option<String>, pub body: String }

/// Gives up when the time for the whole request is over, however slowly the bytes are dripping in.
struct Hurried<'a> { stream: &'a TcpStream, until: Instant }
impl Read for Hurried<'_> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        let left = self.until.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(io::ErrorKind::TimedOut.into());
        }
        let _ = self.stream.set_read_timeout(Some(left));   // macOS refuses if the caller has closed already; then nothing has to be waited for
        self.stream.read(buffer)
    }
}

pub fn receive(stream: &TcpStream) -> Option<Request> { parse(Hurried { stream, until: Instant::now() + PATIENCE }) }

fn parse(input: impl Read) -> Option<Request> {
    let mut input = BufReader::new(input.take(LIMIT));
    let mut line = || {
        let mut line = String::new();
        input.read_line(&mut line).ok()?;
        line.strip_suffix("\r\n").map(str::to_owned)
    };
    let first = line()?;
    let [method, path, "HTTP/1.1"] = first.split(' ').collect::<Vec<_>>()[..] else { return None };
    let (mut host, mut origin, mut length) = (None, None, None);
    loop {
        let header = line()?;
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        let place = match name.to_ascii_lowercase().as_str() {
            "host" => &mut host,
            "origin" => &mut origin,
            "content-length" => &mut length,
            "transfer-encoding" => return None,
            _ => continue,
        };
        if place.replace(value.trim().to_owned()).is_some() {
            return None;   // said twice: somebody plays tricks
        }
    }
    let length = length.map_or(Some(0), |text| text.parse().ok()).filter(|&length: &u64| length <= LIMIT)?;
    let mut body = vec![0; length as usize];
    input.read_exact(&mut body).ok()?;
    Some(Request { method: method.to_owned(), path: path.to_owned(), host: host?, origin, body: String::from_utf8(body).ok()? })
}

/// `more`: further headers, each with its line end. Without a body the answer goes on until the connection ends.
pub fn send(mut stream: &TcpStream, status: &str, more: &str, body: Option<&[u8]>) -> io::Result<()> {
    stream.set_write_timeout(Some(PATIENCE))?;
    let length = body.map_or(String::new(), |body| format!("Content-Length: {}\r\n", body.len()));
    stream.write_all(format!("HTTP/1.1 {status}\r\n{HEADERS}{more}{length}\r\n").as_bytes())?;
    stream.write_all(body.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_a_browser() {
        let request = parse(&b"POST /a/b HTTP/1.1\r\nHost: 127.0.0.1:80\r\nORIGIN:x\r\nAccept: */*\r\ncontent-length: 3\r\n\r\na=1 and more"[..]).unwrap();
        assert_eq!(request, Request { method: "POST".into(), path: "/a/b".into(), host: "127.0.0.1:80".into(), origin: Some("x".into()), body: "a=1".into() });
    }

    #[test]
    fn refuses_everything_unusual() {
        let long = format!("GET / HTTP/1.1\r\nHost: a\r\nCookie: {}\r\n\r\n", "x".repeat(LIMIT as usize));
        for text in [
            "", "\r\n\r\n", "GET / HTTP/1.1\r\n\r\n", "GET / HTTP/1.1\r\nHost: a\r\n", "GET / HTTP/1.0\r\nHost: a\r\n\r\n", "GET /  HTTP/1.1\r\nHost: a\r\n\r\n",
            "GET / HTTP/1.1\nHost: a\n\n", "GET / HTTP/1.1\r\nHost: a\r\nHost: b\r\n\r\n", "GET / HTTP/1.1\r\nHost: a\r\nnonsense\r\n\r\n",
            "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 5\r\n\r\nabc", "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: -1\r\n\r\n",
            "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 99999999999\r\n\r\n", "POST / HTTP/1.1\r\nHost: a\r\nContent-Length: 1\r\nContent-Length: 1\r\n\r\na",
            "POST / HTTP/1.1\r\nHost: a\r\nTransfer-Encoding: chunked\r\n\r\n1\r\na\r\n0\r\n\r\n", &long,
        ] {
            assert_eq!(parse(text.as_bytes()), None, "{text:.80}");
        }
        assert_eq!(parse(&b"GET /\xff HTTP/1.1\r\nHost: a\r\n\r\n"[..]), None);
    }
}
