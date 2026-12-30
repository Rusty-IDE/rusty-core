//! Writes for the model what a plan would do.

use super::{
    plan::{Action, Plan, Step},
    values::Difference,
};

/// So many resources of one kind of step are named, and so many settings of each.
const MOST: usize = 40;
const MOST_SETTINGS: usize = 8;

/// The same when the model asked for them.
const MOST_ASKED: usize = 10;
const MOST_SETTINGS_ASKED: usize = 60;

/// Words in the type of a resource that keeps data.
const KEEPS_DATA: [&str; 14] = [
    "backup",
    "bucket",
    "cache",
    "cluster",
    "database",
    "db",
    "disk",
    "dynamodb",
    "filesystem",
    "key",
    "secret",
    "sql",
    "table",
    "volume",
];

const SECTIONS: [(Action, &str, &str); 6] = [
    (Action::Destroy, "destroy", "Destroys"),
    (Action::Replace, "replace", "Destroys and makes again"),
    (
        Action::Forget,
        "forget",
        "Does not manage any more, but leaves them there",
    ),
    (Action::Change, "change", "Changes"),
    (Action::Create, "create", "Creates"),
    (Action::Keep, "move or import", "Only moves or imports"),
];

const DELETE_IT: &str =
    "[The file of the plan holds its secrets. Delete it when you do not need it any more.]";

/// With `find`, only the resources with this in their address, and more about each.
pub fn write(plan: &Plan, find: &str) -> String {
    let mut parts = vec![summary(plan)];
    let is_meant = |step: &&Step| step.address.contains(find);
    let (most, settings) = if find.is_empty() {
        (MOST, MOST_SETTINGS)
    } else {
        (MOST_ASKED, MOST_SETTINGS_ASKED)
    };
    let steps: Vec<_> = plan.steps.iter().filter(is_meant).collect();
    for (action, _, heading) in SECTIONS {
        let steps = steps.iter().filter(|step| step.action == action);
        // Everything of a new resource is new.
        let settings = if action == Action::Create && find.is_empty() {
            0
        } else {
            settings
        };
        parts.extend(section(
            heading,
            steps.map(|step| line(step, settings)),
            most,
        ));
    }
    let drift = plan.drift.iter().filter(is_meant);
    let drift = drift.map(|step| line(step, settings));
    parts.extend(section(
        "Changed or removed by somebody else since the last apply",
        drift,
        most,
    ));
    if find.is_empty() {
        let outputs = plan.outputs.iter().map(|name| format!("- {name}"));
        parts.extend(section("Outputs that change", outputs, MOST));
    } else if parts.len() == 1 {
        parts.push(format!("No step is about \"{find}\"."));
    }
    parts.push(DELETE_IT.into());
    parts.join("\n\n")
}

fn summary(plan: &Plan) -> String {
    let counted = SECTIONS.iter().filter_map(|(action, word, _)| {
        let number = plan.steps.iter().filter(|step| step.action == *action);
        let number = number.count();
        (number > 0).then(|| format!("{word} {number}"))
    });
    let counted: Vec<_> = counted.collect();
    let what = if counted.is_empty() {
        "would change no resource".into()
    } else {
        format!("would {}", counted.join(", "))
    };
    let broken = if plan.is_broken {
        " It ended with an error, so steps can be missing."
    } else {
        ""
    };
    format!("The plan (version {}) {what}.{broken}", plan.version)
}

/// `None` without lines.
fn section(heading: &str, lines: impl Iterator<Item = String>, most: usize) -> Option<String> {
    let lines: Vec<_> = lines.collect();
    let shown = lines.iter().take(most).cloned().collect::<Vec<_>>();
    let more = match lines.len().saturating_sub(most) {
        0 => String::new(),
        more => format!("\n- and {more} more. Use find to see them."),
    };
    (!lines.is_empty()).then(|| format!("{heading}:\n{}{more}", shown.join("\n")))
}

fn line(step: &Step, most_settings: usize) -> String {
    let mut notes = Vec::new();
    let is_lost = matches!(step.action, Action::Destroy | Action::Replace);
    if is_lost && keeps_data(&step.kind) {
        notes.push("CAREFUL, it may hold data".into());
    }
    notes.extend(step.reason.map(Into::into));
    notes.extend(step.moved_from.as_ref().map(|from| format!("was {from}")));
    if step.is_imported {
        notes.push("imported".into());
    }
    let notes = if notes.is_empty() {
        String::new()
    } else {
        format!(" ({})", notes.join("; "))
    };
    let settings = match step.action {
        // All of them go away.
        Action::Destroy | Action::Forget => String::new(),
        Action::Replace | Action::Change | Action::Create | Action::Keep => {
            settings(&step.differences, most_settings)
        }
    };
    format!("- {}{notes}{settings}", step.address)
}

/// What forces a replacement comes first.
fn settings(all: &[Difference], most: usize) -> String {
    if most == 0 {
        return String::new();
    }
    let causes = all.iter().filter(|one| one.is_cause);
    let others = all.iter().filter(|one| !one.is_cause);
    let ordered = causes.chain(others).take(most);
    let lines = ordered.map(|one| {
        let cause = if one.is_cause { "  <- this is why" } else { "" };
        format!("\n  {}: {} -> {}{cause}", one.name, one.before, one.after)
    });
    let lines: String = lines.collect();
    match all.len().saturating_sub(most) {
        0 => lines,
        more => format!("{lines}\n  and {more} more settings"),
    }
}

fn keeps_data(kind: &str) -> bool {
    kind.split('_').any(|word| KEEPS_DATA.contains(&word))
}
