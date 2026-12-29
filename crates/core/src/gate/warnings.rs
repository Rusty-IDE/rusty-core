//! What the user should know although the run starts.

use super::Available;
use crate::{
    protocol::{FoundModel, ModelRef, Reason, Tokens},
    recipe::Recipe,
};

/// The instructions and tools alone need some thousands, and then there are the files.
const SMALL_WINDOW: Tokens = Tokens(16_000);

/// Every warning.
pub(super) fn warnings(recipe: &Recipe, available: &Available) -> Vec<Reason> {
    let mut warnings = Vec::new();
    warnings.extend(unsure_models(recipe, available));
    warnings.extend(small_model_is_left_out(recipe, available));
    let warnings = warnings.into_iter().map(Reason);
    warnings.chain(available.missing.iter().cloned()).collect()
}

/// The small model, when it can be used. The run works without it. The front door asks this before the gate, because tools
/// get the model when they are created.
pub fn usable_small_model(recipe: &Recipe, available: &Available) -> Option<ModelRef> {
    let wanted = recipe.small_model.as_ref()?;
    let known = available.model(wanted)?;
    let usable = known.signed_in && !known.found.info().can.run_own_tools;
    usable.then(|| wanted.clone())
}

fn small_model_is_left_out(recipe: &Recipe, available: &Available) -> Option<String> {
    let wanted = recipe.small_model.as_ref()?;
    usable_small_model(recipe, available).is_none().then(|| {
        format!(
            "The small model \"{}\" cannot be used. The run works without it.",
            wanted.model.0
        )
    })
}

fn unsure_models(recipe: &Recipe, available: &Available) -> Vec<String> {
    let mut warnings = Vec::new();
    for known in recipe
        .models
        .all()
        .into_iter()
        .filter_map(|model| available.model(model))
    {
        let name = &known.found.info().label;
        if matches!(known.found, FoundModel::Assumed(_)) {
            warnings.push(format!(
                "{name} is not on its provider's list. It may not work."
            ));
        }
        let window = known.found.info().context_window;
        if window < SMALL_WINDOW {
            warnings.push(format!(
                "{name} can read only {} tokens at once. That is too little to work with tools well.",
                window.0
            ));
        }
        if recipe.limits.cost.is_some() && !known.cost_known {
            warnings.push(format!(
                "The cost of {name} is not known, so the cost limit does not work."
            ));
        }
    }
    warnings
}
