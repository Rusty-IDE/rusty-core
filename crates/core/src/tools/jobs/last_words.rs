//! The end of what a job printed.

use std::sync::{Mutex, PoisonError};

use crate::protocol::LiveEvent;

/// How many bytes are kept, at least. The full output comes with the result.
const KEPT: usize = 16_000;

/// What a job printed last. Written while the job works, and read when the model asks.
#[derive(Default)]
pub(super) struct LastWords(Mutex<String>);

impl LastWords {
    /// Remembers what was printed, if that is what happened.
    pub fn listen(&self, event: &LiveEvent) {
        if let LiveEvent::ToolOutput { text, .. } = event {
            self.add(text);
        }
    }

    /// The text so far.
    pub fn read(&self) -> String {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn add(&self, text: &str) {
        let mut words = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        words.push_str(text);
        // Cutting only now and then keeps this cheap for a job that prints all the time.
        if words.len() > 2 * KEPT {
            let mut start = words.len() - KEPT;
            while !words.is_char_boundary(start) {
                start += 1;
            }
            words.drain(..start);
        }
    }
}
