// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Programs that are just starting. Launchers announce them to everybody with messages to the root window, in pieces of 20
//! bytes: "new: ID=name-123 NAME=..." and later "remove: ID=name-123" (startup notification of freedesktop.org).
use std::collections::{HashMap, HashSet};
use std::time::{Duration, Instant};

const TIMEOUT: Duration = Duration::from_secs(5);   // not every program tells when it is ready
const LONGEST: usize = 4096;                        // bytes

#[derive(Default)]
pub struct Launches {
    pieces: HashMap<u32, Vec<u8>>,   // by window of the sender
    ids: HashSet<String>,
    /// When to stop waiting for all of them.
    pub until: Option<Instant>,
}

impl Launches {
    /// True if something has changed.
    pub fn hear(&mut self, sender: u32, first: bool, piece: [u8; 20], now: Instant) -> bool {
        if first {
            self.pieces.insert(sender, Vec::new());
        }
        let Some(message) = self.pieces.get_mut(&sender) else { return false };
        let end = piece.iter().position(|&byte| byte == 0);
        message.extend_from_slice(&piece[..end.unwrap_or(piece.len())]);
        if end.is_none() && message.len() < LONGEST {
            return false;
        }
        let message = self.pieces.remove(&sender).unwrap_or_default();
        let text = String::from_utf8_lossy(&message);
        let id = text.split_whitespace().find_map(|word| word.strip_prefix("ID=")).map(|id| id.trim_matches('"').to_owned());
        match (text.split(':').next(), id) {
            (Some("new"), Some(id)) => {
                self.ids.insert(id);
                self.until = Some(now + TIMEOUT);
            }
            (Some("remove"), Some(id)) if self.ids.remove(&id) => {}
            _ => return false,
        }
        self.wait(now);
        true
    }

    /// Whether something is still starting.
    pub fn wait(&mut self, now: Instant) -> bool {
        if self.ids.is_empty() || self.until.is_some_and(|until| until <= now) {
            self.ids.clear();
            self.until = None;
        }
        self.until.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tell(launches: &mut Launches, text: &str, now: Instant) -> bool {
        let bytes = [text.as_bytes(), &[0]].concat();
        let mut changed = false;
        for (index, chunk) in bytes.chunks(20).enumerate() {
            let mut piece = [0; 20];
            piece[..chunk.len()].copy_from_slice(chunk);
            changed = launches.hear(7, index == 0, piece, now);
        }
        changed
    }

    #[test]
    fn waits_until_the_program_is_there() {
        let (mut launches, now) = (Launches::default(), Instant::now());
        assert!(tell(&mut launches, "new: ID=files-1234-host_TIME0 NAME=\"Files and folders\" SCREEN=0", now) && launches.wait(now));
        assert!(!tell(&mut launches, "change: ID=files-1234-host_TIME0 PID=5", now) && !tell(&mut launches, "remove: ID=other", now) && launches.wait(now));
        assert!(tell(&mut launches, "remove: ID=\"files-1234-host_TIME0\"", now) && !launches.wait(now));
        assert!(tell(&mut launches, "new: ID=never-ready", now) && launches.wait(now + TIMEOUT / 2) && !launches.wait(now + TIMEOUT));
    }
}
