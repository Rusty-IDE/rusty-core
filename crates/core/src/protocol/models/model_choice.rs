//! Which model does the work.

use serde::{Deserialize, Serialize};

use crate::protocol::{CredentialName, Effort, IntegrationName, Level, ModelName};

/// Which model answers.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ModelChoice {
    /// Always this one.
    One(ModelRef),
    /// The one for how hard the work is, as a [`WorkRater`](crate::protocol::WorkRater) says. Refused when none is set up.
    Auto(Box<LevelModels>),
}

impl ModelChoice {
    /// Every model that may answer, each once, whatever its effort.
    pub fn all(&self) -> Vec<&ModelRef> {
        let named = match self {
            Self::One(model) => vec![model],
            Self::Auto(levels) => vec![&levels.light, &levels.standard, &levels.heavy],
        };
        let mut all: Vec<&ModelRef> = Vec::new();
        for model in named {
            if !all.iter().any(|known| known.same_model(model)) {
                all.push(model);
            }
        }
        all
    }
}

/// A model, with everything needed to reach it. Two providers may offer a model with the same name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelRef {
    /// The provider.
    pub integration: IntegrationName,
    /// The model.
    pub model: ModelName,
    /// The name of its credential. Never the secret.
    pub credential: CredentialName,
    /// How much it should think, or its own choice.
    pub effort: Option<Effort>,
}

impl ModelRef {
    /// Whether both reach the same model in the same way. How much they think may differ.
    pub fn same_model(&self, other: &Self) -> bool {
        self.integration == other.integration
            && self.model == other.model
            && self.credential == other.credential
    }
}

/// The model the user has set for each level. All are required, so Auto never lacks one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LevelModels {
    /// For light work.
    pub light: ModelRef,
    /// For usual work.
    pub standard: ModelRef,
    /// For hard work.
    pub heavy: ModelRef,
    /// Rates the work. It answers nothing itself.
    pub rated_by: ModelRef,
}

impl LevelModels {
    /// The model for this level.
    pub fn of(&self, level: Level) -> &ModelRef {
        match level {
            Level::Light => &self.light,
            Level::Standard => &self.standard,
            Level::Heavy => &self.heavy,
        }
    }
}
