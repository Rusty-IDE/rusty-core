//! Remembers how much a model really accepts.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use crate::protocol::{IntegrationName, ModelInfo, ModelName, ModelRef, Tokens};

type Learned = HashMap<(IntegrationName, ModelName), Tokens>;

/// Limits that became known when a provider refused an input. Shared by all runs, until the app closes.
///
/// A provider's list can be wrong, and for a model that is not listed the limit is only assumed.
#[derive(Debug, Default)]
pub struct LearnedWindows(Mutex<Learned>);

impl LearnedWindows {
    /// Remembers that a model accepts no more than this. Only ever lowers the limit.
    pub fn learn(&self, model: &ModelRef, window: Tokens) {
        let mut learned = self.learned();
        let known = learned.entry(key(model)).or_insert(window);
        *known = window.min(*known);
    }

    /// The limit to use: the learned one, or the one the model declares.
    pub fn window(&self, model: &ModelRef, info: &ModelInfo) -> Tokens {
        let learned = self.learned().get(&key(model)).copied();
        learned.map_or(info.context_window, |learned| {
            learned.min(info.context_window)
        })
    }

    fn learned(&self) -> MutexGuard<'_, Learned> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn key(model: &ModelRef) -> (IntegrationName, ModelName) {
    (model.integration.clone(), model.model.clone())
}
