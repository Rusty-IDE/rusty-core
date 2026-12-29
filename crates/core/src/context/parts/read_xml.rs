//! Reads `texts.xml`.

use std::collections::BTreeMap;

use roxmltree::{Document, Node};

use super::{Include, PartError};
use crate::protocol::{ContextName, Mode, PartName, ToolName};

/// The parts and contexts of a file.
#[derive(Debug, Default)]
pub(super) struct File {
    pub parts: BTreeMap<PartName, String>,
    pub contexts: BTreeMap<ContextName, Vec<Include>>,
}

/// Refuses anything it does not know, so that a typing mistake cannot silently drop a text.
pub(super) fn read_xml(xml: &str) -> Result<File, PartError> {
    let document = Document::parse(xml).map_err(|error| PartError::Broken(error.to_string()))?;
    let mut file = File::default();
    for node in document.root_element().children().filter(Node::is_element) {
        let name = attribute(&node, "name")?;
        let is_new = match node.tag_name().name() {
            "part" => {
                let text = text_of(&node, &name)?;
                file.parts.insert(PartName(name.clone()), text).is_none()
            }
            "context" => {
                let includes = node.children().filter(Node::is_element);
                let includes = includes.map(|node| include(&node, &file.parts));
                let includes = includes.collect::<Result<_, _>>()?;
                let name = ContextName(name.clone());
                file.contexts.insert(name, includes).is_none()
            }
            other => return Err(broken(&format!("<{other}> is not known"))),
        };
        if !is_new {
            return Err(broken(&format!("\"{name}\" is there twice")));
        }
    }
    Ok(file)
}

fn include(node: &Node<'_, '_>, parts: &BTreeMap<PartName, String>) -> Result<Include, PartError> {
    if node.tag_name().name() != "include" {
        return Err(broken("a context holds only <include>"));
    }
    if let Some(odd) = node
        .attributes()
        .find(|a| !["part", "needs", "mode"].contains(&a.name()))
    {
        return Err(broken(&format!("<include> has no \"{}\"", odd.name())));
    }
    let part = PartName(attribute(node, "part")?);
    if !parts.contains_key(&part) {
        return Err(broken(&format!("there is no part \"{}\"", part.0)));
    }
    Ok(Include {
        part,
        needs: node.attribute("needs").map(|tool| ToolName(tool.into())),
        mode: node.attribute("mode").map(mode).transpose()?,
    })
}

fn mode(name: &str) -> Result<Mode, PartError> {
    match name {
        "plan" => Ok(Mode::Plan),
        "virtual" => Ok(Mode::Virtual),
        other => Err(broken(&format!("there is no mode \"{other}\""))),
    }
}

/// The text without the spaces that only indent it in the file.
fn text_of(node: &Node<'_, '_>, name: &str) -> Result<String, PartError> {
    let text = node.text().unwrap_or_default();
    let indent = |line: &str| line.len() - line.trim_start().len();
    let lines = text.lines().filter(|line| !line.trim().is_empty());
    let least = lines.map(indent).min().unwrap_or(0);
    let lines: Vec<_> = text
        .lines()
        .map(|line| line.get(least..).unwrap_or(""))
        .collect();
    let text = lines.join("\n").trim().to_owned();
    if text.is_empty() || node.children().any(|child| child.is_element()) {
        return Err(broken(&format!(
            "the part \"{name}\" must hold text and nothing else"
        )));
    }
    Ok(text)
}

fn attribute(node: &Node<'_, '_>, name: &str) -> Result<String, PartError> {
    let missing = || broken(&format!("<{}> has no \"{name}\"", node.tag_name().name()));
    Ok(node.attribute(name).ok_or_else(missing)?.into())
}

fn broken(problem: &str) -> PartError {
    PartError::Broken(problem.into())
}
