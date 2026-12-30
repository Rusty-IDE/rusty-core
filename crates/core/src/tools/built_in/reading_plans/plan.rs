//! A plan, as `terraform show -json` writes it.

use serde::Deserialize;
use serde_json::Value;

use super::values::{differences, name_of, Difference, Sides};

const NO_PLAN: &str = "This is no plan as JSON. Save the plan with `-out=<file>`, and then run \
                       `terraform show -json <file>`. The output of `plan -json` is something else.";

/// What is read of the file.
#[derive(Deserialize)]
struct File {
    /// Every plan has it.
    #[serde(rename = "format_version")]
    _format: String,
    #[serde(default)]
    terraform_version: String,
    #[serde(default)]
    errored: bool,
    #[serde(default)]
    resource_changes: Vec<Resource>,
    #[serde(default)]
    resource_drift: Vec<Resource>,
    #[serde(default)]
    output_changes: serde_json::Map<String, Value>,
}

#[derive(Deserialize)]
struct Resource {
    address: String,
    previous_address: Option<String>,
    #[serde(rename = "type", default)]
    kind: String,
    #[serde(default)]
    action_reason: String,
    change: Changed,
}

#[derive(Deserialize)]
struct Changed {
    actions: Vec<String>,
    #[serde(default)]
    before: Value,
    #[serde(default)]
    after: Value,
    #[serde(default)]
    after_unknown: Value,
    #[serde(default)]
    before_sensitive: Value,
    #[serde(default)]
    after_sensitive: Value,
    #[serde(default)]
    replace_paths: Vec<Vec<Value>>,
    importing: Option<Value>,
}

/// What a plan would do.
pub struct Plan {
    pub version: String,
    /// It ended with an error, so something can be missing.
    pub is_broken: bool,
    pub steps: Vec<Step>,
    /// The names of outputs that get another value.
    pub outputs: Vec<String>,
    /// What is not as Terraform left it.
    pub drift: Vec<Step>,
}

/// What happens to one resource.
pub struct Step {
    pub address: String,
    pub kind: String,
    pub action: Action,
    /// Why Terraform wants this, when the settings do not say it.
    pub reason: Option<&'static str>,
    pub moved_from: Option<String>,
    pub is_imported: bool,
    pub differences: Vec<Difference>,
}

/// In the order in which a reader should see them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Destroy,
    Replace,
    Forget,
    Change,
    Create,
    /// Only its address changes, or it is imported as it is.
    Keep,
}

impl Plan {
    /// Fails with a text for the model.
    pub fn read(file: &[u8]) -> Result<Self, String> {
        let file: File =
            serde_json::from_slice(file).map_err(|error| format!("{NO_PLAN} ({error})"))?;
        let outputs = file.output_changes.into_iter();
        let outputs = outputs.filter(|(_, change)| !does_nothing(&change["actions"]));
        Ok(Self {
            version: file.terraform_version,
            is_broken: file.errored,
            steps: file.resource_changes.into_iter().filter_map(step).collect(),
            outputs: outputs.map(|(name, _)| name).collect(),
            drift: file.resource_drift.into_iter().filter_map(step).collect(),
        })
    }
}

fn does_nothing(actions: &Value) -> bool {
    let mut actions = actions.as_array().into_iter().flatten();
    actions.all(|action| action == "no-op")
}

/// `None` when nothing happens to it.
fn step(resource: Resource) -> Option<Step> {
    let change = &resource.change;
    let actions: Vec<_> = change.actions.iter().map(String::as_str).collect();
    let is_moved = resource.previous_address.is_some() || change.importing.is_some();
    let action = match actions[..] {
        ["delete"] => Action::Destroy,
        ["delete", "create"] | ["create", "delete"] => Action::Replace,
        ["forget"] => Action::Forget,
        ["update"] => Action::Change,
        ["create"] => Action::Create,
        ["no-op"] if is_moved => Action::Keep,
        // It only reads.
        _ => return None,
    };
    let sides = Sides {
        before: &change.before,
        after: &change.after,
        unknown: &change.after_unknown,
        secret_before: &change.before_sensitive,
        secret_after: &change.after_sensitive,
    };
    let mut differences = differences(sides);
    let causes: Vec<_> = change
        .replace_paths
        .iter()
        .map(|path| name_of(path))
        .collect();
    for one in &mut differences {
        one.is_cause = causes.iter().any(|cause| one.is_in(cause));
    }
    Some(Step {
        action,
        reason: reason(&resource.action_reason),
        moved_from: resource.previous_address,
        is_imported: change.importing.is_some(),
        differences,
        address: resource.address,
        kind: resource.kind,
    })
}

fn reason(written: &str) -> Option<&'static str> {
    Some(match written {
        "replace_because_tainted" => "it was marked as damaged",
        "replace_by_request" => "the command asked for it",
        "replace_by_triggers" => "something in replace_triggered_by changes",
        "delete_because_no_resource_config" => "it is not in the code any more",
        "delete_because_no_module" => "its module is not in the code any more",
        "delete_because_wrong_repetition"
        | "delete_because_count_index"
        | "delete_because_each_key" => "count or for_each does not have it any more",
        "delete_because_no_move_target" => "it was moved to something that is not in the code",
        _ => return None,
    })
}
