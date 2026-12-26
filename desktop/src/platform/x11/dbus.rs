// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! The small part of D-Bus that the icon in the panel, notices and lock screens need. The usual libraries for this are
//! several times larger than the whole program.
use std::io::{self, Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::time::Duration;

const LARGEST: usize = 1 << 20;   // bytes; nobody has a reason to send more to this program

/// A value to send.
pub enum V<'a> {
    Byte(u8), Bool(bool), Int(i32), Uint(u32), Text(&'a str), Path(&'a str), Type(&'a str), Bytes(&'a [u8]),
    /// With the type of the elements, because there may be none.
    List(&'static str, Vec<V<'a>>),
    /// A structure or an entry of a dictionary.
    Pack(Vec<V<'a>>),
    Any(Box<V<'a>>),
}

pub fn any(value: V) -> V { V::Any(Box::new(value)) }
pub fn dictionary<'a>(entries: impl IntoIterator<Item = (&'a str, V<'a>)>) -> V<'a> {
    V::List("{sv}", entries.into_iter().map(|(name, value)| V::Pack(vec![V::Text(name), any(value)])).collect())
}

fn align(out: &mut Vec<u8>, to: usize) { out.resize(out.len().next_multiple_of(to), 0); }
fn alignment(kind: &str) -> usize {
    match kind.as_bytes()[0] { b'(' | b'{' | b'x' | b't' | b'd' => 8, b'y' | b'g' | b'v' => 1, _ => 4 }
}

impl V<'_> {
    fn signature(&self) -> String {
        match self {
            V::Byte(_) => "y".into(), V::Bool(_) => "b".into(), V::Int(_) => "i".into(), V::Uint(_) => "u".into(), V::Text(_) => "s".into(),
            V::Path(_) => "o".into(), V::Type(_) => "g".into(), V::Bytes(_) => "ay".into(), V::Any(_) => "v".into(),
            V::List(kind, _) => format!("a{kind}"),
            V::Pack(values) => format!("({})", signature(values)),
        }
    }
    fn write(&self, out: &mut Vec<u8>) {
        let word = |out: &mut Vec<u8>, value: u32| {
            align(out, 4);
            out.extend(value.to_le_bytes());
        };
        match self {
            V::Byte(value) => out.push(*value),
            V::Bool(value) => word(out, (*value).into()),
            V::Int(value) => word(out, value.cast_unsigned()),
            V::Uint(value) => word(out, *value),
            V::Text(text) | V::Path(text) => {
                word(out, text.len() as u32);
                out.extend(text.bytes().chain([0]));
            }
            V::Type(text) => out.extend([text.len() as u8].into_iter().chain(text.bytes()).chain([0])),
            V::Bytes(bytes) => {
                word(out, bytes.len() as u32);
                out.extend(*bytes);
            }
            V::List(kind, values) => {
                word(out, 0);
                let length = out.len() - 4;
                align(out, alignment(kind));   // does not count
                let start = out.len();
                values.iter().for_each(|value| value.write(out));
                let size = (out.len() - start) as u32;
                out[length..length + 4].copy_from_slice(&size.to_le_bytes());
            }
            V::Pack(values) => {
                align(out, 8);
                values.iter().for_each(|value| value.write(out));
            }
            V::Any(value) => {
                V::Type(&value.signature()).write(out);
                value.write(out);
            }
        }
    }
}

fn signature(values: &[V]) -> String { values.iter().map(V::signature).collect() }

/// Reads values from a received message. The caller knows the types; None if the message ends before that.
pub struct Reader<'a> { data: &'a [u8], at: usize }
impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Reader<'a> { Reader { data, at: 0 } }
    fn align(&mut self, to: usize) { self.at = self.at.next_multiple_of(to); }
    fn take(&mut self, length: usize) -> Option<&'a [u8]> {
        let bytes = self.data.get(self.at..self.at.checked_add(length)?)?;
        self.at += length;
        Some(bytes)
    }
    pub fn byte(&mut self) -> Option<u8> { self.take(1).map(|b| b[0]) }
    pub fn uint(&mut self) -> Option<u32> {
        self.align(4);
        self.take(4).map(|b| u32::from_le_bytes(b.try_into().unwrap()))
    }
    pub fn int(&mut self) -> Option<i32> { self.uint().map(u32::cast_signed) }
    pub fn text(&mut self) -> Option<&'a str> {
        let length = self.uint()? as usize;
        self.ended(length)
    }
    /// To the next element of an array of structures.
    pub fn pack(&mut self) { self.align(8); }
    /// Skips a value of any simple type.
    pub fn any(&mut self) -> Option<()> {
        match self.kind()? {
            "y" => self.byte().map(|_| ()),
            "b" | "i" | "u" => self.uint().map(|_| ()),
            "s" | "o" => self.text().map(|_| ()),
            "x" | "t" | "d" => {
                self.align(8);
                self.take(8).map(|_| ())
            }
            _ => None,
        }
    }
    fn kind(&mut self) -> Option<&'a str> {
        let length = self.byte()?.into();
        self.ended(length)
    }
    fn ended(&mut self, length: usize) -> Option<&'a str> {
        let text = std::str::from_utf8(self.take(length)?).ok()?;
        self.take(1)?;
        Some(text)
    }
}

pub const CALL: u8 = 1;
pub const RETURN: u8 = 2;
pub const ERROR: u8 = 3;
pub const SIGNAL: u8 = 4;

#[derive(Debug, Default)]
pub struct Message {
    pub kind: u8,
    pub serial: u32,
    pub interface: String,
    pub member: String,
    pub sender: String,
    pub body: Vec<u8>,
    silent: bool,   // the caller does not want an answer
}

/// The first message in `data` and its length; Err if this is not D-Bus or too large.
fn parse(data: &[u8]) -> Result<Option<(Message, usize)>, ()> {
    if data.len() < 16 {
        return Ok(None);
    }
    let word = |at: usize| u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
    let (body, fields) = (word(4), word(12));
    if data[0] != b'l' || body > LARGEST || fields > LARGEST {   // the bus translates nothing, but all programs here have the same byte order
        return Err(());
    }
    let start = (16 + fields).next_multiple_of(8);
    let Some(whole) = data.get(..start + body) else { return Ok(None) };
    let mut message = Message { kind: data[1], silent: data[2] & 1 != 0, serial: word(8) as u32, body: whole[start..].to_vec(), ..Message::default() };
    let mut reader = Reader { data: &data[..16 + fields], at: 16 };
    while reader.at < 16 + fields {
        reader.align(8);
        let (Some(code), Some(kind)) = (reader.byte(), reader.kind()) else { return Err(()) };
        let text = match kind {
            "s" | "o" => reader.text(),
            "g" => reader.kind(),
            "u" => reader.uint().map(|_| ""),
            _ => None,
        };
        let text = text.ok_or(())?.to_owned();
        match code { 2 => message.interface = text, 3 => message.member = text, 7 => message.sender = text, _ => {} }
    }
    Ok(Some((message, start + body)))
}

pub struct Bus { stream: UnixStream, received: Vec<u8>, serial: u32 }

impl Bus {
    /// The bus of the user's session.
    pub fn connect() -> io::Result<Bus> {
        let var = |name| std::env::var(name).ok().filter(|value| !value.is_empty());
        let addresses = var("DBUS_SESSION_BUS_ADDRESS").or_else(|| var("XDG_RUNTIME_DIR").map(|folder| format!("unix:path={folder}/bus"))).unwrap_or_default();
        let mut stream = addresses.split(';').find_map(|address| {
            address.strip_prefix("unix:")?.split(',').find_map(|part| match part.split_once('=')? {
                ("path", path) => UnixStream::connect(path).ok(),
                ("abstract", name) => UnixStream::connect_addr(&SocketAddr::from_abstract_name(name).ok()?).ok(),
                _ => None,
            })
        }).ok_or(io::ErrorKind::NotFound)?;
        // Everything happens within this computer. Only a bus that hangs reaches these limits.
        stream.set_read_timeout(Some(Duration::from_secs(2)))?;
        stream.set_write_timeout(Some(Duration::from_secs(1)))?;
        let user: String = std::fs::metadata("/proc/self")?.uid().to_string().bytes().map(|digit| format!("{digit:02x}")).collect();
        stream.write_all(format!("\0AUTH EXTERNAL {user}\r\n").as_bytes())?;
        let mut answer = [0; 256];
        let length = stream.read(&mut answer)?;
        if !answer[..length].starts_with(b"OK") {
            return Err(io::ErrorKind::PermissionDenied.into());
        }
        stream.write_all(b"BEGIN\r\n")?;
        let mut bus = Bus { stream, received: Vec::new(), serial: 0 };
        bus.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", &[])?;
        Ok(bus)
    }
    pub fn stream(&self) -> &UnixStream { &self.stream }

    fn send(&mut self, kind: u8, fields: &[(u8, V)], body: &[V]) -> io::Result<()> {
        let mut content = Vec::new();
        body.iter().for_each(|value| value.write(&mut content));
        self.serial += 1;
        const NO_ANSWER: u8 = 1;   // nothing here waits for answers
        let mut out = vec![b'l', kind, NO_ANSWER, 1];
        out.extend((content.len() as u32).to_le_bytes().into_iter().chain(self.serial.to_le_bytes()));
        let kinds = signature(body);
        // Written by hand, because V::List would need to own the values.
        out.extend([0; 4]);
        for (code, value) in fields.iter().chain((!body.is_empty()).then_some(&(8, V::Type(&kinds)))) {
            align(&mut out, 8);
            out.push(*code);
            V::Type(&value.signature()).write(&mut out);
            value.write(&mut out);
        }
        let length = out.len() as u32 - 16;
        out[12..16].copy_from_slice(&length.to_le_bytes());
        align(&mut out, 8);
        out.extend(content);
        self.stream.write_all(&out)
    }
    pub fn call(&mut self, to: &str, path: &str, interface: &str, member: &str, body: &[V]) -> io::Result<()> {
        self.send(CALL, &[(1, V::Path(path)), (2, V::Text(interface)), (3, V::Text(member)), (6, V::Text(to))], body)
    }
    pub fn signal(&mut self, path: &str, interface: &str, member: &str, body: &[V]) -> io::Result<()> {
        self.send(SIGNAL, &[(1, V::Path(path)), (2, V::Text(interface)), (3, V::Text(member))], body)
    }
    pub fn answer(&mut self, call: &Message, body: &[V]) -> io::Result<()> {
        if call.silent { Ok(()) } else { self.send(RETURN, &[(5, V::Uint(call.serial)), (6, V::Text(&call.sender))], body) }
    }
    pub fn refuse(&mut self, call: &Message) -> io::Result<()> {
        const NAME: &str = "org.freedesktop.DBus.Error.UnknownMethod";
        if call.silent { Ok(()) } else { self.send(ERROR, &[(4, V::Text(NAME)), (5, V::Uint(call.serial)), (6, V::Text(&call.sender))], &[]) }
    }

    /// What has arrived; to be called when the stream is readable. An error means that the bus is gone.
    pub fn receive(&mut self) -> io::Result<Vec<Message>> {
        let mut chunk = [0; 4096];
        let length = self.stream.read(&mut chunk)?;
        if length == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        self.received.extend_from_slice(&chunk[..length]);
        let mut messages = Vec::new();
        while let Some((message, length)) = parse(&self.received).map_err(|()| io::ErrorKind::InvalidData)? {
            self.received.drain(..length);
            messages.push(message);
        }
        Ok(messages)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(kind: u8, fields: &[(u8, V)], body: &[V]) -> Vec<u8> {
        let (ours, mut theirs) = UnixStream::pair().unwrap();
        Bus { stream: ours, received: Vec::new(), serial: 6 }.send(kind, fields, body).unwrap();
        let mut bytes = Vec::new();
        theirs.read_to_end(&mut bytes).unwrap();
        bytes
    }

    #[test]
    fn messages_survive_a_round_trip() {
        let list = V::List("(ib)", vec![V::Pack(vec![V::Int(-1), V::Bool(true)])]);
        let bytes = sent(CALL, &[(1, V::Path("/a/b")), (2, V::Text("i.f")), (3, V::Text("Member")), (7, V::Text(":1.5"))], &[V::Text("hello"), list, any(V::Uint(7))]);
        let (message, length) = parse(&bytes).unwrap().unwrap();
        assert_eq!(length, bytes.len());
        assert_eq!((message.kind, message.serial, &*message.interface, &*message.member, &*message.sender), (CALL, 7, "i.f", "Member", ":1.5"));
        let mut body = Reader::new(&message.body);
        assert_eq!((body.text(), body.uint()), (Some("hello"), Some(8)));
        body.align(8);
        assert_eq!((body.int(), body.uint(), body.kind(), body.uint(), body.byte()), (Some(-1), Some(1), Some("u"), Some(7), None));
        for length in 0..bytes.len() {
            assert!(matches!(parse(&bytes[..length]), Ok(None)), "an incomplete message has to wait");
        }
    }

    #[test]
    fn damaged_messages_are_harmless() {
        let bytes = sent(SIGNAL, &[(1, V::Path("/a")), (2, V::Text("i.f")), (3, V::Text("M"))], &[V::Text("hello")]);
        for at in 0..bytes.len() {
            for value in [0, 1, 0x7f, 0xff] {
                let mut bytes = bytes.clone();
                bytes[at] = value;
                let _ = parse(&bytes);
            }
        }
    }
}
