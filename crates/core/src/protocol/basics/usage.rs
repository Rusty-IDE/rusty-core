//! What a model call used.

use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// A number of tokens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct Tokens(pub u64);

/// Money, in millionths of a US dollar. Whole numbers add up without rounding errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct Cost(pub u64);

/// What one model call used. `None` means the provider did not say, which is not the same as zero.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct Usage {
    /// Input tokens, cached ones included.
    pub input: Option<Tokens>,
    /// The part of `input` that was read from the provider's cache.
    pub cached: Option<Tokens>,
    /// Output tokens, thinking included.
    pub output: Option<Tokens>,
    /// The part of `output` spent on thinking.
    pub thinking: Option<Tokens>,
    /// What the call cost.
    pub cost: Option<Cost>,
}

impl Usage {
    /// Adds what another call used. What a provider did not say is missing from the sum.
    pub fn add(&mut self, other: &Self) {
        add_tokens(&mut self.input, other.input);
        add_tokens(&mut self.cached, other.cached);
        add_tokens(&mut self.output, other.output);
        add_tokens(&mut self.thinking, other.thinking);
        if let Some(Cost(more)) = other.cost {
            self.cost.get_or_insert_default().0 += more;
        }
    }
}

/// Adds up what several calls used until somebody takes the sum.
#[derive(Debug, Default)]
pub struct UsageMeter(Mutex<Usage>);

impl UsageMeter {
    /// Adds a call.
    pub fn add(&self, usage: &Usage) {
        let mut sum = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        sum.add(usage);
    }

    /// The sum since it was last taken. `None` when nobody used anything.
    pub fn take(&self) -> Option<Usage> {
        let mut sum = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Some(std::mem::take(&mut *sum)).filter(|sum| *sum != Usage::default())
    }
}

fn add_tokens(sum: &mut Option<Tokens>, more: Option<Tokens>) {
    if let Some(Tokens(more)) = more {
        sum.get_or_insert_default().0 += more;
    }
}
