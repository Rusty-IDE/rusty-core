//! Finds every wrong name in the arguments of a tool call.
//!
//! Reading them into a Rust type stops at the first mistake. A weak model then needs one try for each, and writes a whole
//! file again every time.
//!
//! Known weakness: the schema does not have the other names a field is also read under, such as `content` for `text`.
//! One of those is called unknown here when something else in the call is wrong. The model then uses the right name.

use serde_json::{Map, Value};

/// What is missing and what is not known, each with its place. Values of the wrong type are not looked for.
pub(super) fn wrong_names(schema: &Value, arguments: &Value) -> Vec<String> {
    let mut found = Vec::new();
    look(schema, arguments, "", &mut found);
    found
}

fn look(schema: &Value, value: &Value, place: &str, found: &mut Vec<String>) {
    match value {
        Value::Array(items) => {
            for (number, item) in items.iter().enumerate() {
                look(&schema["items"], item, &format!("{place}[{number}]"), found);
            }
        }
        Value::Object(fields) => look_at_fields(schema, fields, place, found),
        Value::Null | Value::Bool(_) | Value::Number(_) | Value::String(_) => {}
    }
}

fn look_at_fields(
    schema: &Value,
    fields: &Map<String, Value>,
    place: &str,
    found: &mut Vec<String>,
) {
    let forms = possible_forms(schema, fields);
    let location = match place {
        "" => String::new(),
        place => format!(" in {place}"),
    };
    for name in required(forms[0]) {
        let always = forms
            .iter()
            .all(|form| required(form).any(|other| other == name));
        if always && !fields.contains_key(name) {
            found.push(format!("missing field `{name}`{location}"));
        }
    }
    for (name, value) in fields {
        let known = forms.iter().find_map(|form| form["properties"].get(name));
        match known {
            Some(schema) => {
                let place = format!("{place}.{name}");
                look(schema, value, place.trim_start_matches('.'), found);
            }
            None if forms
                .iter()
                .all(|form| form["additionalProperties"] == false) =>
            {
                found.push(format!("unknown field `{name}`{location}"));
            }
            None => {}
        }
    }
}

/// The forms these fields can be meant as. Several when the field that tells them apart, such as `kind`, is missing or
/// wrong.
fn possible_forms<'a>(schema: &'a Value, fields: &Map<String, Value>) -> Vec<&'a Value> {
    let Some(forms) = schema["oneOf"].as_array().filter(|forms| !forms.is_empty()) else {
        return vec![schema];
    };
    let fits = |form: &&Value| {
        fields.iter().all(|(name, value)| {
            let choices = form["properties"][name]["enum"].as_array();
            choices.is_none_or(|choices| choices.contains(value))
        })
    };
    let fitting: Vec<_> = forms.iter().filter(fits).collect();
    if fitting.is_empty() {
        forms.iter().collect()
    } else {
        fitting
    }
}

fn required(form: &Value) -> impl Iterator<Item = &str> {
    let names = form["required"].as_array().into_iter().flatten();
    names.filter_map(Value::as_str)
}
