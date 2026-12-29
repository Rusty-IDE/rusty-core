//! Reads the form in which providers send an answer piece by piece ("server-sent events").

use crate::models::WireFrame;

/// Turns bytes, cut anywhere, into frames. A frame is some lines and an empty line.
#[derive(Default)]
pub struct EventLines {
    bytes: Vec<u8>,
    event: Option<String>,
    data: Vec<String>,
}

impl EventLines {
    /// Reads more bytes and gives the frames that are complete now.
    pub fn read(&mut self, more: &[u8]) -> Vec<WireFrame> {
        self.bytes.extend_from_slice(more);
        let Some(end) = self.bytes.iter().rposition(|byte| *byte == b'\n') else {
            return Vec::new();
        };
        let complete: Vec<u8> = self.bytes.drain(..=end).collect();
        let text = String::from_utf8_lossy(&complete);
        text.lines().filter_map(|line| self.line(line)).collect()
    }

    /// The last frame, when the provider left out the empty line after it.
    pub fn rest(&mut self) -> Option<WireFrame> {
        let last = std::mem::take(&mut self.bytes);
        self.line(&String::from_utf8_lossy(&last))
            .or_else(|| self.frame())
    }

    fn line(&mut self, line: &str) -> Option<WireFrame> {
        if line.is_empty() {
            return self.frame();
        }
        if let Some(data) = line.strip_prefix("data:") {
            self.data
                .push(data.strip_prefix(' ').unwrap_or(data).into());
        } else if let Some(event) = line.strip_prefix("event:") {
            self.event = Some(event.trim().into());
        }
        None
    }

    fn frame(&mut self) -> Option<WireFrame> {
        let event = self.event.take();
        if self.data.is_empty() {
            return None;
        }
        let data = std::mem::take(&mut self.data).join("\n");
        Some(WireFrame { event, data })
    }
}
