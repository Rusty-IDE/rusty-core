//! The end of what a job printed.

use std::sync::{Mutex, PoisonError};

use crate::protocol::LiveEvent;

/// How many bytes are kept, at least. The full output comes with the result.
const KEPT: usize = 16_000;

/// What a job printed last. Written while the job works, and read when the model asks.
#[derive(Default)]
pub(super) struct LastWords(Mutex<Words>);

#[derive(Default)]
struct Words {
    end: String,
    /// How many bytes were printed, also those that are gone.
    total: usize,
}

impl LastWords {
    /// Remembers what was printed, if that is what happened.
    pub fn listen(&self, event: &LiveEvent) {
        if let LiveEvent::ToolOutput { text, .. } = event {
            self.add(text);
        }
    }

    /// The end of the text so far, and how many bytes all of it has.
    pub fn read(&self) -> (String, usize) {
        let words = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        (words.end.clone(), words.total)
    }

    fn add(&self, text: &str) {
        let mut words = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        words.total += text.len();
        let end = &mut words.end;
        end.push_str(text);
        // Cutting only now and then keeps this cheap for a job that prints all the time.
        if end.len() > 2 * KEPT {
            let mut start = end.len() - KEPT;
            while !end.is_char_boundary(start) {
                start += 1;
            }
            end.drain(..start);
        }
    }
}
