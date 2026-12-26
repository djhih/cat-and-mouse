// SPDX-FileCopyrightText: 2026 Cat and Mouse contributors
// SPDX-License-Identifier: GPL-2.0-or-later
//! Notices changes of the volume. "pactl subscribe" tells that something has happened to the sound server, which is
//! PulseAudio or PipeWire, and three short questions tell what. They run beside this program, so it never waits for the server.
use rustix::process::{Signal, set_parent_process_death_signal};
use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};

/// Asked all at once; the answers are read from the last to the first. The volume alone would not do: another output has
/// another one, but nobody has changed it.
const QUESTIONS: [&[&str]; 3] = [&["get-sink-volume", "@DEFAULT_SINK@"], &["get-sink-mute", "@DEFAULT_SINK@"], &["get-default-sink"]];

/// Every question is a process of its own. While somebody drags the slider there would be more than a hundred in a second.
const INTERVAL: Duration = Duration::from_millis(100);

pub struct Volume { events: Child, questions: Vec<Child>, asked: Instant, answer: String, known: Option<(String, u32)> }

impl Volume {
    /// Without pactl this fails. Without a sound server, receive() soon does.
    pub fn watch() -> io::Result<Volume> {
        let mut volume = Volume { events: pactl(&["subscribe"])?, questions: Vec::new(), asked: Instant::now(), answer: String::new(), known: None };
        volume.ask()?;
        Ok(volume)
    }

    /// Readable when it is time for receive(). Events stay in their pipe during the questions and until rest() is over: many of
    /// them are asked about once, and always after the last one.
    pub fn stream(&self) -> Option<&ChildStdout> {
        let source = self.questions.last().or_else(|| self.rest().is_none().then_some(&self.events));
        source?.stdout.as_ref()
    }

    /// Until when nothing is asked again.
    pub fn rest(&self) -> Option<Instant> {
        Some(self.asked + INTERVAL).filter(|&end| self.questions.is_empty() && end > Instant::now())
    }

    /// The new volume from 0 to 1 if it was changed. An error means that the sound server is gone.
    pub fn receive(&mut self) -> io::Result<Option<f64>> {
        if let Some(question) = self.questions.pop() {
            // pactl writes its few words when it ends, so there is nothing to wait for.
            self.answer += &String::from_utf8_lossy(&question.wait_with_output()?.stdout);
            if !self.questions.is_empty() {
                return Ok(None);
            }
            let old = std::mem::replace(&mut self.known, read(&std::mem::take(&mut self.answer)));
            // Neither the first look nor an output that falls asleep is a change.
            return Ok(match (old, &self.known) {
                (Some(old), Some(new)) if old.0 == new.0 && old.1 != new.1 => Some(f64::from(new.1) / 100.0),
                _ => None,
            });
        }
        let mut events = [0; 1 << 16];   // as large as the pipe, so no line is cut in two
        let length = self.events.stdout.as_mut().map_or(Ok(0), |stream| stream.read(&mut events))?;
        if length == 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let text = String::from_utf8_lossy(&events[..length]);
        if text.contains(" on sink #") || text.contains(" on server #") {   // the server decides which output is in use
            self.ask()?;
        }
        Ok(None)
    }

    fn ask(&mut self) -> io::Result<()> {
        self.asked = Instant::now();
        for question in QUESTIONS {
            self.questions.push(pactl(question)?);
        }
        Ok(())
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        for child in self.questions.iter_mut().chain([&mut self.events]) {
            let _ = child.kill().and_then(|()| child.wait());   // or it would stay as a zombie
        }
    }
}

fn pactl(arguments: &[&str]) -> io::Result<Child> {
    let mut command = Command::new("pactl");
    command.args(arguments).env("LC_ALL", "C").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    // SAFETY: only makes one system call. It ends the child together with this program, however that ends.
    unsafe { command.pre_exec(|| Ok(set_parent_process_death_signal(Some(Signal::TERM))?)) };
    command.spawn()
}

/// The name of the output and the volume of its loudest channel in percent.
fn read(answer: &str) -> Option<(String, u32)> {
    let (output, rest) = answer.split_once("\nMute: ")?;
    let loudest = rest.split_whitespace().filter_map(|word| word.strip_suffix('%')?.parse().ok()).max()?;
    Some((output.into(), if rest.starts_with("yes") { 0 } else { loudest }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn understands_the_answer() {
        let loud = "speakers\nMute: no\nVolume: front-left: 26214 /  40% / -23.88 dB,   front-right: 42598 /  65% / -11.23 dB\n        balance 0.38\n";
        assert_eq!(read(loud), Some(("speakers".into(), 65)));
        assert_eq!(read(&loud.replace("no", "yes")), Some(("speakers".into(), 0)));
        assert_eq!((read(""), read("speakers\n"), read("speakers\nMute: no\n")), (None, None, None));
    }
}
