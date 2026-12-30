//! Compares the settings of a resource before and after.

use std::collections::BTreeSet;

use serde_json::Value;

/// Longer values are cut.
const LONGEST: usize = 80;

const SECRET: &str = "(secret)";
const LATER: &str = "(known after apply)";

/// A setting with one of these in its name is a secret, also when nobody marked it.
const SECRET_NAMES: [&str; 8] = [
    "access_key",
    "api_key",
    "credential",
    "passphrase",
    "password",
    "private_key",
    "secret",
    "token",
];

/// A setting that changes.
pub struct Difference {
    /// Such as `ingress.0.from_port`.
    pub name: String,
    pub before: String,
    pub after: String,
    /// Whether the resource has to be made again because of it.
    pub is_cause: bool,
}

/// The same place in all parts of a change.
#[derive(Clone, Copy)]
pub struct Sides<'a> {
    pub before: &'a Value,
    pub after: &'a Value,
    /// `true` where the new value is not known yet.
    pub unknown: &'a Value,
    /// `true` where the value is a secret.
    pub secret_before: &'a Value,
    pub secret_after: &'a Value,
}

/// Every setting that changes.
pub fn differences(sides: Sides<'_>) -> Vec<Difference> {
    let mut found = Vec::new();
    compare(sides, "", &mut found);
    found
}

/// `["ingress", 0]` as `ingress.0`.
pub fn name_of(path: &[Value]) -> String {
    // A number has no text.
    let text = |part: &Value| part.as_str().map(Into::into);
    let parts = path
        .iter()
        .map(|part| text(part).unwrap_or_else(|| part.to_string()));
    parts.collect::<Vec<_>>().join(".")
}

impl Difference {
    /// Whether it is this setting, a part of it, or holds it.
    pub fn is_in(&self, name: &str) -> bool {
        let holds = |outer: &str, inner: &str| {
            let rest = inner.strip_prefix(outer);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        };
        holds(name, &self.name) || holds(&self.name, name)
    }
}

fn compare(sides: Sides<'_>, name: &str, found: &mut Vec<Difference>) {
    let is_same = sides.before == sides.after && !has_true(sides.unknown);
    if is_same {
        return;
    }
    let parts = parts(&sides);
    if parts.is_empty() {
        found.push(difference(&sides, name));
    }
    for part in parts {
        let name = if name.is_empty() {
            part.clone()
        } else {
            format!("{name}.{part}")
        };
        compare(sides.at(&part), &name, found);
    }
}

/// The names or numbers inside, when both sides can be compared part by part.
fn parts(sides: &Sides<'_>) -> BTreeSet<String> {
    let is_all_secret = [sides.secret_before, sides.secret_after].contains(&&Value::Bool(true));
    if is_all_secret || *sides.unknown == Value::Bool(true) {
        return BTreeSet::new();
    }
    match (sides.before, sides.after) {
        (Value::Object(before), Value::Object(after)) => {
            let unknown = sides
                .unknown
                .as_object()
                .into_iter()
                .flat_map(|all| all.keys());
            before
                .keys()
                .chain(after.keys())
                .chain(unknown)
                .cloned()
                .collect()
        }
        // Something new.
        (Value::Null, Value::Object(after)) => after.keys().cloned().collect(),
        (Value::Array(before), Value::Array(after)) if before.len() == after.len() => {
            (0..before.len()).map(|at| at.to_string()).collect()
        }
        _ => BTreeSet::new(),
    }
}

impl<'a> Sides<'a> {
    fn at(self, part: &str) -> Self {
        let inside = |value: &'a Value| -> &'a Value {
            let at = part.parse::<usize>().ok();
            let found = value.get(part);
            let found = found.or_else(|| value.get(at?));
            found.unwrap_or(&Value::Null)
        };
        Self {
            before: inside(self.before),
            after: inside(self.after),
            unknown: inside(self.unknown),
            secret_before: inside(self.secret_before),
            secret_after: inside(self.secret_after),
        }
    }
}

fn difference(sides: &Sides<'_>, name: &str) -> Difference {
    let lower = name.to_lowercase();
    let sounds_secret = SECRET_NAMES.iter().any(|secret| lower.contains(secret));
    let shown = |value: &Value, secret: &Value| {
        if value.is_null() {
            "nothing".into()
        } else if sounds_secret || has_true(secret) || holds_secret_name(value) {
            // A part of it is enough.
            SECRET.into()
        } else {
            cut(&value.to_string())
        }
    };
    let after = if has_true(sides.unknown) {
        LATER.into()
    } else {
        shown(sides.after, sides.secret_after)
    };
    Difference {
        name: name.into(),
        before: shown(sides.before, sides.secret_before),
        after,
        is_cause: false,
    }
}

fn holds_secret_name(value: &Value) -> bool {
    match value {
        Value::Array(all) => all.iter().any(holds_secret_name),
        Value::Object(all) => all.iter().any(|(name, value)| {
            let name = name.to_lowercase();
            SECRET_NAMES.iter().any(|secret| name.contains(secret)) || holds_secret_name(value)
        }),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => false,
    }
}

fn has_true(marks: &Value) -> bool {
    match marks {
        Value::Bool(mark) => *mark,
        Value::Array(all) => all.iter().any(has_true),
        Value::Object(all) => all.values().any(has_true),
        Value::Null | Value::Number(_) | Value::String(_) => false,
    }
}

fn cut(text: &str) -> String {
    match text.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.into(),
    }
}
