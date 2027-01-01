//! Finds what the model names on a page.

use super::numbers::Numbers;
use crate::tools::PageNode;

/// How many of those that fit are named when it is not clear which one is meant.
const MOST_NAMED: usize = 8;

/// Something on a page, as the model names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    /// By the short name from an outline, such as `e3`.
    Number(u32),
    /// By what it is and what it is called, such as `button "Save"`. Without a name it is the only one of its kind.
    Called { role: String, name: String },
}

impl Target {
    pub fn new(text: &str) -> Self {
        let text = text.trim().trim_matches(['[', ']']);
        let number = text
            .strip_prefix('e')
            .and_then(|number| number.parse().ok());
        if let Some(number) = number {
            return Self::Number(number);
        }
        let (role, name) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        Self::Called {
            role: role.to_lowercase(),
            name: name.trim().trim_matches('"').into(),
        }
    }

    /// The one thing it names. The error is for the model.
    pub fn find<'a>(
        &self,
        nodes: &'a [PageNode],
        numbers: &mut Numbers,
    ) -> Result<&'a PageNode, String> {
        let mut all = Vec::new();
        collect(nodes, &mut all);
        let (role, name) = match self {
            Self::Number(number) => {
                let element = numbers.element(*number);
                let mut found = all.iter().copied();
                let found = found.find(|node| element.is_some() && node.element == element);
                return found.ok_or_else(|| format!("e{number} is not on the page any more."));
            }
            Self::Called { role, name } => (role, name.to_lowercase()),
        };
        all.retain(|node| node.role == *role && node.element.is_some());
        let exact = all
            .iter()
            .copied()
            .filter(|node| node.name.to_lowercase() == name);
        let mut fitting: Vec<_> = exact.collect();
        if fitting.is_empty() {
            all.retain(|node| node.name.to_lowercase().contains(&name));
            fitting = all;
        }
        match fitting.as_slice() {
            [one] => Ok(one),
            [] => Err(format!(
                "There is no {role} {name:?} on the page. Name it as in the outline, such as e3 or button \"Save\"."
            )),
            several => {
                let named = several.iter().take(MOST_NAMED).filter_map(|node| {
                    Some(format!("e{} {:?}", numbers.of(node.element?), node.name))
                });
                Err(format!(
                    "{} things on the page fit {role} {name:?}: {}. Say which one.",
                    several.len(),
                    named.collect::<Vec<_>>().join(", ")
                ))
            }
        }
    }
}

fn collect<'a>(nodes: &'a [PageNode], all: &mut Vec<&'a PageNode>) {
    for node in nodes {
        all.push(node);
        collect(&node.children, all);
    }
}
