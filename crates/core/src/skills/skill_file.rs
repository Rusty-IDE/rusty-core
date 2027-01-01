//! What is in the file of a skill.

use serde::Deserialize;

use crate::protocol::{Origin, Skill, SkillName, ToolName};

/// The longest instructions, in characters. The model reads all of them.
const LONGEST: usize = 40_000;

/// Reads a `SKILL.md`: a head between two lines of `---` with the name and the description, then the instructions. Other
/// things in the head are left alone, because other programs use such files as well. A built-in skill can also name its own
/// `tools`.
///
/// `None` for a guide of the old core, which says `kind: approach`.
pub(super) fn read_skill(text: &str, origin: Origin) -> Result<Option<Skill>, String> {
    let text = text.trim_start_matches('\u{feff}').replace("\r\n", "\n");
    let parts = text.strip_prefix("---\n");
    let parts = parts.and_then(|rest| rest.split_once("\n---\n"));
    let (head, text) = parts.ok_or("it does not begin with a head between two lines of ---")?;
    if value(head, "kind") == "approach" {
        return Ok(None);
    }
    let mut skill = skill(
        value(head, "name"),
        value(head, "description"),
        text,
        origin,
    )?;
    if origin == Origin::BuiltIn {
        let tools = value(head, "tools");
        let tools = tools.split_whitespace();
        skill.tools = tools.map(|name| ToolName(name.into())).collect();
    }
    Ok(Some(skill))
}

/// The first line of the head that is no value and belongs to none, such as the second paragraph of a description. Nobody would
/// notice otherwise that the model never reads it.
pub(super) fn ignored_line(text: &str) -> Option<&str> {
    let head = text.split("\n---").next()?;
    let mut lines = head.lines().skip(1);
    lines.find(|line| {
        let is_value = line
            .split_once(':')
            .is_some_and(|(key, _)| !key.contains(' '));
        let is_part = line.starts_with([' ', '\t', '#', '-']);
        !line.trim().is_empty() && !is_value && !is_part
    })
}

/// Reads a JSON file of the old core. Its list of tools does not count any more. The file stays as it is, because the old
/// core still needs it.
pub(super) fn read_old_skill(text: &str) -> Result<Skill, String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Old {
        name: String,
        #[serde(default)]
        description: String,
        system_prompt: String,
    }
    let old: Old = serde_json::from_str(text).map_err(|problem| problem.to_string())?;
    skill(
        old.name,
        old.description,
        &old.system_prompt,
        Origin::Project,
    )
}

fn skill(name: String, about: String, text: &str, origin: Origin) -> Result<Skill, String> {
    let (name, description, text) = (one_line(&name), one_line(&about), text.trim());
    for (what, value) in [
        ("name", name.as_str()),
        ("description", &description),
        ("text", text),
    ] {
        if value.is_empty() {
            return Err(format!("it has no {what}"));
        }
    }
    if text.chars().count() > LONGEST {
        return Err(format!("it is longer than {LONGEST} characters"));
    }
    Ok(Skill {
        name: SkillName(name),
        description,
        text: text.into(),
        tools: Vec::new(),
        origin,
    })
}

/// A value of the head. It can go on in the next lines, when they are indented. Empty when it is not there.
fn value(head: &str, key: &str) -> String {
    let after_key = |line: &str| Some(line.strip_prefix(key)?.strip_prefix(':')?.to_owned());
    let mut lines = head.lines();
    let Some(first) = lines.find_map(after_key) else {
        return String::new();
    };
    // YAML writes these before a text of several lines.
    let first = first.trim();
    let first = if [">", ">-", "|", "|-"].contains(&first) {
        ""
    } else {
        first
    };
    let more = lines.take_while(|line| line.starts_with([' ', '\t']));
    let all: Vec<_> = std::iter::once(first).chain(more).collect();
    let all = one_line(&all.join(" "));
    let quoted = |quote| all.strip_prefix(quote)?.strip_suffix(quote);
    let bare = quoted('"').or_else(|| quoted('\'')).map(Into::into);
    bare.unwrap_or(all)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
