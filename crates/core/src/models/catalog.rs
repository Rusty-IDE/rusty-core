//! Remembers which models each account can use.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use super::{Integration, ModelList};
use crate::protocol::{
    Clock, CredentialName, FoundModel, IntegrationName, ModelError, ModelName, Timestamp,
};

const KEPT_FOR: Duration = Duration::from_secs(5 * 60);

type Lists = HashMap<(IntegrationName, CredentialName), (Timestamp, ModelList)>;

/// Keeps the list of each integration and credential for five minutes, so that a run does not wait for it.
///
/// When the provider does not answer, the old list is used, unless the user asked for a new one. With no list at all, runs still work, because a
/// chosen model never has to be on it.
pub struct ModelCatalog {
    lists: Mutex<Lists>,
    clock: Arc<dyn Clock>,
}

impl ModelCatalog {
    /// Starts with no lists.
    pub fn new(clock: Arc<dyn Clock>) -> Self {
        Self {
            lists: Mutex::default(),
            clock,
        }
    }

    /// The models of an account.
    pub async fn list(
        &self,
        integration: &dyn Integration,
        credential: &CredentialName,
        freshness: Freshness,
    ) -> Result<ModelList, ModelError> {
        let key = (integration.name().clone(), credential.clone());
        let old = self.lists().get(&key).cloned();
        let now = self.clock.now();
        if let (Some((at, list)), Freshness::Recent) = (&old, freshness) {
            if now < *at + KEPT_FOR {
                return Ok(list.clone());
            }
        }
        match (integration.list_models(credential).await, old, freshness) {
            (Ok(new), _, _) => {
                self.lists().insert(key, (now, new.clone()));
                Ok(new)
            }
            (Err(_), Some((_, list)), Freshness::Recent) => Ok(list),
            (Err(error), _, _) => Err(error),
        }
    }

    /// One model. Never fails: without an entry on the list, it is what the integration assumes.
    pub async fn find(
        &self,
        integration: &dyn Integration,
        credential: &CredentialName,
        name: &ModelName,
    ) -> FoundModel {
        let list = self.list(integration, credential, Freshness::Recent).await;
        let mut models = list.unwrap_or_default().models.into_iter();
        match models.find(|model| model.name == *name) {
            Some(info) => FoundModel::Listed(info),
            None => FoundModel::Assumed(integration.unlisted(name)),
        }
    }

    /// Forgets the lists of an integration, because it changed.
    pub fn forget(&self, integration: &IntegrationName) {
        self.lists().retain(|(name, _), _| name != integration);
    }

    fn lists(&self) -> MutexGuard<'_, Lists> {
        self.lists.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// How new a list has to be.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Freshness {
    /// A remembered one will do.
    Recent,
    /// Ask the provider again, such as when the user presses "Refresh".
    AskAgain,
}
